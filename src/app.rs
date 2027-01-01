//! Состояние приложения: библиотека, очередь, движок, воркеры, горячие клавиши.

use crate::decoder::DecodedAudio;
use crate::engine::Engine;
use crate::library::{url_key, Library, Paths, RepeatMode, Track, TrackSource, FAVORITES_ID};
use crate::loader::{Job, Msg, Workers};
use crate::scclient::{ScClient, ScPlaylist, ScTrack};
use crate::waveform::WaveDrag;
use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum View {
    Library,
    Favorites,
    Playlist(u64),
}

pub struct Toast {
    pub text: String,
    pub danger: bool,
    pub until: Instant,
}

#[derive(Clone)]
pub struct LoadInfo {
    pub stage: String,
    pub pct: f32,
}

pub enum ScResults {
    Search(Vec<ScTrack>),
    Track(Box<ScTrack>),
    Playlist(Box<ScPlaylist>),
}

#[derive(Default)]
pub struct ScDialog {
    pub open: bool,
    pub input: String,
    pub busy: Option<String>,
    pub token: u64,
    pub error: Option<String>,
    pub results: Option<ScResults>,
}

static RNG: AtomicU64 = AtomicU64::new(0x9E3779B97F4A7C15);

fn rand_u64() -> u64 {
    let mut x = RNG.fetch_add(0x9E3779B97F4A7C15, Ordering::Relaxed);
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    x.wrapping_mul(0x2545F4914F6CDD1D)
}

/// Сгенерировать простой WAV (моно 22050 Гц, синус) для демо-библиотеки.
fn write_demo_wav(path: &std::path::Path, freq: f32, secs: u32) {
    use std::io::Write;
    if path.exists() {
        return;
    }
    let rate: u32 = 22050;
    let n = rate * secs;
    let mut data = Vec::with_capacity((n * 2) as usize);
    for i in 0..n {
        let t = i as f32 / rate as f32;
        // лёгкое «биение», чтобы волна выглядела живее
        let env = 0.7 + 0.3 * (std::f32::consts::PI * 2.0 * t / 6.0).sin();
        let v = (0.12 * env * (2.0 * std::f32::consts::PI * freq * t).sin() * 32767.0) as i16;
        data.extend_from_slice(&v.to_le_bytes());
    }
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let Ok(mut f) = std::fs::File::create(path) else {
        return;
    };
    let _ = f.write_all(b"RIFF");
    let _ = f.write_all(&(36 + data.len() as u32).to_le_bytes());
    let _ = f.write_all(b"WAVEfmt ");
    let _ = f.write_all(&16u32.to_le_bytes()); // размер fmt-чанка
    let _ = f.write_all(&1u16.to_le_bytes()); // PCM
    let _ = f.write_all(&1u16.to_le_bytes()); // моно
    let _ = f.write_all(&rate.to_le_bytes());
    let _ = f.write_all(&(rate * 2).to_le_bytes()); // байт/сек
    let _ = f.write_all(&2u16.to_le_bytes()); // выравнивание
    let _ = f.write_all(&16u16.to_le_bytes()); // бит
    let _ = f.write_all(b"data");
    let _ = f.write_all(&(data.len() as u32).to_le_bytes());
    let _ = f.write_all(&data);
}

pub fn random_index(len: usize) -> usize {
    rand_u64() as usize % len.max(1)
}

fn shuffle_vec(v: &mut [u64]) {
    for i in (1..v.len()).rev() {
        let j = (rand_u64() % (i as u64 + 1)) as usize;
        v.swap(i, j);
    }
}

fn load_image_texture(ctx: &egui::Context, path: &std::path::Path) -> Option<TextureHandle> {
    let img = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .decode()
        .ok()?;
    let img = if img.width() > 256 || img.height() > 256 {
        img.thumbnail(256, 256)
    } else {
        img
    };
    let rgba = img.into_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some(ctx.load_texture(
        path.to_string_lossy(),
        ColorImage::from_rgba_unmultiplied(size, &rgba),
        TextureOptions::LINEAR,
    ))
}

pub struct App {
    pub lib: Library,
    pub paths: Arc<Paths>,
    pub view: View,
    pub sel: Option<u64>,
    pub queue: Vec<u64>,
    pub base_queue: Vec<u64>,
    pub qpos: Option<usize>,
    pub now_playing: Option<u64>,
    pub play_target: Option<u64>,
    pub loading: HashMap<u64, LoadInfo>,
    pub engine: Option<Engine>,
    pub workers: Workers,
    pub rx: std::sync::mpsc::Receiver<Msg>,
    #[allow(dead_code)]
    pub sc: Arc<Mutex<ScClient>>,
    pub audio_cache: HashMap<u64, (Arc<DecodedAudio>, u64)>,
    pub cache_tick: u64,
    pub textures: HashMap<String, Option<TextureHandle>>,
    pub art_pending: HashSet<String>,
    pub search: String,
    pub toasts: Vec<Toast>,
    pub sc_win: ScDialog,
    pub import: crate::import::Dialog,
    pub mini: crate::mini::Mini,
    pub last_save: Instant,
    pub wave_drag: WaveDrag,
    /// Позиция открытия ПКМ-меню волны (сек).
    pub wave_menu_pos: Option<f32>,
    pub rename_pl: Option<u64>,
    pub rename_buf: String,
    /// Подряд идущие неудачи загрузки (чтобы не заспамить тостами всю очередь).
    pub fail_streak: u32,
    /// Сколько раз уже сыграли текущий трек (для локальных повторов).
    pub track_plays: HashMap<u64, u32>,
    pending: std::collections::VecDeque<u64>,
    pub art: crate::theme::Art,
    save_failed: bool,
    demo: bool,
    /// Режим UI-теста: дампы состояния/проб, скриншоты по запросу файла.
    pub uitest: Option<UiTest>,
    /// Трей: канал действий меню (показать/выход).
    pub tray: Option<crate::tray::Tray>,
    /// Признак «свернуто в трей» (окно скрыто).
    hidden: Arc<AtomicBool>,
    pub probes: Vec<(String, egui::Rect)>,
}

