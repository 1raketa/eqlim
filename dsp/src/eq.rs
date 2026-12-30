//! Параметрический эквалайзер: до 20 полос на biquad, стерео.

use crate::biquad::{Biquad, Coeffs, FilterType};

pub const MAX_BANDS: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BandParams {
    pub kind: FilterType,
    pub freq: f32,
    pub gain_db: f32,
    pub q: f32,
    pub enabled: bool,
}

/// Сколько полос включено в стартовой раскладке.
pub const DEFAULT_BANDS: usize = 10;

/// Плоская стартовая раскладка: low shelf, 8 peaking, high shelf. Остальные слоты выключены.
pub fn default_bands() -> [BandParams; MAX_BANDS] {
    const F: [f32; DEFAULT_BANDS] =
        [31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];
    std::array::from_fn(|i| {
        let shelf = i == 0 || i == DEFAULT_BANDS - 1;
        BandParams {
            kind: match i {
                0 => FilterType::LowShelf,
                i if i == DEFAULT_BANDS - 1 => FilterType::HighShelf,
                _ => FilterType::Peaking,
            },
            freq: F.get(i).copied().unwrap_or(1000.0),
            gain_db: 0.0,
            q: if shelf { 0.707 } else { 1.0 },
            enabled: i < DEFAULT_BANDS,
        }
    })
}

pub struct Equalizer {
    sr: f32,
    bands: [BandParams; MAX_BANDS],
    filt: [[Biquad; 2]; MAX_BANDS],
    active: [bool; MAX_BANDS],
}

impl Equalizer {
    pub fn new(sr: f32) -> Self {
        let mut eq = Self {
            sr,
            bands: default_bands(),
            filt: [[Biquad::default(); 2]; MAX_BANDS],
            active: [false; MAX_BANDS],
        };
        for i in 0..MAX_BANDS {
            let b = eq.bands[i];
            eq.set_band(i, &b);
        }
        eq
    }

    pub fn sample_rate(&self) -> f32 {
        self.sr
    }

    pub fn band(&self, i: usize) -> BandParams {
        self.bands[i]
    }

    /// Состояние фильтров сохраняется, меняются только коэффициенты.
    pub fn set_band(&mut self, i: usize, p: &BandParams) {
        if i >= MAX_BANDS {
            return;
        }
        self.bands[i] = *p;
        let c = Coeffs::new(p.kind, self.sr, p.freq, p.q, p.gain_db);
        self.filt[i][0].set_coeffs(c);
        self.filt[i][1].set_coeffs(c);
        let pass = matches!(p.kind, FilterType::HighPass | FilterType::LowPass);
        let active = p.enabled && (pass || p.gain_db.abs() > 0.01);
        // Полоса включается заново: не тащить в неё старое состояние фильтра.
        if active && !self.active[i] {
            self.filt[i][0].reset();
            self.filt[i][1].reset();
        }
        self.active[i] = active;
    }

    pub fn reset(&mut self) {
        for f in self.filt.iter_mut().flatten() {
            f.reset();
        }
    }

    #[inline]
    pub fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        let (mut a, mut b) = (l as f64, r as f64);
        for i in 0..MAX_BANDS {
            if self.active[i] {
                a = self.filt[i][0].process(a);
                b = self.filt[i][1].process(b);
            }
        }
        (a as f32, b as f32)
    }

    pub fn process_block(&mut self, l: &mut [f32], r: &mut [f32]) {
        let n = l.len().min(r.len());
        for i in 0..n {
            let (a, b) = self.process(l[i], r[i]);
            l[i] = a;
            r[i] = b;
        }
    }

    /// Суммарная АЧХ в дБ (для рисования кривой в GUI).
    pub fn response_db(&self, freq: f32) -> f32 {
        let mut db = 0.0;
        for i in 0..MAX_BANDS {
            if self.active[i] {
                db += self.filt[i][0].c.magnitude_db(freq, self.sr);
            }
        }
        db
    }

    pub fn response_curve(&self, freqs: &[f32], out: &mut [f32]) {
        for (o, &f) in out.iter_mut().zip(freqs) {
            *o = self.response_db(f);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(eq: &mut Equalizer, i: usize, kind: FilterType, f: f32, g: f32, q: f32) {
        eq.set_band(i, &BandParams { kind, freq: f, gain_db: g, q, enabled: true });
    }

    #[test]
    fn peaking_gain_at_center() {
        let mut eq = Equalizer::new(48000.0);
        set(&mut eq, 5, FilterType::Peaking, 1000.0, 6.0, 1.0);
        assert!((eq.response_db(1000.0) - 6.0).abs() < 0.01);
        assert!(eq.response_db(50.0).abs() < 0.3);
        assert!(eq.response_db(15000.0).abs() < 0.3);
    }

    #[test]
    fn shelves() {
        let mut eq = Equalizer::new(48000.0);
        set(&mut eq, 0, FilterType::LowShelf, 100.0, 6.0, 0.707);
        assert!((eq.response_db(20.0) - 6.0).abs() < 0.5);
        assert!(eq.response_db(10000.0).abs() < 0.1);
        let mut eq = Equalizer::new(48000.0);
        set(&mut eq, 9, FilterType::HighShelf, 8000.0, -6.0, 0.707);
        assert!((eq.response_db(20000.0) + 6.0).abs() < 0.8);
        assert!(eq.response_db(100.0).abs() < 0.1);
    }

    #[test]
    fn time_domain_matches_response() {
        let sr = 48000.0f32;
        let mut eq = Equalizer::new(sr);
        set(&mut eq, 5, FilterType::Peaking, 1000.0, 6.0, 1.0);
        let n = 48000;
        let mut peak = 0.0f32;
        for i in 0..n {
            let x = 0.1 * (2.0 * std::f32::consts::PI * 1000.0 * i as f32 / sr).sin();
            let (y, _) = eq.process(x, x);
            if i > n / 2 {
                peak = peak.max(y.abs());
            }
        }
        let gain_db = 20.0 * (peak / 0.1).log10();
        assert!((gain_db - 6.0).abs() < 0.05, "gain {gain_db}");
    }

    #[test]
    fn flat_is_transparent() {
        let mut eq = Equalizer::new(48000.0);
        assert_eq!(eq.process(0.5, -0.25), (0.5, -0.25));
    }
}
