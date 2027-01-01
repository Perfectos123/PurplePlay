//! Декодирование аудиофайлов в f32 через symphonia (mp3, aac/m4a, flac, ogg/vorbis, wav…).

use std::fs::File;
use std::path::Path;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

pub struct DecodedAudio {
    /// Интерливинг-сэмплы (все каналы подряд).
    pub samples: Vec<f32>,
    pub channels: usize,
    pub sample_rate: u32,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub cover: Option<Vec<u8>>,
}

impl DecodedAudio {
    pub fn duration(&self) -> f32 {
        if self.sample_rate == 0 || self.channels == 0 {
            0.0
        } else {
            self.samples.len() as f32 / (self.channels * self.sample_rate.max(1) as usize) as f32
        }
    }
}

pub fn decode_file(path: &Path) -> Result<DecodedAudio, String> {
    let src = File::open(path).map_err(|e| format!("не удалось открыть файл: {e}"))?;
    let mss = MediaSourceStream::new(Box::new(src), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(&ext.to_ascii_lowercase());
    }

    let mut probed = symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|e| format!("формат не распознан: {e}"))?;

    let mut format = probed.format;
    let track = format
        .default_track()
        .or_else(|| format.tracks().first())
        .ok_or("нет аудиодорожки")?
        .clone();
    let track_id = track.id;

    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| format!("кодек недоступен: {e}"))?;

    let mut samples: Vec<f32> = Vec::new();
    let mut channels = 2usize;
    let mut sample_rate = 44100u32;
    let mut got_spec = false;

    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(format!("ошибка чтения: {e}")),
        };
        if packet.track_id() != track_id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(decoded) => {
                if !got_spec {
                    let spec = *decoded.spec();
                    channels = spec.channels.count().max(1);
                    sample_rate = spec.rate.max(1);
                    got_spec = true;
                }
                let mut sb = SampleBuffer::<f32>::new(decoded.capacity() as u64, *decoded.spec());

                if decoded.spec().rate != sample_rate || decoded.spec().channels.count() != channels
                {
                    return Err("внутри файла меняется формат аудио".into());
                }
                sb.copy_interleaved_ref(decoded);
                samples
                    .try_reserve(sb.len())
                    .map_err(|_| "недостаточно памяти для трека")?;
                samples.extend_from_slice(sb.samples());
            }
            Err(SymError::DecodeError(_)) => continue, // битый пакет — пропускаем
            Err(e) => return Err(format!("ошибка декодирования: {e}")),
        }
    }

    if samples.is_empty() {
        return Err("пустой или неподдерживаемый файл".into());
    }

    // Теги (title/artist) — для локальных файлов.
    let mut title = None;
    let mut artist = None;
    let mut cover = None;
    let container = format.metadata();
    let external = probed.metadata.get();
    for rev in [
        container.current(),
        external.as_ref().and_then(|m| m.current()),
    ]
    .into_iter()
    .flatten()
    {
        if cover.is_none() {
            cover = rev
                .visuals()
                .iter()
                .find(|img| img.data.len() <= 12 * 1024 * 1024)
                .map(|img| img.data.to_vec());
        }
        use symphonia::core::meta::StandardTagKey;
        for tag in rev.tags() {
            let v = match &tag.value {
                symphonia::core::meta::Value::String(s) => s.trim().to_string(),
                _ => continue,
            };
            if v.is_empty() {
                continue;
            }
            let key_str = tag.key.to_ascii_lowercase();
            let is_title = tag.std_key == Some(StandardTagKey::TrackTitle) || key_str == "title";
            let is_artist = matches!(
                tag.std_key,
                Some(StandardTagKey::Artist) | Some(StandardTagKey::AlbumArtist)
            ) || key_str == "artist"
                || key_str == "albumartist";
            if is_title {
                title = Some(v);
            } else if is_artist {
                artist = artist.or(Some(v));
            }
        }
    }

    Ok(DecodedAudio {
        samples,
        channels,
        sample_rate,
        title,
        artist,
        cover,
    })
}
