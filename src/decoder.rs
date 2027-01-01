//! Декодирование аудиофайлов в f32 через symphonia (mp3, aac/m4a, flac, ogg/vorbis, wav…).

use crate::analyze::Waveform;
use std::fs::File;
use std::path::{Path, PathBuf};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{DecoderOptions, CODEC_TYPE_VORBIS};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::{FormatOptions, SeekMode, SeekTo};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::{Hint, ProbeResult};

pub struct DecodedAudio {
    path: PathBuf,
    pub frames: usize,
    pub channels: usize,
    pub sample_rate: u32,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub cover: Option<Vec<u8>>,
}

impl DecodedAudio {
    pub fn duration(&self) -> f32 {
        self.frames as f32 / self.sample_rate as f32
    }

    /// Читаем только нужный диапазон. Отмена проверяется и при промотке.
    pub fn stream(
        &self,
        range: std::ops::Range<usize>,
        cancelled: impl Fn() -> bool,
        mut send: impl FnMut(&[f32]) -> bool,
    ) -> Result<(), String> {
        if range.is_empty() {
            return Ok(());
        }
        let mut input = open(&self.path)?;
        let mut cursor = 0;
        // Оставляем секунду на прогрев декодера (в частности, MP3).
        let target = range.start.saturating_sub(self.sample_rate as usize);
        if target > 0 {
            let track = input.format.default_track().ok_or("нет аудиодорожки")?;
            // Vorbis при старте с произвольного пакета теряет перекрытие
            // с предыдущим окном. Для точных границ читаем от начала.
            if track.codec_params.codec != CODEC_TYPE_VORBIS
                && track.codec_params.start_ts == 0
                && track
                    .codec_params
                    .time_base
                    .is_some_and(|tb| tb.numer == 1 && tb.denom == self.sample_rate)
            {
                let to = SeekTo::TimeStamp {
                    ts: target as u64,
                    track_id: track.id,
                };
                match input.format.seek(SeekMode::Accurate, to) {
                    Ok(pos) if pos.actual_ts <= target as u64 => cursor = pos.actual_ts as usize,
                    // Некоторые контейнеры не поддерживают seek.
                    _ => input = open(&self.path)?,
                }
            }
        }
        packets(&mut input, cancelled, |samples, ch, rate| {
            if (ch, rate) != (self.channels, self.sample_rate) {
                return Err("формат файла изменился".into());
            }
            let begin = range.start.saturating_sub(cursor);
            let end = (range.end - cursor).min(samples.len() / ch);
            cursor += samples.len() / ch;
            let keep = begin >= end || send(&samples[begin * ch..end * ch]);
            Ok(keep && cursor < range.end)
        })
    }
}

fn open(path: &Path) -> Result<ProbeResult, String> {
    let src = File::open(path).map_err(|e| format!("не удалось открыть файл: {e}"))?;
    let mss = MediaSourceStream::new(Box::new(src), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(&ext.to_ascii_lowercase());
    }

    symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|e| format!("формат не распознан: {e}"))
}

fn packets(
    probed: &mut ProbeResult,
    cancelled: impl Fn() -> bool,
    mut consume: impl FnMut(&[f32], usize, u32) -> Result<bool, String>,
) -> Result<(), String> {
    let format = &mut probed.format;
    let track = format
        .default_track()
        .or_else(|| format.tracks().first())
        .ok_or("нет аудиодорожки")?
        .clone();
    let track_id = track.id;

    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| format!("кодек недоступен: {e}"))?;

    let mut buffer: Option<SampleBuffer<f32>> = None;
    let mut spec = None;
    while !cancelled() {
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
                let current = *decoded.spec();
                if *spec.get_or_insert(current) != current
                    || current.rate == 0
                    || current.channels.count() == 0
                {
                    return Err("внутри файла меняется формат аудио".into());
                }
                let ch = current.channels.count();
                if buffer
                    .as_ref()
                    .is_none_or(|b| b.capacity() < decoded.capacity() * ch)
                {
                    buffer = Some(SampleBuffer::new(decoded.capacity() as u64, current));
                }
                let sb = buffer.as_mut().unwrap();
                sb.copy_interleaved_ref(decoded);
                if !sb.is_empty() && !consume(sb.samples(), ch, current.rate)? {
                    break;
                }
            }
            Err(SymError::DecodeError(_)) => continue, // битый пакет — пропускаем
            Err(e) => return Err(format!("ошибка декодирования: {e}")),
        }
    }

    Ok(())
}

pub fn decode_file(path: &Path, analyze: bool) -> Result<(DecodedAudio, Option<Vec<f32>>), String> {
    let mut probed = open(path)?;
    let mut wave = analyze.then(Waveform::default);
    let (mut frames, mut channels, mut sample_rate) = (0usize, 0, 0);
    packets(
        &mut probed,
        || false,
        |samples, ch, rate| {
            channels = ch;
            sample_rate = rate;
            frames = frames
                .checked_add(samples.len() / ch)
                .ok_or("слишком длинный трек")?;
            if let Some(w) = &mut wave {
                w.push(samples, ch);
            }
            Ok(true)
        },
    )?;
    if frames == 0 {
        return Err("пустой или неподдерживаемый файл".into());
    }

    // Теги (title/artist) — для локальных файлов.
    let mut title = None;
    let mut artist = None;
    let mut cover = None;
    let container = probed.format.metadata();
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

    Ok((
        DecodedAudio {
            path: path.to_owned(),
            frames,
            channels,
            sample_rate,
            title,
            artist,
            cover,
        },
        wave.map(|w| w.finish(1200)),
    ))
}
