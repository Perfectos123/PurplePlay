//! Фоновые воркеры: загрузка/декодирование/анализ треков, запросы к SoundCloud,
//! выбор файлов. Общение с UI — через mpsc-канал + request_repaint.

use crate::decoder::{self, DecodedAudio};
use crate::library::{Analysis, Paths, Track, TrackSource};
use crate::scclient::{ScClient, ScPlaylist, ScThing, ScTrack};
use eframe::egui;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread;

const EXTENSIONS: &[&str] = &[
    "mp3", "flac", "wav", "ogg", "oga", "m4a", "mp4", "aac", "aiff", "aif", "caf", "mka",
];

// Обход и канонизация путей могут блокировать поток на сетевых дисках.
fn scan(mut pending: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut seen = std::collections::HashSet::new();
    let mut files = Vec::new();
    while let Some(p) = pending.pop() {
        let Ok(path) = p.canonicalize() else { continue };
        if !seen.insert(path.clone()) {
            continue;
        }
        if path.is_dir() {
            if let Ok(entries) = std::fs::read_dir(path) {
                pending.extend(
                    entries
                        .flatten()
                        .filter(|e| e.file_type().is_ok_and(|t| !t.is_symlink()))
                        .map(|e| e.path()),
                );
            }
        } else if path.is_file()
            && path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
        {
            files.push(path);
        }
    }
    files.sort();
    files
}

// Ответ может быть не по порядку и не содержать недоступные треки.
fn complete_preview(tracks: &mut [ScTrack], mut fetch: impl FnMut(&[u64]) -> Vec<ScTrack>) {
    for group in tracks.chunks_mut(50) {
        let ids: Vec<_> = group
            .iter()
            .filter(|t| t.id != 0 && t.incomplete())
            .map(|t| t.id)
            .collect();
        if ids.is_empty() {
            continue;
        }
        let details = fetch(&ids);
        for t in group {
            if let Some(info) = details.iter().find(|v| v.id == t.id) {
                t.complete_from(info);
            }
        }
    }
}

pub static TOKEN: AtomicU64 = AtomicU64::new(1);

pub fn next_token() -> u64 {
    TOKEN.fetch_add(1, Ordering::Relaxed)
}

pub enum Msg {
    Metadata(u64, Option<crate::import::Metadata>),
    Attached(u64, PathBuf),
    /// Трек декодирован (и проанализирован, если нужно).
    Ready {
        track: Track,
        audio: Arc<DecodedAudio>,
        analysis: Option<Analysis>,
    },
    Progress {
        track_id: u64,
        pct: f32, // <0 — неопределённый прогресс (спиннер)
        stage: String,
    },
    Failed {
        track_id: u64,
        title: String,
        error: String,
    },
    ScResolved {
        token: u64,
        thing: Result<ScThing, String>,
    },
    ScSearched {
        token: u64,
        result: Result<Vec<ScTrack>, String>,
    },
    /// Обложка скачана (key — url_key исходного URL, path — файл).
    ImageReady {
        key: String,
        path: PathBuf,
    },
    ImageFailed(String),
    PickedFiles(Vec<PathBuf>, Option<u64>),
    ClientId(Result<String, String>),
    /// Импорт плейлиста SC завершён: полные метаданные треков + счётчик
    /// пропущенных (недоступных) треков.
    ScImported {
        playlist_id: u64,
        tracks: Vec<ScTrack>,
        skipped: usize,
        playlist_name: String,
    },
}

pub enum Job {
    Metadata(u64, crate::import::Link),
    Attach(u64),
    PickFolder(Option<u64>),
    Load {
        track: Track,
    },
    Resolve {
        token: u64,
        url: String,
    },
    Search {
        token: u64,
        q: String,
    },
    Image {
        key: String,
        url: String,
    },
    PickFiles(Option<u64>),
    Scan(Vec<PathBuf>, Option<u64>),
    /// Импорт плейлиста в фоне: дозапрос полных метаданных «сниппетов»
    /// (в ответе плейлиста часть треков без названия/исполнителя/потока).
    ImportPlaylist {
        playlist_id: u64,
        pl: Box<ScPlaylist>,
    },
}

pub struct Workers {
    jobs: Sender<Job>,
    local: Sender<Job>,
}

impl Workers {
    pub fn send(&self, job: Job) {
        let tx = if matches!(
            &job,
            Job::Load {
                track: Track {
                    source: TrackSource::Local { .. } | TrackSource::Service { .. },
                    ..
                }
            } | Job::PickFiles(_)
                | Job::Attach(_)
                | Job::PickFolder(_)
                | Job::Scan(..)
        ) {
            &self.local
        } else {
            &self.jobs
        };
        let _ = tx.send(job);
    }
}

