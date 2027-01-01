//! Аудио-движок на rodio: потоковое воспроизведение,
//! пауза, громкость, скорость, позиция, признак конца.

use crate::decoder::DecodedAudio;
use rodio::Source;
use rodio::{DeviceSinkBuilder, MixerDeviceSink, Player};
use std::num::{NonZeroU16, NonZeroU32};
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    mpsc::{self, Receiver, TryRecvError},
    Arc,
};
use std::time::Instant;

// Декодер блокируется при заполнении очереди, в том числе на паузе.
// Аудиопоток не ждёт диска и при нехватке данных выдаёт кадр тишины.
struct AudioSlice {
    audio: Arc<DecodedAudio>,
    blocks: Receiver<Vec<f32>>,
    block: std::vec::IntoIter<f32>,
    silence: usize,
    samples_read: usize,
    consumed: Arc<AtomicUsize>,
    cancelled: Arc<AtomicBool>,
}

impl AudioSlice {
    fn new(audio: Arc<DecodedAudio>, range: std::ops::Range<usize>) -> (Self, Receiver<String>) {
        // Не более 512 КиБ PCM в очереди для стерео.
        const QUEUE_LEN: usize = 16;
        const BLOCK_FRAMES: usize = 4096;
        let (tx, blocks) = mpsc::sync_channel(QUEUE_LEN);
        let (errors, rx) = mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let stop = cancelled.clone();
        let input = audio.clone();
        std::thread::spawn(move || {
            let chunk = BLOCK_FRAMES * input.channels;
            let result = input.stream(
                range,
                || stop.load(Ordering::Relaxed),
                |samples| samples.chunks(chunk).all(|s| tx.send(s.to_vec()).is_ok()),
            );
            if let Err(e) = result {
                let _ = errors.send(e);
            }
            drop(tx);
        });
        (
            Self {
                audio,
                blocks,
                block: Vec::new().into_iter(),
                silence: 0,
                samples_read: 0,
                consumed: Arc::new(AtomicUsize::new(0)),
                cancelled,
            },
            rx,
        )
    }
}

impl Drop for AudioSlice {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

impl Iterator for AudioSlice {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if self.silence > 0 {
            self.silence -= 1;
            return Some(0.);
        }
        if self.block.len() == 0 {
            match self.blocks.try_recv() {
                Ok(block) => self.block = block.into_iter(),
                Err(TryRecvError::Disconnected) => return None,
                Err(TryRecvError::Empty) => {
                    self.silence = self.audio.channels - 1;
                    return Some(0.);
                }
            }
        }
        let sample = self.block.next()?;
        self.samples_read += 1;
        if self.samples_read % 256 == 0 || self.block.len() == 0 {
            self.consumed.store(self.samples_read, Ordering::Relaxed);
        }
        Some(sample)
    }
}
impl Source for AudioSlice {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> NonZeroU16 {
        nzu16(self.audio.channels as u16)
    }
    fn sample_rate(&self) -> NonZeroU32 {
        nzu32(self.audio.sample_rate)
    }
    fn total_duration(&self) -> Option<std::time::Duration> {
        None
    }
}

struct PlayState {
    track_id: u64,
    audio: Arc<DecodedAudio>,
    /// Диапазон воспроизведения в секундах трека (весь трек или «лучшая часть»).
    range: (f32, f32),
    /// Позиция внутри диапазона на старте текущего Player.
    pos0: f32,
    paused: bool,
    appended_at: Instant,
    consumed: Arc<AtomicUsize>,
    errors: Receiver<String>,
}

pub struct Engine {
    _device: MixerDeviceSink,
    player: Option<Player>,
    st: Option<PlayState>,
    volume: f32,
    speed: f32,
}

fn nzu16(v: u16) -> NonZeroU16 {
    NonZeroU16::new(v.max(1)).unwrap()
}
fn nzu32(v: u32) -> NonZeroU32 {
    NonZeroU32::new(v.max(1)).unwrap()
}

impl Engine {
    pub fn new() -> Result<Engine, String> {
        let device = DeviceSinkBuilder::open_default_sink()
            .map_err(|e| format!("аудиоустройство не найдено: {e}"))?;
        Ok(Engine {
            _device: device,
            player: None,
            st: None,
            volume: 1.0,
            speed: 1.0,
        })
    }

    /// Запускает воспроизведение среза [range.0..range.1] с позиции pos_in_range.
    pub fn play(
        &mut self,
        track_id: u64,
        audio: Arc<DecodedAudio>,
        range: (f32, f32),
        pos_in_range: f32,
        paused: bool,
    ) {
        let dur = audio.duration();
        let mut r = (range.0.max(0.0), range.1.min(dur));
        if r.1 - r.0 < 0.5 || r.1 < 0.0 {
            r = (0.0, dur);
        }
        let pos = pos_in_range.clamp(0.0, (r.1 - r.0).max(0.0));
        let frame = |seconds: f32| {
            ((seconds * audio.sample_rate as f32).round() as usize).min(audio.frames)
        };
        let (source, errors) = AudioSlice::new(audio.clone(), frame(r.0 + pos)..frame(r.1));
        let consumed = source.consumed.clone();
        let player = Player::connect_new(self._device.mixer());
        player.set_volume(self.volume);
        player.set_speed(self.speed);
        if paused {
            player.pause();
        }
        player.append(source);
        // Прежний Player дропнется и остановится.
        self.player = Some(player);
        self.st = Some(PlayState {
            track_id,
            audio,
            range: r,
            pos0: pos,
            paused,
            appended_at: Instant::now(),
            consumed,
            errors,
        });
    }