pub struct UiTest {
    pub dir: PathBuf,
    pub shot_busy: bool,
    /// Куда пишется текущий скриншот (ждём .done-маркер рядом).
    pub shot_dest: Option<PathBuf>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> App {
        crate::theme::apply(&cc.egui_ctx);
        let demo = std::env::var("PURPLEPLAY_DEMO").is_ok();
        let mut paths = Paths::new();
        if demo {
            paths.data.push("demo-session");
            let _ = std::fs::create_dir_all(paths.artwork());
            let _ = std::fs::create_dir_all(paths.sc_cache());
        }
        let paths = Arc::new(paths);
        let lib = if demo {
            Library::empty(paths.library_file())
        } else {
            Library::load(paths.library_file())
        };
        let sc = Arc::new(Mutex::new(ScClient::new()));
        sc.lock()
            .unwrap()
            .set_client_id(lib.settings.sc_client_id.clone());

        let (tx, rx) = std::sync::mpsc::channel();
        let workers = crate::loader::spawn(tx, cc.egui_ctx.clone(), sc.clone(), paths.clone());

        // Локальные треки без анализа — дозаполнить в фоне.
        let pending = lib
            .tracks
            .iter()
            .filter(|t| {
                t.analysis.is_none()
                    && matches!(
                        t.source,
                        TrackSource::Local { .. } | TrackSource::Service { file: Some(_), .. }
                    )
            })
            .map(|t| t.id)
            .collect();
        let mut app = App {
            lib,
            paths,
            view: View::Library,
            sel: None,
            queue: vec![],
            base_queue: vec![],
            qpos: None,
            now_playing: None,
            play_target: None,
            loading: HashMap::new(),
            engine: Engine::new().ok(),
            workers,
            rx,
            sc,
            audio_cache: HashMap::new(),
            cache_tick: 0,
            textures: HashMap::new(),
            art_pending: HashSet::new(),
            search: String::new(),
            toasts: vec![],
            sc_win: ScDialog::default(),
            import: Default::default(),
            mini: Default::default(),
            last_save: Instant::now(),
            wave_drag: WaveDrag::new(),
            wave_menu_pos: None,
            rename_pl: None,
            rename_buf: String::new(),
            fail_streak: 0,
            track_plays: HashMap::new(),
            pending,
            demo,
            save_failed: false,
            art: crate::theme::Art::new(&cc.egui_ctx),
            tray: None,
            hidden: Arc::new(AtomicBool::new(false)),

            uitest: std::env::var("PURPLEPLAY_UI_TEST").ok().map(|dir| UiTest {
                dir: PathBuf::from(dir),
                shot_busy: false,
                shot_dest: None,
            }),
            probes: vec![],
        };
        if let Some(reason) = app.lib.read_error.clone() {
            app.toast(
                format!("{reason}. Сохранение отключено для защиты библиотеки."),
                true,
            );
        }
        if app.demo {
            app.load_demo();
        }
        // Сохранённые громкость/скорость — сразу в движок.
        app.apply_engine_settings();

        // Трей (Windows/macOS) и
        // фоновый наблюдатель за повторным запуском .exe. В UI-тесте не
        // создаём: тестовые копии не должны спорить с настоящим треем и
        // забирать чужой запрос «показать окно».
        if app.uitest.is_none() {
            crate::tray::spawn_restore_watcher(&cc.egui_ctx, app.hidden.clone());
            let (rgba, w, h) = crate::gen_tray_icon();
            app.tray = crate::tray::create(&rgba, w, h, &cc.egui_ctx);
        }
        app
    }

    /// Демонстрационная библиотека (для скриншотов/тестов UI).
    fn load_demo(&mut self) {
        // (название, исполнитель, частота синуса для генерации).
        // Локальные демо-треки — НАСТОЯЩИЕ wav-файлы (60 c), так что в тестах
        // воспроизведение, кэш декодирования и очередь проверяются по-настоящему.
        let demo: &[(&str, &str, f32)] = &[
            ("Neon Drive", "Violet Waves", 220.0),
            ("Midnight Static", "Lo-Fi Ghost", 196.0),
            ("Solar Drift", "Synth Cat", 261.6),
            ("Deep Focus (Extended Mix)", "Ambient Room", 174.6),
            ("Bass Cathedral", "Subwoofer Cult", 110.0),
            ("Night Runner", "Chrome Fox", 293.7),
            ("Ultra Violet", "Prism Youth", 329.6),
            ("Slow Orbit", "Violet Waves", 247.0),
        ];
        let wav_dir = self.paths.data.join("demo");
        let _ = std::fs::create_dir_all(&wav_dir);
        let mut ids = vec![];
        for (i, (title, artist, freq)) in demo.iter().enumerate() {
            // синтетическая волна (детерминированная)
            let mut peaks = Vec::with_capacity(1200);
            let mut x = (i as u64 + 1) * 2654435761;
            for k in 0..1200 {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                let r = (x >> 32) as f32 / u32::MAX as f32;
                let base = 0.35 + 0.45 * (k as f32 / 1200.0 * std::f32::consts::PI).sin().abs();
                let v = (base * (0.35 + 0.65 * r) + 0.2 * (k as f32 / 27.0).sin().abs()).min(1.0);
                peaks.push(v);
            }
            let id = self.lib.next_track_id();
            let path = wav_dir.join(format!("demo{i}.wav"));
            write_demo_wav(&path, *freq, 60);
            let source = TrackSource::Local { path };
            let track = Track {
                id,
                title: title.to_string(),
                artist: artist.to_string(),
                duration: 60.0,
                source,
                artwork_url: None,
                artwork: None,
                analysis: Some(crate::library::Analysis::new(peaks)),
                highlight: if i == 0 { Some((12.0, 24.0)) } else { None },
                volume: None,
                // у демо-трека №3 — 3 проигрывания подряд (для теста/демо)
                play_count: if i == 2 { Some(3) } else { None },
                added_at: Paths::now_unix().saturating_sub(i as u64 * 3600),
            };
            self.lib.add_track(track);
            ids.push(id);
        }
        let pl = self.lib.add_playlist("Ночной драйв".into());
        if let Some(p) = self.lib.playlist_mut(pl) {
            p.track_ids = ids[..5].to_vec();
            p.track_ids.push(ids[7]);
        }
        self.lib.toggle_favorite(ids[1]);
        self.lib.toggle_favorite(ids[4]);
        for (name, tracks) in [
            ("Для работы", vec![ids[3], ids[1], ids[6]]),
            ("На повторе", vec![ids[5], ids[0]]),
        ] {
            let pid = self.lib.add_playlist(name.into());
            self.lib.playlist_mut(pid).unwrap().track_ids = tracks;
        }
        let queue = self.lib.playlist(pl).unwrap().track_ids.clone();
        self.base_queue = queue.clone();
        self.queue = queue;
        self.qpos = Some(0);
        self.now_playing = Some(self.queue[0]);
        self.view = View::Playlist(pl);
    }

    /// Зарегистрировать прямоугольник виджета для UI-теста.
    pub fn probe(&mut self, name: &str, rect: egui::Rect) {
        if self.uitest.is_some() {
            self.probes.push((name.to_string(), rect));
        }
    }

    pub fn toast(&mut self, text: impl Into<String>, danger: bool) {
        self.toasts.push(Toast {
            text: text.into(),
            danger,
            until: Instant::now() + Duration::from_secs(4),
        });
        if self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
    }

