//! Модель данных: треки, плейлисты, настройки, сохранение/загрузка библиотеки.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// Зарезервированный id плейлиста «Избранное».
pub const FAVORITES_ID: u64 = 0;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "type")]
pub enum TrackSource {
    Local {
        path: PathBuf,
    },
    Service {
        link: crate::import::Link,
        file: Option<PathBuf>,
    },
    SoundCloud {
        sc_id: u64,
        permalink: String,
    },
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Analysis {
    /// Пики волны для отрисовки (0..=255), ~1200 значений.
    #[serde(with = "peak_values")]
    pub peaks: Vec<u8>,
}

// На экране достаточно 256 уровней. Сохраняем совместимость с JSON 0..1.
mod peak_values {
    use serde::{Deserialize, Deserializer, Serializer};
    pub fn serialize<S: Serializer>(values: &[u8], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(
            values
                .iter()
                .map(|&v| (v as f32 * 1000. / 255.).round() / 1000.),
        )
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u8>, D::Error> {
        let values = Vec::<f32>::deserialize(d)?;
        Ok(super::Analysis::new(values).peaks)
    }
}

impl Analysis {
    pub fn new(values: Vec<f32>) -> Self {
        Self {
            peaks: values.iter().map(|v| (v * 255.).round() as u8).collect(),
        }
    }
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
    /// Локальная громкость трека (множитель 0.0..=5.0, т.е. 0–500%); None = 100%.
    #[serde(default)]
    pub volume: Option<f32>,
    /// Сколько раз трек играет подряд (1 = как обычно).
    #[serde(default)]
    pub play_count: Option<u32>,
    #[serde(default)]
    pub added_at: u64,
}

impl Track {
    pub fn external_link(&self) -> Option<&crate::import::Link> {
        match &self.source {
            TrackSource::Service { link, file: None } => Some(link),
            _ => None,
        }
    }

    /// Локальный множитель громкости (1.0, если не задан); 0.0–5.0 = 0–500%.
    pub fn volume_mult(&self) -> f32 {
        self.volume.unwrap_or(1.0).clamp(0.0, 5.0)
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
    index: std::collections::HashMap<u64, usize>,
    pub playlists: Vec<Playlist>,
    pub next_id: u64,
    pub settings: Settings,
    pub dirty: bool,
    path: PathBuf,
    pub read_error: Option<String>,
}

impl Library {
    /// Пустая библиотека (для демо-режима и тестов).
    pub fn empty(path: PathBuf) -> Library {
        Library {
            tracks: vec![],
            index: Default::default(),
            playlists: vec![],
            next_id: 1,
            settings: Settings::default(),
            dirty: false,
            read_error: None,
            path,
        }
    }

    pub fn load(path: PathBuf) -> Library {
        let mut lib = Library::empty(path);
        let file = match fs::File::open(&lib.path) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return lib,
            Err(e) => {
                lib.read_error = Some(e.to_string());
                return lib;
            }
        };
        let mut f = match serde_json::from_reader::<_, LibraryFile>(std::io::BufReader::new(file)) {
            Ok(f) if f.version <= 1 => f,
            _ => {
                lib.read_error = Some("Неверный формат или версия library.json".into());
                return lib;
            }
        };
        let mut ids = std::collections::HashSet::new();
        if f.tracks.iter().any(|t| t.id == 0 || !ids.insert(t.id)) {
            lib.read_error = Some("Некорректные номера треков в library.json".into());
            return lib;
        }
        let mut playlists = std::collections::HashSet::new();
        for p in &mut f.playlists {
            if !playlists.insert(p.id) {
                lib.read_error = Some("Повторяющийся номер плейлиста".into());
                return lib;
            }
            let mut seen = std::collections::HashSet::new();
            p.track_ids
                .retain(|id| ids.contains(id) && seen.insert(*id));
        }
        let max_id = ids.iter().chain(&playlists).copied().max().unwrap_or(0);
        lib.next_id = f.next_id.max(max_id.saturating_add(1));
        lib.tracks = f.tracks;
        lib.reindex();
        lib.playlists = f.playlists;
        lib.settings = f.settings;
        lib.settings.volume = lib.settings.volume.clamp(0.0, 1.0);
        lib.settings.speed = lib.settings.speed.clamp(0.5, 2.5);
        lib
    }

