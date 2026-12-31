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

pub static TOKEN: AtomicU64 = AtomicU64::new(1);

pub fn next_token() -> u64 {
    TOKEN.fetch_add(1, Ordering::Relaxed)
}

pub enum Msg {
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
    PickedFiles(Vec<PathBuf>),
    ClientId(Result<String, String>),
    /// Импорт плейлиста SC завершён: полные метаданные треков + счётчик
    /// пропущенных (недоступных) треков.
    ScImported {
        tracks: Vec<ScTrack>,
        skipped: usize,
        playlist_name: String,
    },
}

pub enum Job {
    Load { track: Track },
    Resolve { token: u64, url: String },
    Search { token: u64, q: String },
    Image { key: String, url: String },
    PickFiles,
    /// Импорт плейлиста в фоне: дозапрос полных метаданных «сниппетов»
    /// (в ответе плейлиста часть треков без названия/исполнителя/потока).
    ImportPlaylist { pl: Box<ScPlaylist> },
}

pub struct Workers {
    pub jobs: Sender<Job>,
}

impl Workers {
    pub fn send(&self, job: Job) {
        let _ = self.jobs.send(job);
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
    for _ in 0..3 {
        let rx = job_rx.clone();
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
    let _ = tx; // канал уже клонирован в воркеры
    Workers { jobs: job_tx }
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
            let had_id = sc.lock().unwrap().client_id().is_some();
            if let Err(e) = load_track(&track, tx, ctx, sc, paths) {
                let _ = tx.send(Msg::Failed {
                    track_id: track.id,
                    title: track.title.clone(),
                    error: e,
                });
                let _ = tx.send(Msg::Progress {
                    track_id: track.id,
                    pct: 1.0,
                    stage: String::new(),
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
            let res = c.resolve(&url);
            if !had_id {
                if let Some(id) = c.client_id() {
                    let _ = tx.send(Msg::ClientId(Ok(id.to_string())));
                }
            }
            drop(c);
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
                Err(e) => {
                    let _ = tx.send(Msg::Failed {
                        track_id: 0,
                        title: String::new(),
                        error: format!("обложка: {e}"),
                    });
                }
            }
            ctx.request_repaint();
        }
        Job::ImportPlaylist { pl } => {
            let name = pl.title.clone().unwrap_or_else(|| "Плейлист".into());
            let mut full: Vec<ScTrack> = Vec::new();
            let mut skipped = 0usize;
            for t in &pl.tracks {
                if t.id == 0 {
                    skipped += 1;
                    continue;
                }
                // «Сниппет»: в ответе плейлиста у части треков нет
                // названия/исполнителя/потока — дозапрашиваем целиком.
                let incomplete = t.title.is_none()
                    || t.user.is_none()
                    || t.media.as_ref().map(|m| m.transcodings.is_empty()).unwrap_or(true);
                let got = if incomplete {
                    sc.lock().unwrap().get_track(t.id).ok()
                } else {
                    None
                };
                match got {
                    Some(ft) => full.push(ft),
                    None => {
                        if incomplete {
                            // трек недоступен (регион/удалён) — пропускаем
                            skipped += 1;
                        } else {
                            full.push(t.clone());
                        }
                    }
                }
            }
            let _ = tx.send(Msg::ScImported {
                tracks: full,
                skipped,
                playlist_name: name,
            });
            ctx.request_repaint();
        }
        Job::PickFiles => {
            // Диалог блокирует поток — выделим отдельный.
            let tx = tx.clone();
            let ctx = ctx.clone();
            thread::spawn(move || {
                let files = rfd::FileDialog::new()
                    .set_title("Выбрать аудиофайлы")
                    .add_filter(
                        "Аудио",
                        &[
                            "mp3", "flac", "wav", "ogg", "oga", "opus", "m4a", "mp4", "aac",
                            "aiff", "aif", "caf",
                        ],
                    )
                    .pick_files();
                if let Some(files) = files {
                    let _ = tx.send(Msg::PickedFiles(files));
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
        TrackSource::Local { path } => {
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
    let audio = decoder::decode_file(&audio_file)?;

    // 3. Пики волны (для отрисовки; «лучшая часть» — только вручную).
    let analysis = match &track.analysis {
        Some(a) => Some(a.clone()),
        None => Some(Analysis {
            peaks: crate::analyze::peaks(&audio.samples, audio.channels, 1200),
        }),
    };

    let _ = tx.send(Msg::Ready {
        track: track.clone(),
        audio: Arc::new(audio),
        analysis,
    });
    let _ = tx.send(Msg::Progress {
        track_id: track.id,
        pct: 1.0,
        stage: String::new(),
    });
    ctx.request_repaint();
    Ok(())
}