    // Только путь и метаданные, без PCM и обложек.
    fn cache_put(&mut self, id: u64, a: Arc<DecodedAudio>) {
        self.cache_tick += 1;
        self.audio_cache.insert(id, (a, self.cache_tick));
        if self.audio_cache.len() > 64 {
            let keep = self.play_target.or(self.now_playing);
            let victim = self
                .audio_cache
                .iter()
                .filter(|(k, _)| Some(**k) != keep && **k != id)
                .min_by_key(|(_, (_, tick))| *tick)
                .map(|(&k, _)| k);
            if let Some(key) = victim {
                self.audio_cache.remove(&key);
            }
        }
    }

    pub fn hide_to_tray(&mut self, ctx: &egui::Context) {
        self.hidden.store(true, Ordering::Relaxed);
        self.textures.retain(|_, t| t.is_none());
        crate::tray::hide_window(ctx);
    }

    fn save_changes(&mut self) {
        if self.demo || !self.lib.dirty || self.lib.read_error.is_some() {
            return;
        }
        match self.lib.save() {
            Ok(()) => self.save_failed = false,
            Err(e) => {
                if !self.save_failed {
                    self.toast(format!("Не удалось сохранить библиотеку: {e}"), true);
                }
                self.save_failed = true;
            }
        }
    }

    pub fn remove_track(&mut self, id: u64) {
        self.lib.remove_track(id);
        self.queue.retain(|&i| i != id);
        self.base_queue.retain(|&i| i != id);
        self.pending.retain(|&i| i != id);
        self.track_plays.remove(&id);
        self.loading.remove(&id);
        self.audio_cache.remove(&id);
        if self.sel == Some(id) {
            self.sel = None;
        }
        if self.now_playing == Some(id) {
            self.now_playing = None;
            self.play_target = None;
            if let Some(e) = &mut self.engine {
                e.stop();
            }
        }
        self.qpos = self.queue.iter().position(|&i| Some(i) == self.now_playing);
    }

    fn cache_get(&self, id: u64) -> Option<Arc<DecodedAudio>> {
        self.audio_cache.get(&id).map(|(a, _)| a.clone())
    }

    // ---------- Загрузка треков ----------

    pub fn enqueue_load(&mut self, id: u64) {
        if self.loading.contains_key(&id) {
            return;
        }
        let Some(track) = self.lib.track(id).cloned() else {
            return;
        };
        self.submit_track(track);
    }

    fn submit_track(&mut self, track: Track) {
        self.loading.insert(
            track.id,
            LoadInfo {
                stage: "ожидание".into(),
                pct: -1.0,
            },
        );
        self.workers.send(Job::Load { track });
    }

    pub fn load_or_play(&mut self, id: u64) {
        // ручной запуск: счётчик локальных повторов начинается заново
        if self.lib.track(id).is_none() {
            return;
        }
        self.wave_drag = WaveDrag::default();
        self.wave_menu_pos = None;
        self.track_plays.remove(&id);
        self.now_playing = Some(id);
        if self.audio_cache.contains_key(&id) {
            self.start_playback(id);
        } else {
            // Трек ещё не готов (скачивается/декодируется): останавливаем
            // текущее воспроизведение и ЖДЁМ именно этот трек — никакие
            // другие по очереди не запускаются, пока он не готов или
            // не выдана окончательная ошибка.
            self.play_target = Some(id);
            if let Some(e) = &mut self.engine {
                e.stop();
            }
            self.enqueue_load(id);
        }
    }

    fn ensure_engine(&mut self) {
        if self.engine.is_none() {
            self.engine = Engine::new().ok();
            self.apply_engine_settings();
        }
    }

    /// Применить сохранённые громкость/скорость к движку — без этого
    /// после перезапуска звук шёл бы на максимуме при верном ползунке.
    fn apply_engine_settings(&mut self) {
        let vol = self.effective_volume(self.now_playing);
        let speed = self.lib.settings.speed;
        if let Some(e) = &mut self.engine {
            e.set_volume(vol);
            e.set_speed(speed);
        }
    }

    fn start_playback(&mut self, id: u64) {
        let Some(audio) = self.cache_get(id) else {
            self.play_target = Some(id);
            self.enqueue_load(id);
            return;
        };
        self.fail_streak = 0;
        self.ensure_engine();
        let dur = audio.duration();
        let hl = self.lib.track(id).and_then(|t| t.highlight);
        let range = if self.lib.settings.play_hl_only {
            hl.filter(|&(s, e)| s >= 0.0 && e <= dur && e - s >= 1.0)
                .unwrap_or((0.0, dur))
        } else {
            (0.0, dur)
        };
        // В UI-тесте стартуем на паузе (детерминированное состояние движка).
        let start_paused = self.uitest.is_some();
        let ev = self.effective_volume(Some(id));
        match &mut self.engine {
            Some(e) => {
                e.set_volume(ev);
                e.play(id, audio, range, 0.0, start_paused);
            }
            None => self.toast(
                "Аудиоустройство не найдено — воспроизведение недоступно",
                true,
            ),
        }
        self.now_playing = Some(id);
        self.play_target = None;
        if self.engine.is_some() {
            self.prefetch_next();
        }
    }

    fn prefetch_next(&mut self) {
        let wrap = self.lib.settings.repeat == RepeatMode::All;
        let Some(next) = self.next_index(wrap) else {
            return;
        };
        let id = self.queue[next];
        if !self.audio_cache.contains_key(&id) {
            self.enqueue_load(id);
        }
    }

    // ---------- Очередь ----------

    pub fn play_from(&mut self, mut list: Vec<u64>, idx: usize) {
        let selected = list.get(idx).copied();
        list.retain(|&id| {
            self.lib
                .track(id)
                .is_some_and(|t| t.external_link().is_none())
        });
        if list.is_empty() {
            self.toast(
                "Откройте трек в сервисе или привяжите файл через меню трека",
                false,
            );
            return;
        }
        self.fail_streak = 0;
        let idx = list
            .iter()
            .position(|&id| Some(id) == selected)
            .unwrap_or(0);
        self.base_queue = list.clone();
        if self.lib.settings.shuffle {
            // перемешанная очередь начинается с кликнутого трека
            let mut rest = list;
            let first = rest.remove(idx);
            shuffle_vec(&mut rest);
            self.queue = vec![first];
            self.queue.extend(rest);
            self.qpos = Some(0);
        } else {
            // очередь = список как есть, курсор — на кликнутом треке
            self.queue = list;
            self.qpos = Some(idx);
        }
        let id = self.queue[self.qpos.unwrap_or(0)];
        self.load_or_play(id);
    }

    fn next_index(&self, wrap: bool) -> Option<usize> {
        let qp = self.qpos?;
        if qp + 1 < self.queue.len() {
            Some(qp + 1)
        } else if wrap && !self.queue.is_empty() {
            Some(0)
        } else {
            None
        }
    }

    fn prev_index(&self, wrap: bool) -> Option<usize> {
        let qp = self.qpos?;
        if qp > 0 {
            Some(qp - 1)
        } else if wrap && !self.queue.is_empty() {
            Some(self.queue.len() - 1)
        } else {
            None
        }
    }

