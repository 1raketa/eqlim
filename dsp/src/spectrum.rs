//! Анализатор спектра: FFT 4096, окно Ханна, лог-полосы, сглаживание.
//! Аудиопоток кидает моно-сэмплы через `push_mono`, GUI-сторона зовёт `compute` ~60 раз/с.

use crate::fft::Fft;
use std::f32::consts::PI;

pub const FFT_SIZE: usize = 4096;
const FLOOR_DB: f32 = -100.0;

pub struct Spectrum {
    sr: f32,
    fft: Fft,
    ring: Vec<f32>,
    pos: usize,
    window: Vec<f32>,
    re: Vec<f32>,
    im: Vec<f32>,
    power: Vec<f32>,
    edges: Vec<f32>,
    smoothed: Vec<f32>,
}

impl Spectrum {
    pub fn new(sr: f32, bands: usize, f_min: f32, f_max: f32) -> Self {
        let window = (0..FFT_SIZE)
            .map(|i| 0.5 - 0.5 * (2.0 * PI * i as f32 / FFT_SIZE as f32).cos())
            .collect();
        let ratio = (f_max / f_min).ln();
        let edges = (0..=bands).map(|i| f_min * (ratio * i as f32 / bands as f32).exp()).collect();
        Self {
            sr,
            fft: Fft::new(FFT_SIZE),
            ring: vec![0.0; FFT_SIZE],
            pos: 0,
            window,
            re: vec![0.0; FFT_SIZE],
            im: vec![0.0; FFT_SIZE],
            power: vec![0.0; FFT_SIZE / 2 + 1],
            edges,
            smoothed: vec![FLOOR_DB; bands],
        }
    }

    pub fn bands(&self) -> usize {
        self.smoothed.len()
    }

    /// Центральные частоты полос (для подписей оси).
    pub fn band_center(&self, i: usize) -> f32 {
        (self.edges[i] * self.edges[i + 1]).sqrt()
    }

    pub fn push_mono(&mut self, samples: &[f32]) {
        for &s in samples {
            self.ring[self.pos] = s;
            self.pos = (self.pos + 1) % FFT_SIZE;
        }
    }

    /// Пишет в `out` уровни полос в дБFS (0 дБ = синус полной шкалы), со сглаживанием.
    pub fn compute(&mut self, out: &mut [f32]) {
        let n = FFT_SIZE;
        for i in 0..n {
            self.re[i] = self.ring[(self.pos + i) % n] * self.window[i];
            self.im[i] = 0.0;
        }
        self.fft.forward(&mut self.re, &mut self.im);

        // Амплитуда синуса A даёт |X| = A * sum(w) / 2, sum(w) = N/2 для Ханна.
        let norm = 2.0 / (n as f32 / 2.0);
        for k in 0..=n / 2 {
            let m = (self.re[k] * self.re[k] + self.im[k] * self.im[k]).sqrt() * norm;
            self.power[k] = m * m;
        }

        let bin_hz = self.sr / n as f32;
        let max_bin = n / 2;
        for b in 0..self.smoothed.len() {
            let lo = self.edges[b] / bin_hz;
            let hi = self.edges[b + 1] / bin_hz;
            let p = if hi - lo < 1.0 {
                // Полоса уже одного бина: линейная интерполяция в центре.
                let mid = 0.5 * (lo + hi);
                let i0 = (mid.floor() as usize).min(max_bin - 1);
                let t = (mid - i0 as f32).clamp(0.0, 1.0);
                self.power[i0] * (1.0 - t) + self.power[i0 + 1] * t
            } else {
                let a = (lo.ceil() as usize).min(max_bin);
                let z = (hi.floor() as usize).clamp(a, max_bin);
                let mut s = 0.0;
                for k in a..=z {
                    s += self.power[k];
                }
                s / (z - a + 1) as f32
            };
            let db = (10.0 * p.max(1e-10).log10()).max(FLOOR_DB);
            // Быстрый подъём, медленный спад.
            let old = self.smoothed[b];
            let k = if db > old { 0.6 } else { 0.12 };
            self.smoothed[b] = old + (db - old) * k;
        }
        for (o, s) in out.iter_mut().zip(&self.smoothed) {
            *o = *s;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_1khz() {
        let sr = 48000.0;
        let mut sp = Spectrum::new(sr, 128, 20.0, 20000.0);
        let sig: Vec<f32> = (0..FFT_SIZE * 2).map(|i| (2.0 * PI * 1000.0 * i as f32 / sr).sin()).collect();
        sp.push_mono(&sig);
        let mut out = vec![0.0; 128];
        for _ in 0..30 {
            sp.compute(&mut out);
        }
        let best = (0..128).max_by(|&a, &b| out[a].partial_cmp(&out[b]).unwrap()).unwrap();
        let f = sp.band_center(best);
        assert!(f > 900.0 && f < 1100.0, "peak band at {f} Hz");
    }
}