    pub fn current_track(&self) -> Option<u64> {
        self.st.as_ref().map(|s| s.track_id)
    }

    pub fn range(&self) -> Option<(f32, f32)> {
        self.st.as_ref().map(|s| s.range)
    }

    pub fn audio(&self) -> Option<Arc<DecodedAudio>> {
        self.st.as_ref().map(|s| s.audio.clone())
    }

    /// Позиция внутри текущего диапазона (сек).
    pub fn position(&self) -> Option<f32> {
        let st = self.st.as_ref()?;
        // Считаем кадры исходного трека, исключая тишину при ожидании данных.
        let elapsed = (st.consumed.load(Ordering::Relaxed) / st.audio.channels) as f32
            / st.audio.sample_rate as f32;
        Some((st.pos0 + elapsed).min(st.range.1 - st.range.0))
    }

    /// Абсолютная позиция в треке (сек).
    pub fn abs_position(&self) -> Option<f32> {
        let st = self.st.as_ref()?;
        Some(st.range.0 + self.position().unwrap_or(0.0))
    }

    pub fn paused(&self) -> bool {
        self.st.as_ref().map(|s| s.paused).unwrap_or(true)
    }

    pub fn is_playing_track(&self) -> bool {
        self.st.is_some()
    }

    pub fn stream_error(&self) -> Option<String> {
        self.st.as_ref()?.errors.try_recv().ok()
    }

    pub fn finished(&self) -> bool {
        match (&self.st, &self.player) {
            (Some(st), Some(p)) => {
                !st.paused && p.empty() && st.appended_at.elapsed().as_millis() > 300
            }
            _ => false,
        }
    }

    pub fn pause(&mut self) {
        if let (Some(st), Some(p)) = (&mut self.st, &self.player) {
            st.paused = true;
            p.pause();
        }
    }

    pub fn resume(&mut self) {
        if let (Some(st), Some(p)) = (&mut self.st, &self.player) {
            st.paused = false;
            p.play();
        }
    }

    pub fn set_volume(&mut self, v: f32) {
        self.volume = v;
        if let Some(p) = &self.player {
            p.set_volume(v);
        }
    }

    pub fn volume(&self) -> f32 {
        self.volume
    }

    pub fn speed(&self) -> f32 {
        self.speed
    }

    pub fn set_speed(&mut self, v: f32) {
        self.speed = v;
        if let Some(p) = &self.player {
            p.set_speed(v);
        }
    }

    pub fn stop(&mut self) {
        self.player = None;
        self.st = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn stereo_seek_and_end_of_stream() {
        let path =
            std::env::temp_dir().join(format!("purpleplay-stereo-{}.wav", std::process::id()));
        let mut wav = b"RIFF".to_vec();
        let frames = 96000u32;
        wav.extend((36 + frames * 4).to_le_bytes());
        wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
        wav.extend(8000u32.to_le_bytes());
        wav.extend(32000u32.to_le_bytes());
        wav.extend(b"\x04\0\x10\0data");
        wav.extend((frames * 4).to_le_bytes());
        for frame in 0..frames {
            let i = (frame % 32768) as i16;
            wav.extend(i.to_le_bytes());
            wav.extend((-i).to_le_bytes());
        }
        std::fs::write(&path, wav).unwrap();
        let (audio, peaks) = crate::decoder::decode_file(&path, false).unwrap();
        assert!(peaks.is_none());
        let audio = Arc::new(audio);
        let (mut source, errors) = AudioSlice::new(audio.clone(), 12345..15345);
        assert_eq!(source.channels().get(), 2);
        assert_eq!(source.sample_rate().get(), 8000);
        // Дождаться завершения короткой выборки, не полагаясь на скорость диска.
        assert!(matches!(
            errors.recv_timeout(Duration::from_secs(5)),
            Err(mpsc::RecvTimeoutError::Disconnected)
        ));
        for i in 12345..15345 {
            let value = i as f32 / 32768.;
            assert_eq!(source.next(), Some(value));
            assert_eq!(source.next(), Some(-value));
        }
        assert_eq!(source.next(), None);
        assert_eq!(source.consumed.load(Ordering::Relaxed), 6000);
        // Даже без потребителя (пауза) декодер должен прерваться при смене трека.
        let (paused, done) = AudioSlice::new(audio.clone(), 0..audio.frames);
        let first = paused.blocks.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(first.len() <= 4096 * 2);
        assert!(matches!(done.try_recv(), Err(TryRecvError::Empty)));
        drop(paused);
        assert!(matches!(
            done.recv_timeout(Duration::from_secs(5)),
            Err(mpsc::RecvTimeoutError::Disconnected)
        ));
        std::fs::remove_file(&path).unwrap();
        let (_source, errors) = AudioSlice::new(audio, 0..100);
        assert!(errors.recv_timeout(Duration::from_secs(5)).is_ok());
    }
}