    pub fn save(&mut self) -> std::io::Result<()> {
        if let Some(reason) = &self.read_error {
            return Err(std::io::Error::other(reason.clone()));
        }
        #[derive(Serialize)]
        struct Snapshot<'a> {
            version: u32,
            tracks: &'a [Track],
            playlists: &'a [Playlist],
            next_id: u64,
            settings: &'a Settings,
        }
        let data = Snapshot {
            version: 1,
            tracks: &self.tracks,
            playlists: &self.playlists,
            next_id: self.next_id,
            settings: &self.settings,
        };
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = self.path.with_extension("json.tmp");
        {
            use std::io::Write;
            let mut file = std::io::BufWriter::new(fs::File::create(&tmp)?);
            serde_json::to_writer(&mut file, &data)?;
            file.flush()?;
            file.get_ref().sync_all()?;
        }
        fs::rename(tmp, &self.path)?;
        self.dirty = false;
        Ok(())
    }

    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    pub fn next_track_id(&mut self) -> u64 {
        while self.next_id == u64::MAX
            || self.track(self.next_id).is_some()
            || self.playlist(self.next_id).is_some()
        {
            self.next_id = self.next_id.wrapping_add(1).max(1);
        }
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn reindex(&mut self) {
        self.index = self
            .tracks
            .iter()
            .enumerate()
            .map(|(i, t)| (t.id, i))
            .collect();
    }
    pub fn track(&self, id: u64) -> Option<&Track> {
        self.tracks.get(*self.index.get(&id)?)
    }

    pub fn track_mut(&mut self, id: u64) -> Option<&mut Track> {
        self.tracks.get_mut(*self.index.get(&id)?)
    }

    pub fn add_track(&mut self, t: Track) {
        self.index.insert(t.id, self.tracks.len());
        self.tracks.push(t);
        self.dirty = true;
    }

    pub fn remove_track(&mut self, id: u64) {
        self.tracks.retain(|t| t.id != id);
        self.reindex();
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
        let id = self.next_track_id();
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

#[cfg(test)]
mod tests {
    use super::*;
    fn file(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "purpleplay-test-{label}-{}.json",
            std::process::id()
        ))
    }
    #[test]
    fn invalid_input_is_not_overwritten() {
        let path = file("invalid");
        fs::write(&path, "{broken").unwrap();
        let mut lib = Library::load(path.clone());
        assert!(lib.read_error.is_some());
        lib.add_playlist("Новый".into());
        assert!(lib.save().is_err());
        assert!(lib.dirty);
        assert_eq!(fs::read_to_string(&path).unwrap(), "{broken");
        fs::remove_file(path).unwrap();
    }
    #[test]
    fn failed_write_stays_dirty() {
        let path = file("blocked");
        fs::write(&path, "file, not directory").unwrap();
        let mut lib = Library::empty(path.join("library.json"));
        lib.add_playlist("Первая".into());
        assert!(lib.save().is_err());
        assert!(lib.dirty);
        fs::remove_file(path).unwrap();
    }
    #[test]
    fn restore_ids_settings_and_references() {
        let path = file("legacy");
        fs::write(&path,r#"{"version":1,"tracks":[{"id":42,"title":"Title","artist":"","duration":7,"source":{"type":"Local","path":"test.wav"}}],"playlists":[{"id":52,"name":"Mix","track_ids":[42,42,99]}],"settings":{"volume":-1,"speed":7}}"#).unwrap();
        let mut lib = Library::load(path.clone());
        assert_eq!(lib.playlist(52).unwrap().track_ids, vec![42]);
        assert_eq!(lib.settings.volume, 0.);
        assert_eq!(lib.settings.speed, 2.5);
        assert_eq!(lib.next_track_id(), 53);
        lib.toggle_favorite(42);
        lib.save().unwrap();
        assert!(!lib.dirty);
        let mut lib = Library::load(path.clone());
        assert!(lib.is_favorite(42));
        lib.remove_track(42);
        lib.save().unwrap();
        let lib = Library::load(path.clone());
        assert!(lib.playlists.iter().all(|p| p.track_ids.is_empty()));
        assert!(lib.tracks.is_empty());
        fs::remove_file(path).unwrap();
    }
}

#[test]
fn track_gain_round_trip() {
    let mut track:Track=serde_json::from_str(r#"{"id":1,"title":"Test","artist":"","duration":12,"source":{"type":"Local","path":"demo.wav"}}"#).unwrap();
    assert_eq!(track.volume_mult(), 1.);
    for (input, expected) in [(0., 0.), (2.5, 2.5), (5., 5.), (6., 5.)] {
        track.volume = Some(input);
        let saved = serde_json::to_string(&track).unwrap();
        assert_eq!(
            serde_json::from_str::<Track>(&saved).unwrap().volume_mult(),
            expected
        );
    }
}

#[test]
fn compact_peaks_read_legacy_json_and_round_trip() {
    let a: Analysis = serde_json::from_str(r#"{"peaks":[0.0,0.5,1.0]}"#).unwrap();
    assert_eq!(a.peaks, [0, 128, 255]);
    let all = Analysis {
        peaks: (0..=255).collect(),
    };
    let raw = serde_json::to_string(&all).unwrap();
    assert_eq!(
        serde_json::from_str::<Analysis>(&raw).unwrap().peaks,
        all.peaks
    );
    let wave = Analysis::new(vec![0.3; 1200]);
    assert_eq!(wave.peaks.capacity(), 1200);
}
