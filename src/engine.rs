//! Аудио-движок на rodio: воспроизведение срезов декодированных сэмплов,
//! пауза, громкость, скорость, позиция, признак конца.

use crate::decoder::DecodedAudio;
use rodio::buffer::SamplesBuffer;
use rodio::{DeviceSinkBuilder, MixerDeviceSink, Player};
use std::num::{NonZeroU16, NonZeroU32};
use std::sync::Arc;
use std::time::Instant;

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
        let data: Vec<f32> = if s1 > s0 {
            audio.samples[s0..s1].to_vec()
        } else {
            vec![0.0; 8]
        };

        let player = Player::connect_new(&self._device.mixer());
        player.set_volume(self.volume);
        player.set_speed(self.speed);
        player.append(SamplesBuffer::new(nzu16(ch as u16), nzu32(sr), data));
        if paused {
            player.pause();
        }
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
