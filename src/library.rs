//! Модель данных: треки, плейлисты, настройки, сохранение/загрузка библиотеки.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Зарезервированный id плейлиста «Избранное».
pub const FAVORITES_ID: u64 = 0;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "type")]
pub enum TrackSource {
    Local {
        path: PathBuf,
    },
    SoundCloud {
        sc_id: u64,
        permalink: String,
    },
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Analysis {
    /// Пики волны для отрисовки (0..=1), ~1200 значений.
    pub peaks: Vec<f32>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Track {
    pub id: u64,
    pub title: String,
    pub artist: String,
    pub duration: f32,
    pub source: TrackSource,
    #[serde(default)]
    pub artwork_url: Option<String>,
    #[serde(default)]
    pub artwork: Option<PathBuf>,
    #[serde(default)]
    pub analysis: Option<Analysis>,
    /// Пользовательская «лучшая часть» (сек от начала) — только ручное задание.
    #[serde(default)]
    pub highlight: Option<(f32, f32)>,
    /// Локальная громкость трека (множитель 0.0..=2.0, т.е. 0–200%); None = 100%.
    #[serde(default)]
    pub volume: Option<f32>,
    /// Сколько раз трек играет подряд (1 = как обычно).
    #[serde(default)]
    pub play_count: Option<u32>,
    #[serde(default)]
    pub added_at: u64,
}

impl Track {
    /// Локальный множитель громкости (1.0, если не задан); 0.0–2.0 = 0–200%.
    pub fn volume_mult(&self) -> f32 {
        self.volume.unwrap_or(1.0).clamp(0.0, 2.0)
    }

    /// Число проигрываний подряд (по умолчанию 1).
    pub fn repeat_count(&self) -> u32 {
        self.play_count.unwrap_or(1).clamp(1, 10)
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Playlist {
    pub id: u64,
    pub name: String,
    pub track_ids: Vec<u64>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum RepeatMode {
    #[serde(rename = "off")]
    Off,
    #[serde(rename = "all")]
    All,
    #[serde(rename = "one")]
    One,
}

impl RepeatMode {
    pub fn next(self) -> Self {
        match self {
            RepeatMode::Off => RepeatMode::All,
            RepeatMode::All => RepeatMode::One,
            RepeatMode::One => RepeatMode::Off,
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            RepeatMode::Off => "Повтор выключен",
            RepeatMode::All => "Повтор плейлиста",
            RepeatMode::One => "Повтор трека",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Settings {
    pub volume: f32,
    pub muted: bool,
    pub speed: f32,
    pub repeat: RepeatMode,
    pub shuffle: bool,
    /// Играть только пользовательскую «лучшую часть» (по умолчанию вкл).
    #[serde(default = "default_true")]
    pub play_hl_only: bool,
    pub sc_client_id: Option<String>,
}

fn default_true() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            volume: 0.85,
            muted: false,
            speed: 1.0,
            repeat: RepeatMode::Off,
            shuffle: false,
            play_hl_only: true,
            sc_client_id: None,
        }
    }
}

#[derive(Serialize, Deserialize, Default)]
struct LibraryFile {
    version: u32,
    #[serde(default)]
    tracks: Vec<Track>,
    #[serde(default)]
    playlists: Vec<Playlist>,
    #[serde(default = "one")]
    next_id: u64,
    #[serde(default)]
    settings: Settings,
}

fn one() -> u64 {
    1
}

pub struct Library {
    pub tracks: Vec<Track>,
    pub playlists: Vec<Playlist>,
    pub next_id: u64,
    pub settings: Settings,
    pub dirty: bool,
    path: PathBuf,
}

impl Library {
    /// Пустая библиотека (для демо-режима и тестов).
    pub fn empty(path: PathBuf) -> Library {
        Library {
            tracks: vec![],
            playlists: vec![],
            next_id: 1,
            settings: Settings::default(),
            dirty: false,
            path,
        }
    }

    pub fn load(path: PathBuf) -> Library {
        let mut lib = Library {
            tracks: vec![],
            playlists: vec![],
            next_id: 1,
            settings: Settings::default(),
            dirty: false,
            path,
        };
        if let Ok(text) = fs::read_to_string(&lib.path) {
            if let Ok(f) = serde_json::from_str::<LibraryFile>(&text) {
                lib.tracks = f.tracks;
                lib.playlists = f.playlists;
                lib.next_id = f.next_id.max(1);
                lib.settings = f.settings;
            }
        }
        lib
    }

    pub fn save(&mut self) {
        let f = LibraryFile {
            version: 1,
            tracks: self.tracks.clone(),
            playlists: self.playlists.clone(),
            next_id: self.next_id,
            settings: self.settings.clone(),
        };
        if let Some(dir) = self.path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        if let Ok(json) = serde_json::to_string_pretty(&f) {
            let tmp = self.path.with_extension("json.tmp");
            if fs::write(&tmp, json).is_ok() {
                let _ = fs::rename(&tmp, &self.path);
            }
        }
        self.dirty = false;
    }

    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    pub fn next_track_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn track(&self, id: u64) -> Option<&Track> {
        self.tracks.iter().find(|t| t.id == id)
    }

    pub fn track_mut(&mut self, id: u64) -> Option<&mut Track> {
        self.tracks.iter_mut().find(|t| t.id == id)
    }

    pub fn add_track(&mut self, t: Track) {
        self.tracks.push(t);
        self.dirty = true;
    }

    pub fn remove_track(&mut self, id: u64) {
        self.tracks.retain(|t| t.id != id);
        for pl in &mut self.playlists {
            pl.track_ids.retain(|&i| i != id);
        }
        self.dirty = true;
    }

    pub fn playlist(&self, id: u64) -> Option<&Playlist> {
        self.playlists.iter().find(|p| p.id == id)
    }

    pub fn playlist_mut(&mut self, id: u64) -> Option<&mut Playlist> {
        self.playlists.iter_mut().find(|p| p.id == id)
    }

    pub fn add_playlist(&mut self, name: String) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.playlists.push(Playlist {
            id,
            name,
            track_ids: vec![],
        });
        self.dirty = true;
        id
    }

    pub fn remove_playlist(&mut self, id: u64) {
        if id == FAVORITES_ID {
            return;
        }
        self.playlists.retain(|p| p.id != id);
        self.dirty = true;
    }

    pub fn favorites_mut(&mut self) -> &mut Playlist {
        if !self.playlists.iter().any(|p| p.id == FAVORITES_ID) {
            self.playlists.push(Playlist {
                id: FAVORITES_ID,
                name: "Избранное".into(),
                track_ids: vec![],
            });
        }
        self.playlists
            .iter_mut()
            .find(|p| p.id == FAVORITES_ID)
            .unwrap()
    }

    pub fn is_favorite(&self, track_id: u64) -> bool {
        self.playlist(FAVORITES_ID)
            .map(|p| p.track_ids.contains(&track_id))
            .unwrap_or(false)
    }

    pub fn toggle_favorite(&mut self, track_id: u64) {
        let f = self.favorites_mut();
        if let Some(pos) = f.track_ids.iter().position(|&i| i == track_id) {
            f.track_ids.remove(pos);
        } else {
            f.track_ids.push(track_id);
        }
        self.dirty = true;
    }

    pub fn sc_track(&self, sc_id: u64) -> Option<&Track> {
        self.tracks
            .iter()
            .find(|t| matches!(&t.source, TrackSource::SoundCloud { sc_id: s, .. } if *s == sc_id))
    }

    pub fn local_track(&self, path: &Path) -> Option<&Track> {
        self.tracks
            .iter()
            .find(|t| matches!(&t.source, TrackSource::Local { path: p } if p == path))
    }
}

pub struct Paths {
    pub data: PathBuf,
}

impl Paths {
    pub fn new() -> Paths {
        let base = directories::ProjectDirs::from("", "", "PurplePlay")
            .map(|d| d.data_dir().to_path_buf())
            .unwrap_or_else(|| PathBuf::from(".purpleplay"));
        let p = Paths { data: base };
        let _ = fs::create_dir_all(p.sc_cache());
        let _ = fs::create_dir_all(p.artwork());
        p
    }

    pub fn library_file(&self) -> PathBuf {
        self.data.join("library.json")
    }

    pub fn sc_cache(&self) -> PathBuf {
        self.data.join("cache").join("sc")
    }

    /// Базовое имя (без расширения) для кэшированного аудио SC-трека.
    pub fn sc_audio_base(&self, sc_id: u64) -> PathBuf {
        self.sc_cache().join(format!("{sc_id}"))
    }

    pub fn find_sc_audio(&self, sc_id: u64) -> Option<PathBuf> {
        for ext in ["mp3", "m4a", "aac", "ogg", "flac", "wav"] {
            let p = self.sc_cache().join(format!("{sc_id}.{ext}"));
            if p.exists() {
                return Some(p);
            }
        }
        None
    }

    pub fn artwork(&self) -> PathBuf {
        self.data.join("artwork")
    }

    pub fn artwork_file(&self, key: &str) -> PathBuf {
        self.artwork().join(format!("{key}.jpg"))
    }

    pub fn now_unix() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }
}

/// Короткий ключ-хэш URL (FNV-1a) — для имён файлов обложек.
pub fn url_key(url: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in url.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}
