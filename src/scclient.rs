//! Клиент SoundCloud (неофициальный API v2, как в open-source загрузчиках):
//! авто-обнаружение client_id, resolve-ссылок, поиск, выбор потока и загрузка.

use crate::hls::{self, M3u8};
use serde::Deserialize;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

#[derive(Deserialize, Clone, Debug, Default)]
pub struct ScUser {
    #[serde(default)]
    pub username: Option<String>,
}

#[derive(Deserialize, Clone, Debug, Default)]
pub struct ScFormat {
    #[serde(default)]
    pub protocol: Option<String>,
    #[serde(default)]
    pub mime_type: Option<String>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct ScTranscoding {
    pub url: String,
    #[serde(default)]
    pub format: Option<ScFormat>,
    #[serde(default)]
    pub preset: Option<String>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct ScMedia {
    #[serde(default)]
    pub transcodings: Vec<ScTranscoding>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct ScTrack {
    pub id: u64,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub user: Option<ScUser>,
    #[serde(default)]
    pub duration: Option<f64>, // мс
    #[serde(default)]
    pub permalink_url: Option<String>,
    #[serde(default)]
    pub artwork_url: Option<String>,
    #[serde(default)]
    pub media: Option<ScMedia>,
    #[serde(default)]
    #[allow(dead_code)]
    pub kind: Option<String>,
}

impl ScTrack {
    pub fn named(&self) -> bool {
        self.title.as_deref().is_some_and(|v| !v.trim().is_empty())
    }
    pub fn importable(&self) -> bool {
        self.id != 0
            && self.named()
            && self
                .permalink_url
                .as_deref()
                .is_some_and(|v| !v.trim().is_empty())
    }
    pub fn incomplete(&self) -> bool {
        !self.importable() || self.duration_secs() <= 0.0 || self.artist().trim().is_empty()
    }
    pub fn complete_from(&mut self, other: &Self) {
        if other.id != self.id {
            return;
        }
        if !self.named() {
            self.title = other.title.clone();
        }
        if self.artist().trim().is_empty() {
            self.user = other.user.clone();
        }
        if self.duration_secs() <= 0.0 {
            self.duration = other.duration;
        }
        if self
            .permalink_url
            .as_deref()
            .unwrap_or_default()
            .trim()
            .is_empty()
        {
            self.permalink_url = other.permalink_url.clone();
        }
        if self.artwork_url.is_none() {
            self.artwork_url = other.artwork_url.clone();
        }
    }

    pub fn artist(&self) -> String {
        self.user
            .as_ref()
            .and_then(|u| u.username.clone())
            .unwrap_or_default()
    }
    pub fn title(&self) -> String {
        self.title.clone().unwrap_or_else(|| "Без названия".into())
    }
    pub fn duration_secs(&self) -> f32 {
        self.duration.unwrap_or(0.0) as f32 / 1000.0
    }
}

#[derive(Deserialize, Clone, Debug)]
#[allow(dead_code)]
pub struct ScPlaylist {
    pub id: u64,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub user: Option<ScUser>,
    #[serde(default)]
    pub artwork_url: Option<String>,
    #[serde(default)]
    pub tracks: Vec<ScTrack>,
    #[serde(default)]
    pub duration: Option<f64>,
}

#[derive(Debug)]
pub enum ScThing {
    Track(ScTrack),
    Playlist(ScPlaylist),
}

pub struct ScClient {
    http: reqwest::blocking::Client,
    client_id: Option<String>,
}

/// Ошибка API: `auth = true` — client_id недействителен (можно обновить и повторить).
struct ApiErr {
    auth: bool,
    msg: String,
}

impl ScClient {
    pub fn new() -> ScClient {
        let http = reqwest::blocking::Client::builder()
            .user_agent(UA)
            .connect_timeout(Duration::from_secs(15))
            .build()
            .expect("http client");
        ScClient {
            http,
            client_id: None,
        }
    }

    pub fn set_client_id(&mut self, id: Option<String>) {
        self.client_id = id;
    }

    pub fn client_id(&self) -> Option<&str> {
        self.client_id.as_deref()
    }

    fn api(
        &self,
        path: &str,
        params: &[(&str, String)],
    ) -> Result<reqwest::blocking::Response, ApiErr> {
        let id = self.client_id.as_deref().ok_or_else(|| ApiErr {
            auth: false,
            msg: "SoundCloud client_id не настроен".into(),
        })?;
        let url = format!("https://api-v2.soundcloud.com{path}");
        let mut q: Vec<(&str, String)> = vec![("client_id", id.to_string())];
        for (k, v) in params {
            q.push((k, v.clone()));
        }
        let resp = self
            .http
            .get(&url)
            .query(&q)
            .timeout(Duration::from_secs(30))
            .send()
            .map_err(|e| ApiErr {
                auth: false,
                msg: format!("сеть: {e}"),
            })?;
        let status = resp.status();
        if !status.is_success() {
            // Приложим начало тела ответа — сразу видно, что вернул сервер.
            let body = resp.text().unwrap_or_default();
            let snippet: String = body.chars().take(60).collect();
            let msg = match status.as_u16() {
                401 | 403 => {
                    format!("SoundCloud отклонил запрос (client_id недействителен): {snippet}")
                }
                404 => format!("не найдено: {snippet}"),
                429 => "слишком много запросов к SoundCloud — подождите минуту".into(),
                _ => format!("HTTP {status}: {snippet}"),
            };
            return Err(ApiErr {
                auth: status.as_u16() == 401 || status.as_u16() == 403,
                msg,
            });
        }
        Ok(resp)
    }

    /// Запрос с одним повтором: при 401/403 заново добываем client_id.
    fn api_retry(
        &mut self,
        path: &str,
        params: &[(&str, String)],
    ) -> Result<reqwest::blocking::Response, String> {
        match self.api(path, params) {
            Ok(r) => Ok(r),
            Err(e) if e.auth => {
                // client_id протух — получаем свежий и пробуем ещё раз.
                self.client_id = None;
                let id = self
                    .discover_client_id()
                    .map_err(|d| format!("{}; обновление client_id не удалось: {d}", e.msg))?;
                self.client_id = Some(id);
                self.api(path, params).map_err(|e2| e2.msg)
            }
            Err(e) => Err(e.msg),
        }
    }

    /// GET + разбор JSON с внятной ошибкой (включая фрагмент тела, если
    /// ответ оказался не JSON — например, HTML-страницей прокси).
    fn api_json(
        &mut self,
        path: &str,
        params: &[(&str, String)],
    ) -> Result<serde_json::Value, String> {
        let resp = self.api_retry(path, params)?;
        let text = resp.text().map_err(|e| format!("чтение ответа: {e}"))?;
        serde_json::from_str(&text).map_err(|e| {
            let snippet: String = text.chars().take(80).collect();
            format!("сервер вернул не JSON ({e}; начало ответа: «{snippet}»)")
        })
    }

    fn ensure_client_id(&mut self) -> Result<(), String> {
        if self.client_id.is_none() {
            let id = self.discover_client_id()?;
            self.client_id = Some(id);
        }
        Ok(())
    }

    /// client_id извлекается из JS-бандлов сайта soundcloud.com (публичная
    /// практика всех open-source клиентов, т.к. регистрация приложений закрыта).
    pub fn discover_client_id(&self) -> Result<String, String> {
        let html = self
            .http
            .get("https://soundcloud.com/")
            .timeout(Duration::from_secs(30))
            .send()
            .map_err(|e| format!("не удалось открыть soundcloud.com: {e}"))?
            .text()
            .map_err(|e| e.to_string())?;

        let mut scripts: Vec<String> = Vec::new();
        let mut idx = 0usize;
        while let Some(p) = html[idx..].find("https://a-v2.sndcdn.com/assets/") {
            let start = idx + p;
            let rest = &html[start..];
            let end = rest.find(['"', '\'']).unwrap_or(rest.len());
            scripts.push(rest[..end].to_string());
            idx = start + end.max(1);
        }
        // Часто нужный бандл ближе к концу — идём с конца списка.
        scripts.reverse();
        if scripts.is_empty() {
            return Err("на странице soundcloud.com не найдены JS-бандлы".into());
        }

        let found: std::sync::Arc<std::sync::Mutex<Option<String>>> =
            std::sync::Arc::new(std::sync::Mutex::new(None));
        let http = self.http.clone();
        let scripts = &scripts;

        let next = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|scope| {
            let n = 8.min(scripts.len());
            for _ in 0..n {
                let http = http.clone();
                let found = found.clone();
                let next = &next;
                scope.spawn(move || loop {
                    if found.lock().unwrap().is_some() {
                        return;
                    }
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(url) = scripts.get(i) else {
                        return;
                    };
                    let Ok(js) = http
                        .get(url.clone())
                        .timeout(Duration::from_secs(30))
                        .send()
                        .and_then(|r| r.error_for_status())
                        .and_then(|r| r.text())
                    else {
                        return;
                    };
                    if let Some(id) = find_client_id_in_js(&js) {
                        let mut f = found.lock().unwrap();
                        if f.is_none() {
                            *f = Some(id);
                        }
                    }
                });
            }
        });

        let id = found
            .lock()
            .unwrap()
            .clone()
            .ok_or("client_id не найден в бандлах soundcloud.com")?;

        // Проверка на живом запросе.
        let ok = self
            .http
            .get("https://api-v2.soundcloud.com/search/tracks")
            .query(&[
                ("client_id", id.clone()),
                ("q", "test".to_string()),
                ("limit", "1".to_string()),
            ])
            .timeout(Duration::from_secs(20))
            .send()
            .map(|r| r.status().is_success())
            .unwrap_or(false);
        if !ok {
            return Err("полученный client_id не прошёл проверку".into());
        }
        Ok(id)
    }

    pub fn resolve(&mut self, url: &str) -> Result<ScThing, String> {
        self.ensure_client_id()?;
        let v = self.api_json("/resolve", &[("url", url.to_string())])?;
        match v.get("kind").and_then(|k| k.as_str()).unwrap_or("") {
            "playlist" | "system-playlist" | "album" => {
                let pl: ScPlaylist =
                    serde_json::from_value(v).map_err(|e| format!("битый плейлист: {e}"))?;
                Ok(ScThing::Playlist(pl))
            }
            _ => {
                let t: ScTrack =
                    serde_json::from_value(v).map_err(|e| format!("битый трек: {e}"))?;
                Ok(ScThing::Track(t))
            }
        }
    }

    pub fn metadata_batch(&mut self, ids: &[u64]) -> Result<Vec<ScTrack>, String> {
        let query = ids.iter().map(u64::to_string).collect::<Vec<_>>().join(",");
        let data = self.api_json("/tracks", &[("ids", query)])?;
        let rows = data
            .as_array()
            .or_else(|| data.get("collection")?.as_array())
            .ok_or("Нет списка треков")?;
        Ok(rows
            .iter()
            .filter_map(|v| serde_json::from_value(v.clone()).ok())
            .collect())
    }

    pub fn search_tracks(&mut self, q: &str, limit: u32) -> Result<Vec<ScTrack>, String> {
        self.ensure_client_id()?;
        let v = self.api_json(
            "/search/tracks",
            &[("q", q.to_string()), ("limit", limit.to_string())],
        )?;
        #[derive(Deserialize)]
        struct R {
            #[serde(default)]
            collection: Vec<ScTrack>,
        }
        let r: R = serde_json::from_value(v).map_err(|e| format!("битый ответ поиска: {e}"))?;
        Ok(r.collection)
    }

    /// Трек по id — основной запрос для воспроизведения (без /resolve).
    pub fn get_track(&mut self, sc_id: u64) -> Result<ScTrack, String> {
        self.ensure_client_id()?;
        let v = self.api_json(&format!("/tracks/{sc_id}"), &[])?;
        let t: ScTrack =
            serde_json::from_value(v).map_err(|e| format!("битый ответ трека: {e}"))?;
        if t.id == 0 {
            return Err("трек недоступен".into());
        }
        Ok(t)
    }

    /// Выбор потока: progressive (mp3) → hls/mp3 → hls/mp4(aac) → остальное.
    /// Все доступные потоки трека, отсортированные по предпочтительности
    /// (progressive mp3 → hls mp3 → hls aac → прочие hls).
    fn sorted_transcodings(track: &ScTrack) -> Vec<&ScTranscoding> {
        let media = match track.media.as_ref() {
            Some(m) => m,
            None => return vec![],
        };
        fn score(tr: &ScTranscoding) -> Option<i32> {
            let f = tr.format.as_ref()?;
            let proto = f.protocol.as_deref().unwrap_or("");
            let mime = f.mime_type.as_deref().unwrap_or("");
            let preset = tr.preset.as_deref().unwrap_or("");
            if proto == "progressive" {
                Some(0)
            } else if proto == "hls" {
                if mime.contains("mpeg") {
                    Some(1)
                } else if preset.contains("opus") {
                    // opus не поддерживается декодером — пробуем в последнюю очередь
                    Some(9)
                } else if mime.contains("mp4") {
                    Some(2)
                } else if preset.contains("aac") {
                    Some(3)
                } else {
                    Some(4)
                }
            } else {
                None
            }
        }
        let mut v: Vec<(i32, &ScTranscoding)> = media
            .transcodings
            .iter()
            .filter_map(|t| score(t).map(|s| (s, t)))
            .collect();
        v.sort_by_key(|(s, _)| *s);
        v.into_iter().map(|(_, t)| t).collect()
    }

    fn media_url(&self, tr: &ScTranscoding) -> Result<String, String> {
        #[derive(Deserialize)]
        struct U {
            url: String,
        }
        let id = self.client_id.clone().ok_or("нет client_id")?;
        let text = self
            .http
            .get(&tr.url)
            .query(&[("client_id", id)])
            .timeout(Duration::from_secs(30))
            .send()
            .and_then(|r| r.error_for_status())
            .map_err(|e| format!("запрос потока: {e}"))?
            .text()
            .map_err(|e| format!("чтение ответа: {e}"))?;
        let u: U = serde_json::from_str(&text).map_err(|e| {
            let snippet: String = text.chars().take(60).collect();
            format!("ответ потока не разобран ({e}; «{snippet}»)")
        })?;
        Ok(u.url)
    }

    fn get_text(&self, url: &str) -> Result<String, String> {
        self.http
            .get(url)
            .timeout(Duration::from_secs(60))
            .send()
            .and_then(|r| r.error_for_status())
            .map_err(|e| format!("сеть: {e}"))?
            .text()
            .map_err(|e| e.to_string())
    }

    fn get_bytes(&self, url: &str) -> Result<Vec<u8>, String> {
        let mut resp = self
            .http
            .get(url)
            .timeout(Duration::from_secs(120))
            .send()
            .and_then(|r| r.error_for_status())
            .map_err(|e| format!("сеть: {e}"))?;
        let mut buf = Vec::new();
        resp.read_to_end(&mut buf)
            .map_err(|e| format!("загрузка: {e}"))?;
        Ok(buf)
    }

    fn download_to(
        &self,
        url: &str,
        dest: &Path,
        progress: &mut dyn FnMut(f32),
    ) -> Result<(), String> {
        // Пишем во временный файл: при обрыве сети в кэше не останется
        // битой половины, которая навсегда «закэшируется» как трек.
        let tmp = dest.with_extension("part");
        let mut resp = self
            .http
            .get(url)
            .timeout(Duration::from_secs(600))
            .send()
            .and_then(|r| r.error_for_status())
            .map_err(|e| format!("сеть: {e}"))?;
        let total = resp.content_length().unwrap_or(0) as f64;
        let mut f = std::fs::File::create(&tmp).map_err(|e| format!("файл: {e}"))?;
        let mut buf = vec![0u8; 64 * 1024];
        let mut done = 0u64;
        loop {
            let n = resp.read(&mut buf).map_err(|e| format!("загрузка: {e}"))?;
            if n == 0 {
                break;
            }
            std::io::Write::write_all(&mut f, &buf[..n]).map_err(|e| format!("файл: {e}"))?;
            done += n as u64;
            if total > 0.0 {
                progress((done as f64 / total).clamp(0.0, 1.0) as f32);
            }
        }
        drop(f);
        std::fs::rename(&tmp, dest).map_err(|e| format!("файл: {e}"))?;
        Ok(())
    }

    /// Загрузка через конкретный transcoding (progressive или HLS).
    fn fetch_via(
        &self,
        tr: &ScTranscoding,
        base_no_ext: &Path,
        progress: &mut dyn FnMut(f32, &str),
    ) -> Result<PathBuf, String> {
        let proto = tr
            .format
            .as_ref()
            .and_then(|f| f.protocol.as_deref())
            .unwrap_or("");
        let mime = tr
            .format
            .as_ref()
            .and_then(|f| f.mime_type.as_deref())
            .unwrap_or("");

        if proto != "hls" {
            // progressive — готовый файл (обычно mp3).
            let ext = if mime.contains("mpeg") {
                "mp3"
            } else if mime.contains("aac") {
                "aac"
            } else if mime.contains("mp4") {
                "m4a"
            } else {
                "mp3"
            };
            let dest = base_no_ext.with_extension(ext);
            self.download_to(&self.media_url(tr)?, &dest, &mut |p| {
                progress(p, "загрузка")
            })?;
            return Ok(dest);
        }

        // HLS: master → media плейлист → сегменты.
        let mut base = self.media_url(tr)?;
        let mut text = self.get_text(&base)?;
        let (init, segments) = loop {
            match hls::parse_m3u8(&text)? {
                M3u8::Master { variants } => {
                    let (_, u) = variants
                        .into_iter()
                        .max_by_key(|(bw, _)| *bw)
                        .ok_or("пустой master-плейлист")?;
                    base = hls::join_url(&base, &u);
                    text = self.get_text(&base)?;
                }
                M3u8::Media { init, segments } => break (init, segments),
            }
        };

        let total = segments.len().max(1) as f32;
        let mut data: Vec<u8> = Vec::new();
        if let Some(iu) = init {
            let url = hls::join_url(&base, &iu);
            data.extend_from_slice(&self.get_bytes(&url)?);
        }
        for (n, seg) in segments.iter().enumerate() {
            let url = hls::join_url(&base, seg);
            data.extend_from_slice(&self.get_bytes(&url)?);
            progress((n + 1) as f32 / total, "сегменты");
        }

        // TS-контейнер → извлечь аудио; иначе это fMP4 (init + сегменты).
        if data.len() > 188 && data[0] == 0x47 {
            let (kind, audio) = hls::extract_audio(&data)?;
            let ext = match kind {
                hls::TsAudioKind::AdtsAac => "aac",
                hls::TsAudioKind::MpegAudio => "mp3",
            };
            let dest = base_no_ext.with_extension(ext);
            std::fs::write(&dest, &audio).map_err(|e| format!("файл: {e}"))?;
            Ok(dest)
        } else {
            let dest = base_no_ext.with_extension("m4a");
            std::fs::write(&dest, &data).map_err(|e| format!("файл: {e}"))?;
            Ok(dest)
        }
    }

    /// Полная загрузка аудио трека. Пробует ВСЕ доступные форматы потока по
    /// очереди (например, hls/mp3 мог отдать 404, а progressive — работает);
    /// если не помогло — получает свежий client_id и пробует ещё раз.
    pub fn fetch_track_audio(
        &mut self,
        track: &ScTrack,
        base_no_ext: &Path,
        progress: &mut dyn FnMut(f32, &str),
    ) -> Result<PathBuf, String> {
        let cands = Self::sorted_transcodings(track);
        if cands.is_empty() {
            return Err("у трека нет доступных аудиопотоков".into());
        }

        // попытка 1: текущий client_id, все форматы
        let mut last_err = String::new();
        for tr in &cands {
            match self.fetch_via(tr, base_no_ext, progress) {
                Ok(p) => return Ok(p),
                Err(e) => last_err = e,
            }
            progress(0.0, "следующий формат");
        }

        // попытка 2: свежий client_id (текущий мог потерять права на медиа)
        let old_id = self.client_id.take();
        if let Ok(new_id) = self.discover_client_id() {
            self.client_id = Some(new_id);
            for tr in &cands {
                if let Ok(p) = self.fetch_via(tr, base_no_ext, progress) {
                    return Ok(p);
                }
            }
        } else {
            self.client_id = old_id;
        }

        let hint = if last_err.contains("404") {
            " — поток не отдаётся: трек может быть недоступен в вашем регионе или удалён"
        } else {
            ""
        };
        Err(format!(
            "аудио недоступно, попробованы {} формат(ов){hint}: {last_err}",
            cands.len()
        ))
    }

    /// Загрузка картинки (обложки) в файл.
    pub fn download_image(&self, url: &str, dest: &Path) -> Result<(), String> {
        if dest.exists() {
            return Ok(());
        }
        let bytes = self.get_bytes(url)?;
        let tmp = dest.with_extension("jpg.tmp");
        std::fs::write(&tmp, &bytes).map_err(|e| format!("файл: {e}"))?;
        std::fs::rename(&tmp, dest).map_err(|e| format!("файл: {e}"))?;
        Ok(())
    }
}

/// Поиск `client_id:"..."` в JS без regex.
fn find_client_id_in_js(js: &str) -> Option<String> {
    let mut idx = 0usize;
    while let Some(p) = js[idx..].find("client_id") {
        let rest = &js[idx + p + "client_id".len()..];
        let mut it = rest.char_indices();
        let mut sep = None;
        for (i, c) in it.by_ref() {
            if c == ' ' || c == '\n' || c == '\t' {
                continue;
            }
            if c == ':' || c == '=' {
                sep = Some(i);
            }
            break;
        }
        if let Some(sep) = sep {
            let after = &rest[sep + 1..];
            let mut chars = after.char_indices();
            while let Some((i, c)) = chars.next() {
                if c.is_whitespace() {
                    continue;
                }
                if c == '"' || c == '\'' {
                    let start = i + c.len_utf8();
                    let end = after[start..].find(['"', '\'']).map(|e| start + e)?;
                    let id = &after[start..end];
                    if id.len() >= 20
                        && id.len() <= 64
                        && id.chars().all(|c| c.is_ascii_alphanumeric())
                    {
                        return Some(id.to_string());
                    }
                }
                break;
            }
        }
        idx += p + "client_id".len();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_id_in_js() {
        let js = r#"var x={client_id:"a1B2c3D4e5F6g7H8i9J0k1L2",other:1};"#;
        assert_eq!(
            find_client_id_in_js(js).as_deref(),
            Some("a1B2c3D4e5F6g7H8i9J0k1L2")
        );
        assert_eq!(
            find_client_id_in_js("client_id = 'zZ0yY9xX8wW7vV6uU5tT4'").as_deref(),
            Some("zZ0yY9xX8wW7vV6uU5tT4")
        );
        assert_eq!(find_client_id_in_js("nope"), None);
    }
}