pub fn spawn(
    tx: Sender<Msg>,
    ctx: egui::Context,
    sc: Arc<Mutex<ScClient>>,
    paths: Arc<Paths>,
) -> Workers {
    let (job_tx, job_rx) = std::sync::mpsc::channel::<Job>();
    let job_rx = Arc::new(Mutex::new(job_rx));
    let (local, local_rx) = std::sync::mpsc::channel::<Job>();
    let local_rx = Arc::new(Mutex::new(local_rx));
    for i in 0..4 {
        let rx = if i < 2 {
            local_rx.clone()
        } else {
            job_rx.clone()
        };
        let tx = tx.clone();
        let ctx = ctx.clone();
        let sc = sc.clone();
        let paths = paths.clone();
        thread::spawn(move || loop {
            let job = {
                let guard = rx.lock().unwrap();
                guard.recv()
            };
            match job {
                Ok(job) => handle(job, &tx, &ctx, &sc, &paths),
                Err(_) => break,
            }
        });
    }
    Workers {
        jobs: job_tx,
        local,
    }
}

fn handle(
    job: Job,
    tx: &Sender<Msg>,
    ctx: &egui::Context,
    sc: &Arc<Mutex<ScClient>>,
    paths: &Arc<Paths>,
) {
    match job {
        Job::Load { track } => {
            let had_id = !matches!(track.source, TrackSource::SoundCloud { .. })
                || sc.lock().unwrap().client_id().is_some();
            if let Err(e) = load_track(&track, tx, ctx, sc, paths) {
                let _ = tx.send(Msg::Failed {
                    track_id: track.id,
                    title: track.title.clone(),
                    error: e,
                });
                ctx.request_repaint();
            }
            if !had_id {
                if let Some(id) = sc.lock().unwrap().client_id() {
                    let _ = tx.send(Msg::ClientId(Ok(id.to_string())));
                }
            }
        }
        Job::Resolve { token, url } => {
            let mut c = sc.lock().unwrap();
            let had_id = c.client_id().is_some();
            let mut res = c.resolve(&url);
            if !had_id {
                if let Some(id) = c.client_id() {
                    let _ = tx.send(Msg::ClientId(Ok(id.to_string())));
                }
            }
            drop(c);
            if let Ok(ScThing::Playlist(pl)) = &mut res {
                complete_preview(&mut pl.tracks, |ids| {
                    sc.lock().unwrap().metadata_batch(ids).unwrap_or_default()
                });
                for t in &mut pl.tracks {
                    if t.id != 0 && t.incomplete() {
                        if let Ok(info) = sc.lock().unwrap().get_track(t.id) {
                            t.complete_from(&info);
                        }
                    }
                }
            }
            let _ = tx.send(Msg::ScResolved { token, thing: res });
            ctx.request_repaint();
        }
        Job::Search { token, q } => {
            let mut c = sc.lock().unwrap();
            let had_id = c.client_id().is_some();
            let res = c.search_tracks(&q, 30);
            if !had_id {
                if let Some(id) = c.client_id() {
                    let _ = tx.send(Msg::ClientId(Ok(id.to_string())));
                }
            }
            drop(c);
            let _ = tx.send(Msg::ScSearched { token, result: res });
            ctx.request_repaint();
        }
        Job::Image { key, url } => {
            let dest = paths.artwork_file(&key);
            let res = sc.lock().unwrap().download_image(&url, &dest);
            match res {
                Ok(()) => {
                    let _ = tx.send(Msg::ImageReady { key, path: dest });
                }
                Err(_) => {
                    let _ = tx.send(Msg::ImageFailed(key));
                }
            }
            ctx.request_repaint();
        }
        Job::ImportPlaylist { playlist_id, pl } => {
            let name = pl.title.clone().unwrap_or_else(|| "Плейлист".into());
            let mut full: Vec<ScTrack> = Vec::new();
            let mut skipped = 0usize;
            for t in &pl.tracks {
                if t.id == 0 {
                    skipped += 1;
                    continue;
                }
                let mut track = t.clone();
                if !track.importable() {
                    if let Ok(info) = sc.lock().unwrap().get_track(t.id) {
                        track.complete_from(&info);
                    }
                }
                if track.importable() {
                    full.push(track);
                } else {
                    skipped += 1;
                }
            }
            let _ = tx.send(Msg::ScImported {
                playlist_id,
                tracks: full,
                skipped,
                playlist_name: name,
            });
            ctx.request_repaint();
        }
        Job::Scan(files, playlist) => {
            let _ = tx.send(Msg::PickedFiles(scan(files), playlist));
            ctx.request_repaint();
        }
        Job::Metadata(token, link) => {
            let _ = tx.send(Msg::Metadata(token, link.lookup()));
            ctx.request_repaint();
        }
        Job::Attach(id) => {
            let tx = tx.clone();
            let ctx = ctx.clone();
            thread::spawn(move || {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("Привязать аудиофайл")
                    .add_filter("Аудио", EXTENSIONS)
                    .pick_file()
                {
                    let _ = tx.send(Msg::Attached(id, path));
                    ctx.request_repaint();
                }
            });
        }
        Job::PickFiles(playlist) | Job::PickFolder(playlist) => {
            let folder = matches!(job, Job::PickFolder(_));
            // Диалог блокирует поток — выделим отдельный.
            let tx = tx.clone();
            let ctx = ctx.clone();
            thread::spawn(move || {
                let files = if folder {
                    rfd::FileDialog::new()
                        .set_title("Выбрать папку с музыкой")
                        .pick_folder()
                        .map(|p| vec![p])
                } else {
                    rfd::FileDialog::new()
                        .set_title("Выбрать аудиофайлы")
                        .add_filter("Аудио", EXTENSIONS)
                        .pick_files()
                };
                if let Some(files) = files {
                    let _ = tx.send(Msg::PickedFiles(scan(files), playlist));
                }
                ctx.request_repaint();
            });
        }
    }
}