    pub fn next_track(&mut self, manual: bool) {
        if manual {
            self.fail_streak = 0;
        }
        let wrap = manual || self.lib.settings.repeat == RepeatMode::All;
        match self.next_index(wrap) {
            Some(i) => {
                self.qpos = Some(i);
                let id = self.queue[i];
                self.load_or_play(id);
            }
            None => {
                if let Some(e) = &mut self.engine {
                    e.stop();
                }
            }
        }
    }

    pub fn prev_track(&mut self) {
        let pos = self
            .engine
            .as_ref()
            .and_then(|e| e.position())
            .unwrap_or(0.0);
        if pos > 3.0 {
            self.seek_abs(0.0);
            return;
        }
        self.previous_item();
    }
    pub fn previous_item(&mut self) {
        match self.prev_index(true) {
            Some(i) => {
                self.qpos = Some(i);
                let id = self.queue[i];
                self.load_or_play(id);
            }
            None => self.seek_abs(0.0),
        }
    }

    fn on_track_end(&mut self) {
        // Пользователь запустил трек, который ещё грузится: очередь стоит
        // на паузе до его готовности (или окончательной ошибки).
        if self.play_target.is_some() {
            return;
        }
        let id = self.now_playing;
        if self.lib.settings.repeat == RepeatMode::One {
            if let Some(id) = id {
                if self.audio_cache.contains_key(&id) {
                    self.start_playback(id);
                } else {
                    self.load_or_play(id);
                }
            }
            return;
        }
        // Локальные повторы трека: играет N раз подряд, потом дальше.
        if let Some(id) = id {
            let want = self.lib.track(id).map(|t| t.repeat_count()).unwrap_or(1);
            let played = self.track_plays.entry(id).or_insert(1);
            if *played < want {
                *played += 1;
                if self.audio_cache.contains_key(&id) {
                    self.start_playback(id);
                } else {
                    self.load_or_play(id);
                }
                return;
            }
            self.track_plays.remove(&id);
        }
        self.next_track(false);
    }

    // ---------- Управление ----------

    pub fn toggle_play(&mut self) {
        let playing = self
            .engine
            .as_ref()
            .map(|e| e.is_playing_track())
            .unwrap_or(false);
        if playing {
            let e = self.engine.as_mut().unwrap();
            if e.paused() {
                e.resume();
            } else {
                e.pause();
            }
            return;
        }
        if self.play_target.take().is_some() {
            self.toast("Запуск отменён", false);
            return;
        }
        if self.queue.is_empty() {
            let list = self.view_track_ids();
            if list.is_empty() {
                self.toast("В этом списке пока нет треков", false);
                return;
            }
            self.play_from(list, 0);
        } else {
            let i = self.qpos.unwrap_or(0).min(self.queue.len() - 1);
            self.qpos = Some(i);
            self.load_or_play(self.queue[i]);
        }
    }

    pub fn seek_abs(&mut self, abs: f32) {
        let Some(e) = &mut self.engine else { return };
        let Some(id) = e.current_track() else { return };
        let Some(range) = e.range() else { return };
        let Some(audio) = e.audio() else { return };
        let pos_in = (abs - range.0).clamp(0.0, (range.1 - range.0).max(0.0));
        let paused = e.paused();
        e.play(id, audio, range, pos_in, paused);
    }

    pub fn position_abs(&self) -> Option<f32> {
        self.engine.as_ref().and_then(|e| e.abs_position())
    }

    /// Фактическая громкость: глобальная × локальный множитель трека.
    pub fn effective_volume(&self, id: Option<u64>) -> f32 {
        let g = if self.lib.settings.muted {
            0.0
        } else {
            self.lib.settings.volume
        };
        let m = id
            .and_then(|i| self.lib.track(i))
            .map(|t| t.volume_mult())
            .unwrap_or(1.0);
        // Локальный множитель трека — до 500%, поэтому итог тоже до 5.0.
        (g * m).clamp(0.0, 5.0)
    }

    pub fn set_volume(&mut self, v: f32) {
        let v = v.clamp(0.0, 1.0);
        self.lib.settings.volume = v;
        self.lib.settings.muted = false;
        self.lib.mark_dirty();
        let ev = self.effective_volume(self.now_playing);
        if let Some(e) = &mut self.engine {
            e.set_volume(ev);
        }
    }

    pub fn toggle_mute(&mut self) {
        if self.lib.settings.volume <= 0.001 {
            self.lib.settings.volume = 0.5;
            self.lib.settings.muted = false;
        } else {
            self.lib.settings.muted = !self.lib.settings.muted;
        }
        self.lib.mark_dirty();
        let ev = self.effective_volume(self.now_playing);
        if let Some(e) = &mut self.engine {
            e.set_volume(ev);
        }
    }

    /// Локальная громкость трека (меню ⋯). None = обычная (100%).
    pub fn set_track_volume(&mut self, id: u64, v: Option<f32>) {
        if let Some(t) = self.lib.track_mut(id) {
            t.volume = v.map(|x| x.clamp(0.0, 5.0));
        }
        self.lib.mark_dirty();
        if self.now_playing == Some(id) {
            let ev = self.effective_volume(Some(id));
            if let Some(e) = &mut self.engine {
                e.set_volume(ev);
            }
        }
    }

    /// Цикл локальных повторов трека: 1 → 2 → 3 → 5 → 10 → 1.
    pub fn cycle_track_repeat(&mut self, id: u64) {
        let next = match self.lib.track(id).map(|t| t.repeat_count()) {
            Some(1) | None => 2,
            Some(2) => 3,
            Some(3) => 5,
            Some(5) => 10,
            _ => 1,
        };
        if let Some(t) = self.lib.track_mut(id) {
            t.play_count = if next == 1 { None } else { Some(next) };
        }
        self.track_plays.remove(&id);
        self.lib.mark_dirty();
    }

    pub fn set_speed(&mut self, v: f32) {
        let abs = self.position_abs();
        let v = v.clamp(0.5, 2.5);
        self.lib.settings.speed = v;
        self.lib.mark_dirty();
        if let Some(e) = &mut self.engine {
            e.set_speed(v);
        }
        if let Some(abs) = abs {
            self.seek_abs(abs); // пересборка, чтобы позиция не «прыгнула»
        }
    }

    pub fn toggle_shuffle(&mut self) {
        self.lib.settings.shuffle = !self.lib.settings.shuffle;
        self.lib.mark_dirty();
        let cur = self.now_playing;
        if self.lib.settings.shuffle {
            let qp = self.qpos.unwrap_or(0);
            if qp + 1 < self.queue.len() {
                let mut tail = self.queue.split_off(qp + 1);
                shuffle_vec(&mut tail);
                self.queue.extend(tail);
            }
        } else {
            self.queue = self.base_queue.clone();
            if let Some(id) = cur {
                self.qpos = self.queue.iter().position(|&i| i == id);
            }
        }
    }

