//! Аудио-движок на rodio: воспроизведение срезов декодированных сэмплов,
//! пауза, громкость, скорость, позиция, признак конца.

use crate::decoder::DecodedAudio;
use rodio::Source;
use rodio::{DeviceSinkBuilder, MixerDeviceSink, Player};
use std::num::{NonZeroU16, NonZeroU32};
use std::sync::Arc;
use std::time::Instant;

// Перемотка и повторы разделяют исходный буфер, без копирования PCM.
struct AudioSlice {
    audio: Arc<DecodedAudio>,
    indices: std::ops::Range<usize>,
}
impl Iterator for AudioSlice {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        self.indices.next().map(|i| self.audio.samples[i])
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.indices.size_hint()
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
        let ch = audio.channels.max(1);
        let sr = audio.sample_rate.max(1);
        let s0 = (((r.0 + pos) * sr as f32).round() as usize).saturating_mul(ch);
        let s1 = (((r.1) * sr as f32).round() as usize)
            .saturating_mul(ch)
            .min(audio.samples.len());
        let player = Player::connect_new(self._device.mixer());
        player.set_volume(self.volume);
        player.set_speed(self.speed);
        if paused {
            player.pause();
        }
        player.append(AudioSlice {
            audio: audio.clone(),
            indices: s0.min(s1)..s1,
        });
        // Прежний Player дропнется и остановится.
        self.player = Some(player);
        self.st = Some(PlayState {
            track_id,
            audio,
            range: r,
            pos0: pos,
            paused,
            appended_at: Instant::now(),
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
        let p = self.player.as_ref()?;
        // get_pos() — фактическое время звучания; пересчёт в позицию трека.
        let elapsed = p.get_pos().as_secs_f32() * self.speed;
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
    #[test]
    fn shared_slice_respects_stereo_boundaries() {
        let audio = Arc::new(DecodedAudio {
            samples: vec![0., 0., 0.25, -0.25, 0.5, -0.5, 0., 0.],
            channels: 2,
            sample_rate: 44100,
            title: None,
            artist: None,
            cover: None,
        });
        let slice = AudioSlice {
            audio: audio.clone(),
            indices: 2..6,
        };
        assert_eq!(slice.channels().get(), 2);
        assert_eq!(slice.sample_rate().get(), 44100);
        assert_eq!(slice.collect::<Vec<_>>(), &audio.samples[2..6]);
        assert_eq!(
            AudioSlice {
                audio,
                indices: 8..8
            }
            .next(),
            None
        );
    }
}
