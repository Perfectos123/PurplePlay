//! Импорт карточек треков. Аудио воспроизводится только из выбранного файла.
use crate::library::{Library, Paths, Track, TrackSource, FAVORITES_ID};
use reqwest::Url;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Service {
    Spotify,
    Yandex,
}

impl Service {
    pub fn name(self) -> &'static str {
        match self {
            Self::Spotify => "Spotify",
            Self::Yandex => "Яндекс Музыка",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Link {
    Spotify(String),
    Yandex { id: u64, album: Option<u64> },
}

fn positive(s: &str) -> Option<u64> {
    s.parse().ok().filter(|v| *v > 0)
}

impl Link {
    pub fn parse(service: Service, input: &str) -> Option<Self> {
        let input = input.trim();
        if service == Service::Spotify {
            if let Some(id) = input.strip_prefix("spotify:track:") {
                return Self::spotify(id);
            }
        }
        let url = Url::parse(input).ok()?;
        if url.scheme() != "https"
            || url.port().is_some()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return None;
        }
        let path: Vec<_> = url.path().trim_matches('/').split('/').collect();
        match (service, url.host_str()?, path.as_slice()) {
            (Service::Spotify, "open.spotify.com", ["track", id]) => Self::spotify(id),
            (Service::Spotify, "open.spotify.com", [lang, "track", id])
                if lang.starts_with("intl-") =>
            {
                Self::spotify(id)
            }
            (
                Service::Yandex,
                "music.yandex.ru" | "music.yandex.com" | "music.yandex.kz" | "music.yandex.by"
                | "music.yandex.uz",
                path,
            ) => {
                let (id, album) = match path {
                    ["album", a, "track", id] => (positive(id)?, Some(positive(a)?)),
                    ["track", id] => (positive(id)?, None),
                    _ => return None,
                };
                Some(Self::Yandex { id, album })
            }
            _ => None,
        }
    }

    fn spotify(id: &str) -> Option<Self> {
        (id.len() == 22 && id.bytes().all(|c| c.is_ascii_alphanumeric()))
            .then(|| Self::Spotify(id.into()))
    }

    pub fn service(&self) -> Service {
        match self {
            Self::Spotify(_) => Service::Spotify,
            Self::Yandex { .. } => Service::Yandex,
        }
    }

    pub fn url(&self) -> String {
        match self {
            Self::Spotify(id) => format!("https://open.spotify.com/track/{id}"),
            Self::Yandex { id, album: Some(a) } => {
                format!("https://music.yandex.ru/album/{a}/track/{id}")
            }
            Self::Yandex { id, .. } => format!("https://music.yandex.ru/track/{id}"),
        }
    }

    fn same_track(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Spotify(a), Self::Spotify(b)) => a == b,
            (Self::Yandex { id: a, .. }, Self::Yandex { id: b, .. }) => a == b,
            _ => false,
        }
    }

    pub fn lookup(&self) -> Option<Metadata> {
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .ok()?;
        let req = match self {
            Self::Spotify(_) => client
                .get("https://open.spotify.com/oembed")
                .query(&[("url", self.url())]),
            Self::Yandex { id, .. } => {
                client.get(format!("https://api.music.yandex.net/tracks/{id}"))
            }
        };
        let response = req.send().ok()?.error_for_status().ok()?;
        let data = serde_json::from_reader(response.take(512 * 1024)).ok()?;
        self.metadata(&data)
    }

    fn metadata(&self, data: &serde_json::Value) -> Option<Metadata> {
        let track = match self {
            Self::Spotify(_) => data,
            Self::Yandex { .. } => data.get("result")?.get(0)?,
        };
        let title = track.get("title")?.as_str()?.trim();
        if title.is_empty() {
            return None;
        }
        let artist = track["artists"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|a| a["name"].as_str())
            .collect::<Vec<_>>()
            .join(", ");
        Some(Metadata {
            title: title.into(),
            artist,
            duration: track["durationMs"].as_u64().unwrap_or_default() as f32 / 1000.,
        })
    }

    pub fn save(self, lib: &mut Library, meta: Metadata, target: Option<u64>) -> u64 {
        let existing = lib
            .tracks
            .iter()
            .find(|t| matches!(&t.source,TrackSource::Service{link,..} if self.same_track(link)))
            .map(|t| t.id);
        let id = existing.unwrap_or_else(|| {
            let id = lib.next_track_id();
            lib.add_track(Track {
                id,
                title: meta.title.trim().into(),
                artist: meta.artist.trim().into(),
                duration: meta.duration,
                source: TrackSource::Service {
                    link: self,
                    file: None,
                },
                artwork_url: None,
                artwork: None,
                analysis: None,
                highlight: None,
                volume: None,
                play_count: None,
                added_at: Paths::now_unix(),
            });
            id
        });
        if let Some(pid) = target {
            if pid == FAVORITES_ID {
                lib.favorites_mut();
            }
            if let Some(p) = lib.playlist_mut(pid) {
                if !p.track_ids.contains(&id) {
                    p.track_ids.push(id);
                    lib.mark_dirty();
                }
            }
        }
        id
    }
}