    pub fn cycle_repeat(&mut self) {
        self.lib.settings.repeat = self.lib.settings.repeat.next();
        self.lib.mark_dirty();
    }

    /// Переключить «играть только лучшую часть» (сохраняется между запусками).
    pub fn toggle_hl_playback(&mut self) {
        self.lib.settings.play_hl_only = !self.lib.settings.play_hl_only;
        self.lib.mark_dirty();
        self.refresh_range();
    }

    pub fn refresh_range(&mut self) {
        let Some(e) = &mut self.engine else { return };
        let (Some(id), Some(audio)) = (e.current_track(), e.audio()) else {
            return;
        };
        let dur = audio.duration();
        let range = self
            .lib
            .track(id)
            .and_then(|t| t.highlight)
            .filter(|&(s, b)| {
                self.lib.settings.play_hl_only && s >= 0.0 && b <= dur && b - s >= 1.0
            })
            .unwrap_or((0.0, dur));
        if e.range() == Some(range) {
            return;
        }
        let abs = e.abs_position().unwrap_or_default();
        let pos = if abs >= range.0 && abs < range.1 {
            abs - range.0
        } else {
            0.0
        };
        e.play(id, audio, range, pos, e.paused());
    }

    // ---------- Библиотека ----------

    pub fn view_track_ids(&self) -> Vec<u64> {
        let q = self.search.trim().to_lowercase();
        let mut ids: Vec<u64> = match self.view {
            View::Library => {
                let mut tracks: Vec<_> =
                    self.lib.tracks.iter().map(|t| (t.added_at, t.id)).collect();
                tracks.sort_unstable_by(|a, b| b.cmp(a));
                tracks.into_iter().map(|(_, id)| id).collect()
            }
            View::Favorites => self
                .lib
                .playlist(FAVORITES_ID)
                .map(|p| p.track_ids.clone())
                .unwrap_or_default(),
            View::Playlist(id) => self
                .lib
                .playlist(id)
                .map(|p| p.track_ids.clone())
                .unwrap_or_default(),
        };
        if !q.is_empty() {
            ids.retain(|&i| {
                self.lib
                    .track(i)
                    .map(|t| {
                        t.title.to_lowercase().contains(&q) || t.artist.to_lowercase().contains(&q)
                    })
                    .unwrap_or(false)
            });
        }
        ids
    }

    pub fn import_target(&self) -> Option<u64> {
        match self.view {
            View::Library => None,
            View::Favorites => Some(FAVORITES_ID),
            View::Playlist(id) => Some(id),
        }
    }

    fn add_local_files(&mut self, files: Vec<PathBuf>, target: Option<u64>) {
        if files.is_empty() {
            self.toast("Поддерживаемых аудиофайлов не найдено", true);
            return;
        }
        let mut ids = Vec::new();
        let known: HashMap<PathBuf, u64> = self
            .lib
            .tracks
            .iter()
            .filter_map(|t| match &t.source {
                TrackSource::Local { path } => Some((path.clone(), t.id)),
                _ => None,
            })
            .collect();
        let before = self.lib.tracks.len();
        for path in files {
            let id = match known.get(&path) {
                Some(&id) => id,
                None => self.add_local_one(path),
            };
            ids.push(id);
        }
        let mut added = self.lib.tracks.len() - before;
        if let Some(pid) = target {
            if pid == FAVORITES_ID {
                self.lib.favorites_mut();
            }
            if let Some(p) = self.lib.playlist_mut(pid) {
                let mut known: HashSet<_> = p.track_ids.iter().copied().collect();
                let n = p.track_ids.len();
                p.track_ids
                    .extend(ids.into_iter().filter(|i| known.insert(*i)));
                added = p.track_ids.len() - n;
                if added > 0 {
                    self.lib.mark_dirty();
                }
            }
        }
        if self.import_target() == target {
            self.search.clear();
        }
        if added == 0 {
            self.toast("Эти треки уже добавлены", false);
        } else {
            self.toast(format!("Добавлено треков: {added}"), false);
        }
    }

