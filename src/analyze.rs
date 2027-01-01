//! Анализ трека: пики волны для отрисовки.
//! «Лучшая часть» НЕ определяется автоматически — её задаёт пользователь
//! (перетаскивание правой кнопкой по волне или ПКМ-меню).

/// Длительность заранее неизвестна. При заполнении объединяем соседние
/// интервалы попарно, сохраняя максимумы и ограничивая память 64 КиБ.
#[derive(Default)]
pub struct Waveform {
    bins: Vec<f32>,
    width: usize,
    remaining: usize,
}

impl Waveform {
    const LIMIT: usize = 16384;

    pub fn push(&mut self, samples: &[f32], channels: usize) {
        for frame in samples.chunks_exact(channels) {
            if self.remaining == 0 {
                if self.bins.len() == Self::LIMIT {
                    for i in 0..Self::LIMIT / 2 {
                        self.bins[i] = self.bins[2 * i].max(self.bins[2 * i + 1]);
                    }
                    self.bins.truncate(Self::LIMIT / 2);
                    self.width *= 2;
                }
                self.width = self.width.max(1);
                self.remaining = self.width;
                self.bins.push(0.);
            }
            let peak = self.bins.last_mut().unwrap();
            for v in frame {
                *peak = peak.max(v.abs());
            }
            self.remaining -= 1;
        }
    }

    pub fn finish(self, n: usize) -> Vec<f32> {
        let n = n.max(64).min(self.bins.len());
        let mut peaks = vec![0f32; n];
        for (i, p) in peaks.iter_mut().enumerate() {
            let range = i * self.bins.len() / n..(i + 1) * self.bins.len() / n;
            *p = self.bins[range].iter().copied().fold(0., f32::max);
        }
        let max = peaks.iter().cloned().fold(0f32, f32::max).max(1e-6);
        // sqrt — перцептуальное выравнивание, чтобы тихие места не «пропадали».
        peaks
            .iter_mut()
            .for_each(|p| *p = (*p / max).sqrt().min(1.0));
        peaks
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peaks_shape_and_norm() {
        let rate = 22050u32;
        let n = (10 * rate) as usize;
        let mut v = Vec::with_capacity(n * 2);
        for i in 0..n {
            let t = i as f32 / rate as f32;
            let amp = if t < 5.0 { 0.1 } else { 0.8 };
            let s = amp * (2.0 * std::f32::consts::PI * 220.0 * t).sin();
            v.push(s);
            v.push(s);
        }
        let mut wave = Waveform::default();
        wave.push(&v, 2);
        assert!(wave.bins.len() <= Waveform::LIMIT);
        let p = wave.finish(1200);
        assert_eq!(p.len(), 1200);
        assert!(p.iter().all(|x| (0.0..=1.0).contains(x)));
        // вторая половина громче — её пики в среднем заметно выше
        let first: f32 = p[..600].iter().sum();
        let second: f32 = p[600..].iter().sum();
        assert!(second > first * 1.3, "{first} vs {second}");
    }

    #[test]
    fn peaks_survive_compaction_and_packet_boundaries() {
        let mut wave = Waveform::default();
        let mut samples = vec![0.; 2 * (Waveform::LIMIT * 4 + 1)];
        samples[1] = -1.;
        *samples.last_mut().unwrap() = 0.25;
        for packet in samples.chunks(2304) {
            wave.push(packet, 2);
        }
        assert!(wave.bins.capacity() <= Waveform::LIMIT);
        let p = wave.finish(1200);
        assert_eq!(p[0], 1.);
        assert_eq!(p[1199], 0.5);
    }

    #[test]
    fn empty_input() {
        assert!(Waveform::default().finish(1200).is_empty());
    }
}