fn load_track(
    track: &Track,
    tx: &Sender<Msg>,
    ctx: &egui::Context,
    sc: &Arc<Mutex<ScClient>>,
    paths: &Arc<Paths>,
) -> Result<(), String> {
    // 1. Локальный файл с аудио.
    let audio_file: PathBuf = match &track.source {
        TrackSource::Service { file: None, .. } => {
            return Err("Привяжите аудиофайл в меню трека".into())
        }
        TrackSource::Local { path }
        | TrackSource::Service {
            file: Some(path), ..
        } => {
            if !path.exists() {
                return Err("файл не найден".into());
            }
            path.clone()
        }
        TrackSource::SoundCloud { sc_id, permalink } => {
            let _ = permalink;
            if let Some(p) = paths.find_sc_audio(*sc_id) {
                p
            } else {
                // Трек запрашиваем напрямую по id — надёжнее /resolve.
                let sc_track = sc.lock().unwrap().get_track(*sc_id)?;
                let base = paths.sc_audio_base(*sc_id);
                let file = {
                    let mut c = sc.lock().unwrap();
                    c.fetch_track_audio(&sc_track, &base, &mut |pct, stage| {
                        let _ = tx.send(Msg::Progress {
                            track_id: track.id,
                            pct,
                            stage: stage.into(),
                        });
                    })?
                };
                file
            }
        }
    };

    // 2. Декодирование.
    let _ = tx.send(Msg::Progress {
        track_id: track.id,
        pct: -1.0,
        stage: "декодирование".into(),
    });
    ctx.request_repaint();
    let (mut audio, peaks) = decoder::decode_file(&audio_file, track.analysis.is_none())?;
    let mut track = track.clone();
    if let Some(bytes) = audio
        .cover
        .take()
        .filter(|_| !matches!(track.source, TrackSource::SoundCloud { .. }))
    {
        if let Ok(img) = image::load_from_memory(&bytes) {
            let path = paths.artwork_file(&format!("local-{}", track.id));
            if img.thumbnail(384, 384).to_rgb8().save(&path).is_ok() {
                track.artwork = Some(path);
            }
        }
    }

    // 3. Пики волны (для отрисовки; «лучшая часть» — только вручную).
    let analysis = peaks.map(Analysis::new);

    let _ = tx.send(Msg::Ready {
        track,
        audio: Arc::new(audio),
        analysis,
    });
    ctx.request_repaint();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scan_nested_directories_once() {
        let root = std::env::temp_dir().join(format!("purpleplay-scan-{}", std::process::id()));
        let nested = root.join("1/2/3/4/5");
        std::fs::create_dir_all(&nested).unwrap();
        let song = nested.join("SONG.WAV");
        std::fs::write(&song, []).unwrap();
        std::fs::write(root.join("readme.txt"), []).unwrap();
        assert_eq!(
            scan(vec![song.clone(), root.clone(), nested]),
            vec![song.canonicalize().unwrap()]
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}

#[test]
fn playlist_preview_preserves_order_and_missing_rows() {
    let mut tracks:Vec<ScTrack>=serde_json::from_str(r#"[{"id":1,"title":"First","duration":2000,"user":{"username":"A"},"permalink_url":"a"},{"id":2},{"id":3},{"id":4,"title":" "},{"id":2}]"#).unwrap();
    complete_preview(&mut tracks, |ids| {
        assert_eq!(ids, &[2, 3, 4, 2]);
        serde_json::from_str(r#"[{"id":4,"title":"Fourth","permalink_url":"d"},{"id":2,"title":"Second","duration":80000,"user":{"username":"B"},"permalink_url":"b"}]"#).unwrap()
    });
    assert_eq!(tracks[0].title(), "First");
    assert_eq!(tracks[1].duration_secs(), 80.);
    assert_eq!(tracks[1].artist(), "B");
    assert!(!tracks[2].importable());
    assert_eq!(tracks[3].title(), "Fourth");
    assert_eq!(tracks[4].title(), "Second");
}