    fn add_local_one(&mut self, canon: PathBuf) -> u64 {
        let title = canon
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "Без названия".into());
        let id = self.lib.next_track_id();
        let track = Track {
            id,
            title,
            artist: String::new(),
            duration: 0.0,
            source: TrackSource::Local { path: canon },
            artwork_url: None,
            artwork: None,
            analysis: None,
            highlight: None,
            volume: None,
            play_count: None,
            added_at: Paths::now_unix(),
        };
        self.lib.add_track(track);
        self.pending.push_back(id);
        id
    }

    fn repair_metadata(&mut self, t: &ScTrack) {
        let Some(id) = self.lib.sc_track(t.id).map(|v| v.id) else {
            return;
        };
        let Some(old) = self.lib.track_mut(id) else {
            return;
        };
        let mut changed = false;
        if (old.title.trim().is_empty() || old.title == "Без названия") && t.named() {
            old.title = t.title();
            changed = true;
        }
        if old.artist.trim().is_empty() && !t.artist().is_empty() {
            old.artist = t.artist();
            changed = true;
        }
        if old.duration <= 0.0 && t.duration_secs() > 0.0 {
            old.duration = t.duration_secs();
            changed = true;
        }
        if old.artwork_url.is_none() && t.artwork_url.is_some() {
            old.artwork_url = t.artwork_url.clone();
            changed = true;
        }
        if changed {
            self.lib.mark_dirty();
        }
    }

    /// Добавление SC-трека в библиотеку. Возвращает id (0, если трек битый).
    pub fn add_sc_track(&mut self, t: &ScTrack) -> u64 {
        if t.id == 0 {
            return 0;
        }
        if let Some(existing) = self.lib.sc_track(t.id) {
            let id = existing.id;
            self.repair_metadata(t);
            return id;
        }
        let permalink = t.permalink_url.clone().unwrap_or_default();
        if permalink.is_empty() {
            return 0;
        }
        let id = self.lib.next_track_id();
        let artwork_url = t
            .artwork_url
            .clone()
            .map(|u| u.replace("-large.jpg", "-t500x500.jpg"));
        let key = artwork_url.as_deref().map(url_key);
        let artwork = key
            .as_deref()
            .filter(|k| self.paths.artwork_file(k).exists())
            .map(|k| self.paths.artwork_file(k));
        let track = Track {
            id,
            title: t.title(),
            artist: t.artist(),
            duration: t.duration_secs(),
            source: TrackSource::SoundCloud {
                sc_id: t.id,
                permalink,
            },
            artwork_url: artwork_url.clone(),
            artwork,
            analysis: None,
            highlight: None,
            volume: None,
            play_count: None,
            added_at: Paths::now_unix(),
        };
        self.lib.add_track(track);
        if let Some(url) = artwork_url {
            self.enqueue_image(url);
        }
        id
    }

    /// Импорт плейлиста SC — в фоне (дозапрос метаданных сниппетов).
    pub fn import_sc_playlist(&mut self, pl: &ScPlaylist) {
        let name = pl
            .title
            .clone()
            .unwrap_or_else(|| "Плейлист SoundCloud".into());
        let pl_id = self.lib.add_playlist(name.clone());
        // Полные треки добавим по готовности; плейлист заполнится тогда же.

        self.toast("Импорт плейлиста: запрашиваю данные треков…", false);
        self.workers.send(Job::ImportPlaylist {
            playlist_id: pl_id,
            pl: Box::new(pl.clone()),
        });
    }

    /// Готовые (полные) треки импортированного плейлиста.
    fn finish_sc_import(&mut self, pl_id: u64, tracks: Vec<ScTrack>, skipped: usize, name: String) {
        if self.lib.playlist(pl_id).is_none() {
            return;
        }
        let mut n = 0;
        for t in &tracks {
            let id = self.add_sc_track(t);
            if id != 0 {
                if let Some(p) = self.lib.playlist_mut(pl_id) {
                    if !p.track_ids.contains(&id) {
                        p.track_ids.push(id);
                        n += 1;
                        self.lib.mark_dirty();
                    }
                }
            }
        }
        self.search.clear();
        self.view = View::Playlist(pl_id);
        let skip_note = if skipped > 0 {
            format!(", пропущено {skipped} (недоступны)")
        } else {
            String::new()
        };
        self.toast(
            format!("Импортирован плейлист «{name}» ({n} треков{skip_note})"),
            false,
        );
    }

    pub fn enqueue_image(&mut self, url: String) {
        let key = url_key(&url);
        if self.art_pending.contains(&key) {
            return;
        }
        if self.paths.artwork_file(&key).exists() {
            return;
        }
        self.art_pending.insert(key.clone());
        self.workers.send(Job::Image { key, url });
    }

    /// Текстура обложки трека (грузит из кэша по мере надобности).
    pub fn artwork_tex(&mut self, ctx: &egui::Context, track_id: u64) -> Option<TextureHandle> {
        let track = self.lib.track(track_id)?;
        if let Some(url) = track.artwork_url.clone() {
            return self.url_tex(ctx, &url);
        }
        let path = track.artwork.as_ref()?;
        let key = format!("local-{track_id}");
        self.textures
            .entry(key)
            .or_insert_with(|| load_image_texture(ctx, path))
            .clone()
    }

    /// Текстура произвольной картинки по URL (для диалога поиска).
    pub fn url_tex(&mut self, ctx: &egui::Context, url: &str) -> Option<TextureHandle> {
        let key = url_key(url);
        let path = self.paths.artwork_file(&key);
        let tkey = format!("u{key}");
        if let Some(t) = self.textures.get(&tkey) {
            return t.clone();
        }
        if !path.exists() {
            self.enqueue_image(url.to_string());
            return None;
        }
        let tex = load_image_texture(ctx, &path);
        self.textures.insert(tkey, tex.clone());
        tex
    }

    // ---------- Сообщения от воркеров ----------

    fn drain_msgs(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Metadata(token, data) => {
                    if self.import.pending == Some(token) {
                        self.import.pending = None;
                        if let Some(mut meta) = data {
                            if meta.artist.is_empty() {
                                meta.artist = std::mem::take(&mut self.import.meta.artist);
                            }
                            self.import.meta = meta;
                        } else {
                            self.import.message =
                                "Сервис не вернул данные. Введите название вручную.".into();
                        }
                    }
                }
                Msg::Attached(id, path) => {
                    if self.loading.contains_key(&id) {
                        self.toast("Дождитесь загрузки трека", false);
                        continue;
                    }
                    // Сначала проверяем файл в воркере. До успешного декодирования
                    // исходная ссылка и прежняя привязка остаются в библиотеке.
                    if let Some(mut track) = self.lib.track(id).cloned() {
                        if let TrackSource::Service { file, .. } = &mut track.source {
                            *file = Some(path);
                            track.analysis = None;
                            track.artwork = None;
                            self.submit_track(track);
                        }
                    }
                }
                Msg::Ready {
                    track,
                    audio,
                    analysis,
                } => {
                    if self.lib.track(track.id).is_none() {
                        continue;
                    }
                    let dur = audio.duration();
                    let id = track.id;
                    let mut title = track.title.clone();
                    let mut artist = track.artist.clone();
                    if matches!(track.source, TrackSource::Local { .. }) {
                        if let Some(t) = audio.title.clone() {
                            if !t.is_empty() {
                                title = t;
                            }
                        }
                        if let Some(a) = audio.artist.clone() {
                            if !a.is_empty() {
                                artist = a;
                            }
                        }
                    }
                    let mut attached = false;
                    if let Some(tt) = self.lib.track_mut(id) {
                        if matches!(track.source, TrackSource::Service { .. })
                            && tt.source != track.source
                        {
                            tt.source = track.source;
                            tt.highlight = None;
                            tt.duration = dur;
                            tt.artwork = track.artwork;
                            self.textures.remove(&format!("local-{id}"));
                            if let Some(e) = self
                                .engine
                                .as_mut()
                                .filter(|e| e.current_track() == Some(id))
                            {
                                e.play(id, audio.clone(), (0., dur), 0., e.paused());
                            }
                            attached = true;
                        } else if track.artwork.is_some() {
                            tt.artwork = track.artwork;
                        }
                        tt.title = title;
                        tt.artist = artist;
                        if (tt.duration - dur).abs() > 0.5 || tt.duration <= 0.0 {
                            tt.duration = dur;
                        }
                        if let Some(a) = analysis {
                            tt.analysis = Some(a);
                        }
                    }
                    self.lib.mark_dirty();
                    if attached {
                        self.toast("Аудиофайл привязан", false);
                    }
                    self.cache_put(id, audio);
                    self.loading.remove(&id);
                    if self.play_target == Some(id) {
                        self.start_playback(id);
                    }
                }
                Msg::Progress {
                    track_id,
                    pct,
                    stage,
                } => {
                    if let Some(info) = self.loading.get_mut(&track_id) {
                        info.pct = pct;
                        info.stage = stage;
                    }
                }
                Msg::Failed {
                    track_id,
                    title,
                    error,
                } => {
                    self.loading.remove(&track_id);
                    if self.lib.track(track_id).is_none() {
                        continue;
                    }
                    if self.play_target != Some(track_id) {
                        if self.toasts.len() < 2 {
                            self.toast(format!("{title}: {error}"), true);
                        }
                        continue;
                    }
                    self.fail_streak += 1;
                    // Сбойный трек ПРОПУСКАЕМ: очередь идёт дальше. Чтобы не
                    // прогонять всю библиотеку мёртвых ссылок, после 8 неудач
                    // подряд останавливаемся (успех сбрасывает счётчик).
                    const MAX_CONSECUTIVE_FAILURES: u32 = 8;
                    if self.fail_streak <= 2 {
                        if !title.is_empty() {
                            self.toast(format!("{title}: {error}"), true);
                        } else if !error.is_empty() {
                            self.toast(error, true);
                        }
                    } else if self.fail_streak == MAX_CONSECUTIVE_FAILURES {
                        self.toast(
                            "Остановлено: 8 треков подряд недоступны (нет сети, регион или удалены)"
                                .to_string(),
                            true,
                        );
                    }
                    if self.play_target == Some(track_id) {
                        self.play_target = None;
                        if self.fail_streak >= MAX_CONSECUTIVE_FAILURES {
                            if let Some(e) = &mut self.engine {
                                e.stop();
                            }
                        } else {
                            self.next_track(false);
                        }
                    }
                }
                Msg::ScResolved { token, thing } => {
                    if self.sc_win.token == token {
                        self.sc_win.busy = None;
                        match thing {
                            Ok(crate::scclient::ScThing::Track(t)) => {
                                self.sc_win.results = Some(ScResults::Track(Box::new(t)));
                                self.sc_win.error = None;
                            }
                            Ok(crate::scclient::ScThing::Playlist(p)) => {
                                for t in &p.tracks {
                                    self.repair_metadata(t);
                                }
                                self.sc_win.results = Some(ScResults::Playlist(Box::new(p)));
                                self.sc_win.error = None;
                            }
                            Err(e) => {
                                self.sc_win.results = None;
                                self.sc_win.error = Some(e);
                            }
                        }
                    }
                }
                Msg::ScSearched { token, result } => {
                    if self.sc_win.token == token {
                        self.sc_win.busy = None;
                        match result {
                            Ok(list) => {
                                self.sc_win.results = Some(ScResults::Search(list));
                                self.sc_win.error = None;
                            }
                            Err(e) => {
                                self.sc_win.results = None;
                                self.sc_win.error = Some(e);
                            }
                        }
                    }
                }
                Msg::ImageFailed(key) => {
                    self.art_pending.remove(&key);
                    self.textures.insert(format!("u{key}"), None);
                }
                Msg::ImageReady { key, path } => {
                    self.art_pending.remove(&key);
                    let key2 = key.clone();
                    for t in self.lib.tracks.iter_mut() {
                        if t.artwork_url.as_deref().map(url_key).as_deref() == Some(key2.as_str()) {
                            t.artwork = Some(path.clone());
                        }
                    }
                    self.lib.mark_dirty();
                    let _ = ctx;
                }
                Msg::PickedFiles(files, target) => {
                    self.add_local_files(files, target);
                }
                Msg::ClientId(res) => match res {
                    Ok(id) => {
                        self.lib.settings.sc_client_id = Some(id);
                        self.lib.mark_dirty();
                        self.toast("SoundCloud: client_id получен и сохранён", false);
                    }
                    Err(e) => self.toast(format!("SoundCloud: {e}"), true),
                },
                Msg::ScImported {
                    playlist_id,
                    tracks,
                    skipped,
                    playlist_name,
                } => {
                    self.finish_sc_import(playlist_id, tracks, skipped, playlist_name);
                }
            }
        }
    }

    // ---------- Drag & drop и клавиши ----------

    fn handle_dnd(&mut self, ctx: &egui::Context) {
        let files: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        if !files.is_empty() {
            self.workers.send(Job::Scan(files, self.import_target()));
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input()
            || ((self.sc_win.open || self.import.open) && !self.mini.active)
            || ctx.input(|i| i.modifiers.command || i.modifiers.alt)
        {
            return;
        }
        let key = |k: egui::Key| ctx.input(|i| i.key_pressed(k));
        if key(egui::Key::Space) {
            self.toggle_play();
        }
        if key(egui::Key::ArrowRight) {
            let p = self.position_abs().unwrap_or(0.0);
            self.seek_abs(p + 5.0);
        }
        if key(egui::Key::ArrowLeft) {
            let p = self.position_abs().unwrap_or(0.0);
            self.seek_abs((p - 5.0).max(0.0));
        }
        if key(egui::Key::ArrowUp) {
            let v = (self.lib.settings.volume + 0.05).min(1.0);
            self.set_volume(v);
        }
        if key(egui::Key::ArrowDown) {
            let v = (self.lib.settings.volume - 0.05).max(0.0);
            self.set_volume(v);
        }
    }
}

