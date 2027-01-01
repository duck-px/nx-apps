//! Levels of the bands of what is heard now, 0..=1, quick to rise and slow to fall.
pub struct Spectrum {
    pub bars: Vec<f32>,
}
impl Spectrum {
    pub fn new(n: usize) -> Spectrum {
        Spectrum { bars: vec![0.; n] }
    }
    pub fn moving(&self) -> bool {
        self.bars.iter().any(|b| *b > 0.01)
    }
    /// `wave`: 1024 samples, or fewer than that: silence.
    pub fn feed(&mut self, wave: &[i16]) {
        let n = self.bars.len();
        let mags = if wave.len() >= 1024 { fft(wave) } else { vec![0.; 512] };
        // bands of a like musical width from bin 1 (43 Hz) to bin 370 (16 kHz)
        let edge = |i: usize| (370f32.powf(i as f32 / n as f32)).max(1. + i as f32);
        for (i, b) in self.bars.iter_mut().enumerate() {
            let (a, z) = (edge(i) as usize, (edge(i + 1) as usize).max(edge(i) as usize + 1));
            let m = mags[a..z.min(512)].iter().fold(0f32, |m, v| m.max(*v));
            // -60..0 dB, high tones lifted: they are always quieter
            let db = 20. * (m + 1e-6).log10() + 20. * i as f32 / n as f32;
            let v = ((db + 55.) / 50.).clamp(0., 1.);
            *b = if v > *b { *b + (v - *b) * 0.6 } else { (*b - 0.035).max(v) };
        }
    }
}
fn fft(w: &[i16]) -> Vec<f32> {
    const N: usize = 1024;
    use std::f32::consts::PI;
    let mut re = [0f32; N];
    let mut im = [0f32; N];
    for i in 0..N {
        let j = (i as u32).reverse_bits() as usize >> 22;
        re[j] = w[i] as f32 / 32768. * (0.5 - 0.5 * (2. * PI * i as f32 / N as f32).cos());
    }
    let mut len = 2;
    while len <= N {
        for k in 0..len / 2 {
            let (s, c) = (-2. * PI * k as f32 / len as f32).sin_cos();
            for a in (k..N).step_by(len) {
                let b = a + len / 2;
                let (x, y) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                (re[b], im[b]) = (re[a] - x, im[a] - y);
                re[a] += x;
                im[a] += y;
            }
        }
        len *= 2;
    }
    (0..N / 2).map(|i| (re[i] * re[i] + im[i] * im[i]).sqrt() * 4. / N as f32).collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_tone_is_one_bar() {
        let w: Vec<i16> = (0..1024).map(|i| ((i as f32 * 2. * std::f32::consts::PI * 40. / 1024.).sin() * 20000.) as i16).collect();
        let m = fft(&w);
        let top = (0..512).max_by(|a, b| m[*a].total_cmp(&m[*b])).unwrap();
        assert_eq!(top, 40);
        assert!((m[40] - 0.61).abs() < 0.05, "{}", m[40]);
        let mut s = Spectrum::new(19);
        for _ in 0..20 {
            s.feed(&w);
        }
        assert!(s.moving());
        for _ in 0..60 {
            s.feed(&[]);
        }
        assert!(!s.moving());
    }
}