#[derive(Default)]
pub struct Metadata {
    pub title: String,
    pub artist: String,
    pub duration: f32,
}

#[derive(Default)]
pub struct Dialog {
    pub open: bool,
    pub service: Option<Service>,
    pub input: String,
    pub meta: Metadata,
    pub pending: Option<u64>,
    pub message: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parse_and_normalize_track_links() {
        let spotify = Link::parse(
            Service::Spotify,
            "https://open.spotify.com/intl-de/track/0123456789ABCDEFGHIJKL?si=example",
        )
        .unwrap();
        assert_eq!(
            spotify.url(),
            "https://open.spotify.com/track/0123456789ABCDEFGHIJKL"
        );
        assert_eq!(
            Some(spotify.clone()),
            Link::parse(Service::Spotify, "spotify:track:0123456789ABCDEFGHIJKL")
        );
        assert_eq!(
            spotify.metadata(&json!({"title":"Test"})).unwrap().title,
            "Test"
        );
        for bad in [
            "https://open.spotify.com/playlist/0123456789ABCDEFGHIJKL",
            "https://open.spotify.com/track/123",
            "https://other.example/track/0123456789ABCDEFGHIJKL",
            "https://music.yandex.ru/track/123",
        ] {
            assert!(Link::parse(Service::Spotify, bad).is_none());
        }
        assert!(Link::parse(Service::Yandex, "https://music.yandex.ru/album/1").is_none());
        assert!(Link::parse(Service::Yandex, "https://music.yandex.ru/track/0").is_none());
    }

    #[test]
    fn yandex_metadata_and_duplicate_in_playlist() {
        let link = Link::parse(
            Service::Yandex,
            "https://music.yandex.ru/album/42/track/17?utm_source=abc",
        )
        .unwrap();
        let data = json!({"result":[{"title":"Test","artists":[{"name":"A"},{"name":"B"}],"durationMs":5678}]});
        let meta = link.metadata(&data).unwrap();
        assert_eq!(meta.artist, "A, B");
        assert_eq!(meta.duration, 5.678);
        let path =
            std::env::temp_dir().join(format!("purpleplay-import-{}.json", std::process::id()));
        let mut lib = Library::empty(path.clone());
        let pid = lib.add_playlist("Test".into());
        let id = link.save(&mut lib, meta, Some(pid));
        let other = Link::parse(Service::Yandex, "https://music.yandex.kz/track/17").unwrap();
        assert_eq!(other.save(&mut lib, Metadata::default(), Some(pid)), id);
        lib.save().unwrap();
        let mut loaded = Library::load(path.clone());
        assert_eq!(loaded.tracks.len(), 1);
        assert_eq!(loaded.playlist(pid).unwrap().track_ids, vec![id]);
        assert_eq!(
            loaded.track(id).unwrap().external_link().unwrap().url(),
            "https://music.yandex.ru/album/42/track/17"
        );
        if let TrackSource::Service { file, .. } = &mut loaded.track_mut(id).unwrap().source {
            *file = Some("test.wav".into());
        }
        assert!(loaded.track(id).unwrap().external_link().is_none());
        std::fs::remove_file(path).unwrap();
    }
}