impl eframe::App for App {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.; 4]
    }
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        #[cfg(windows)]
        self.mini.sync_frame(_frame, ctx.pixels_per_point());
        self.probes.clear();
        // Ограничиваем число декодированных обложек в видеопамяти.
        if self.textures.len() > 160 {
            self.textures.retain(|_, t| t.is_none());
        }

        if ctx.input(|i| i.viewport().close_requested()) {
            self.save_changes();
            if self.tray.is_some() {
                self.hide_to_tray(&ctx);
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
        }

        // --- Трей: действия из меню и кликов по иконке ---
        while let Some(action) = self.tray.as_ref().and_then(|tr| tr.pending.try_recv().ok()) {
            match action {
                crate::tray::TrayAction::Mini => {
                    self.hidden.store(false, Ordering::Relaxed);
                    self.mini.enter(&ctx);
                }
                crate::tray::TrayAction::Quit => {
                    self.save_changes();
                    std::process::exit(0);
                }
            }
        }
        self.drain_msgs(&ctx);
        self.handle_dnd(&ctx);
        self.shortcuts(&ctx);
        // Держим свободные потоки для ручного запуска и поиска.
        while self.loading.is_empty() {
            let Some(id) = self.pending.pop_front() else {
                break;
            };
            if self.lib.track(id).is_some_and(|t| t.analysis.is_none()) {
                self.enqueue_load(id);
            }
        }

        // Конец трека → автопереход.
        if let Some(error) = self.engine.as_ref().and_then(Engine::stream_error) {
            if let Some(id) = self.now_playing {
                self.audio_cache.remove(&id);
            }
            if let Some(e) = &mut self.engine {
                e.stop();
            }
            self.toast(error, true);
        } else if self.engine.as_ref().is_some_and(Engine::finished) {
            self.on_track_end();
        }

        self.toasts.retain(|t| t.until > Instant::now());
        // Обрабатываем очередь и сохранение даже без видимого окна.
        let background = self.hidden.load(Ordering::Relaxed)
            || ctx.input(|i| i.viewport().minimized == Some(true));
        if background {
            self.textures.retain(|_, t| t.is_none());
        } else if self.mini.active {
            crate::mini::show(self, ui);
        } else {
            let hovered_files = ctx.input(|i| !i.raw.hovered_files.is_empty());
            crate::ui::workspace(self, ui, hovered_files);
            crate::ui::import_window(self, &ctx);
            crate::ui::sc_window(self, &ctx);
            crate::ui::toasts(self, &ctx);
        }
        // Планируем сохранение после всех обработчиков, включая окна и меню.
        if self.lib.dirty && !self.demo && self.lib.read_error.is_none() {
            if self.last_save.elapsed() >= Duration::from_millis(800) {
                self.save_changes();
                self.last_save = Instant::now();
            }
            if self.lib.dirty {
                ctx.request_repaint_after(
                    Duration::from_millis(820).saturating_sub(self.last_save.elapsed()),
                );
            }
        }
        if self.engine.as_ref().is_some_and(|e| !e.paused()) {
            ctx.request_repaint_after(Duration::from_millis(if background { 100 } else { 33 }));
        }
        if !self.loading.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
        if let Some(t) = self.toasts.first() {
            ctx.request_repaint_after(t.until.saturating_duration_since(Instant::now()));
        }
        // В UI-тестовом режиме перерисовываемся постоянно:
        // иначе при «пустом» состоянии (нет трека/загрузок) кадры замирают
        // и дампы (probes/state/cursor) остаются от раннего кадра.
        if self.uitest.is_some() {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
        // Режим UI-теста: дампы каждый кадр + скриншоты по запросу.
        if self.uitest.is_some() {
            let mut t = self.uitest.take().unwrap();
            ui_test_tick(self, &ctx, &mut t);
            self.uitest = Some(t);
        }
    }
}

