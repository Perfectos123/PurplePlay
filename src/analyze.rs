//! Анализ трека: пики волны для отрисовки.
//! «Лучшая часть» НЕ определяется автоматически — её задаёт пользователь
//! (перетаскивание правой кнопкой по волне или ПКМ-меню).

/// Пики волны: `n` значений 0..=1 по всей длительности.
pub fn peaks(samples: &[f32], channels: usize, n: usize) -> Vec<f32> {
    let ch = channels.max(1);
    let frames = samples.len() / ch;
    if frames == 0 {
        return vec![];
    }
    let n = n.max(64).min(frames);
    let mut peaks = vec![0f32; n];

    for (i, p) in peaks.iter_mut().enumerate() {
        let s = i * frames / n;
        let e = (i + 1) * frames / n;
        let mut m = 0f32;
        for j in s..e {
            // максимум по всем каналам кадра
            let mut fmax = 0f32;
            for c in 0..ch {
                let a = samples[j * ch + c].abs();
                if a > fmax {
                    fmax = a;
                }
            }
            if fmax > m {
                m = fmax;
            }
        }
        *p = m;
    }
    let max = peaks.iter().cloned().fold(0f32, f32::max).max(1e-6);
    // sqrt — перцептуальное выравнивание, чтобы тихие места не «пропадали».
    peaks
        .iter_mut()
        .for_each(|p| *p = (*p / max).sqrt().min(1.0));
    peaks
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
        let p = peaks(&v, 2, 1200);
        assert_eq!(p.len(), 1200);
        assert!(p.iter().all(|x| (0.0..=1.0).contains(x)));
        // вторая половина громче — её пики в среднем заметно выше
        let first: f32 = p[..600].iter().sum();
        let second: f32 = p[600..].iter().sum();
        assert!(second > first * 1.3, "{first} vs {second}");
    }

    #[test]
    fn empty_input() {
        assert!(peaks(&[], 2, 1200).is_empty());
    }
}