static SHOT_PATH: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Один «тик» UI-теста: пишет probes/state/cursor, обрабатывает запрос скриншота.
fn write_report(path: PathBuf, contents: String) {
    let temp = path.with_extension("tmp");
    if std::fs::write(&temp, contents).is_ok() {
        let _ = std::fs::rename(temp, path);
    }
}

fn ui_test_tick(app: &mut App, ctx: &egui::Context, t: &mut UiTest) {
    let dir = t.dir.clone();
    let _ = std::fs::create_dir_all(&dir);

    // probes.json
    let probes: Vec<serde_json::Value> = app
        .probes
        .iter()
        .map(|(n, r)| {
            serde_json::json!({
                "name": n,
                "x": r.left(), "y": r.top(), "w": r.width(), "h": r.height(),
            })
        })
        .collect();
    write_report(
        dir.join("probes.json"),
        serde_json::to_string(&probes).unwrap_or_default(),
    );

    // метаданные треков текущего вида (для тестов): громкость/повторы
    let mut track_meta = serde_json::Map::new();
    for tid in app.view_track_ids().into_iter().take(12) {
        track_meta.insert(
            format!("{tid}"),
            serde_json::json!({
                "volume": app.lib.track(tid).and_then(|t| t.volume),
                "play_count": app.lib.track(tid).and_then(|t| t.play_count),
            }),
        );
    }

    // state.json — всё, что проверяет внешний скрипт
    let view = match app.view {
        View::Library => "library".to_string(),
        View::Favorites => "favorites".to_string(),
        View::Playlist(id) => format!("playlist:{id}"),
    };
    let state = serde_json::json!({
        "view": view,
        "now_playing": app.now_playing,
        "shuffle": app.lib.settings.shuffle,
        "repeat": format!("{:?}", app.lib.settings.repeat),
        "play_hl_only": app.lib.settings.play_hl_only,
        "engine_volume": app.engine.as_ref().map(|e| e.volume()),
        "engine_speed": app.engine.as_ref().map(|e| e.speed()),
        "engine_alive": app.engine.is_some(),
        "hl": app.now_playing.and_then(|id| app.lib.track(id)).and_then(|t| t.highlight),
        "volume": app.lib.settings.volume,
        "muted": app.lib.settings.muted,
        "mini": app.mini.active,
        "sc_win": app.sc_win.open,
        "sc_input": app.sc_win.input,
        "search": app.search,
        "favorites": app.lib.playlist(FAVORITES_ID).map(|p| p.track_ids.clone()).unwrap_or_default(),
        "view_ids_count": app.view_track_ids().len(),
        "track_count": app.lib.tracks.len(),
        "toasts": app.toasts.iter().map(|t| t.text.clone()).collect::<Vec<_>>(),
        "rename_active": app.rename_pl.is_some(),
        "queue_len": app.queue.len(),
        // для UI-тестов: что именно играет/грузится и порядок текущего вида
        "view_ids": app.view_track_ids().into_iter().take(12).collect::<Vec<_>>(),
        "track_meta": track_meta,
        "loading_ids": app.loading.keys().copied().collect::<Vec<_>>(),
        "engine_track": app.engine.as_ref().and_then(|e| e.current_track()),
        "qpos": app.qpos,
        "position": app.position_abs(),
        "paused": app.engine.as_ref().map(Engine::paused),
    });
    write_report(
        dir.join("state.json"),
        serde_json::to_string(&state).unwrap_or_default(),
    );

    // cursor.txt — решение egui о форме курсора в этом кадре
    let cursor = ctx.output(|o| format!("{:?}", o.cursor_icon));
    let _ = std::fs::write(dir.join("cursor.txt"), cursor);

    // Скриншот: ждём файл shot_request с именем целевого png.
    if t.shot_busy {
        if let Some(dest) = &t.shot_dest {
            if dest.with_extension("done").exists() {
                // маркер удаляет внешний скрипт, когда заберёт png
                t.shot_busy = false;
                t.shot_dest = None;
            }
        } else {
            t.shot_busy = false;
        }
    }
    if !t.shot_busy {
        let req = dir.join("shot_request");
        if let Ok(name) = std::fs::read_to_string(&req) {
            let name = name.trim().to_string();
            if !name.is_empty() {
                let _ = std::fs::remove_file(&req);
                let dest = dir.join(name);
                *SHOT_PATH.lock().unwrap() = Some(dest.clone());
                t.shot_dest = Some(dest);
                t.shot_busy = true;
                let cb = move |img: std::sync::Arc<egui::ColorImage>| {
                    let Some(dest) = SHOT_PATH.lock().unwrap().take() else {
                        return;
                    };
                    let mut buf = Vec::with_capacity(img.pixels().len() * 4);
                    for px in img.pixels() {
                        buf.extend_from_slice(&[px.r(), px.g(), px.b(), px.a()]);
                    }
                    let size = img.resolution();
                    if let Some(im) =
                        image::RgbaImage::from_raw(size[0] as u32, size[1] as u32, buf)
                    {
                        let _ = im.save(&dest);
                        let _ = std::fs::write(dest.with_extension("done"), b"1");
                    }
                };
                ctx.request_screenshot(cb);
                ctx.request_repaint();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wav_decode_and_peaks() {
        let file = std::env::temp_dir().join(format!("purpleplay-wave-{}.wav", std::process::id()));
        write_demo_wav(&file, 220., 1);
        let (audio, peaks) = crate::decoder::decode_file(&file, true).unwrap();
        assert_eq!(audio.channels, 1);
        assert_eq!(audio.duration(), 1.);
        assert_eq!(audio.sample_rate, 22050);
        let peaks = peaks.unwrap();
        assert_eq!(peaks.len(), 1200);
        assert!(peaks.iter().all(|&v| v > 0.0 && v <= 1.0));
        std::fs::remove_file(file).unwrap();
    }
}
