//! Общие параметры: GUI пишет, аудиопоток читает. Только атомики, без блокировок.

use crate::atomic::AtomicF32;
use crate::biquad::FilterType;
use crate::eq::{default_bands, BandParams, MAX_BANDS};
use crate::limiter::LimiterParams;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

pub struct BandShared {
    kind: AtomicU32,
    freq: AtomicF32,
    gain_db: AtomicF32,
    q: AtomicF32,
    enabled: AtomicBool,
}

impl BandShared {
    fn new(p: &BandParams) -> Self {
        Self {
            kind: AtomicU32::new(p.kind as u32),
            freq: AtomicF32::new(p.freq),
            gain_db: AtomicF32::new(p.gain_db),
            q: AtomicF32::new(p.q),
            enabled: AtomicBool::new(p.enabled),
        }
    }
}

pub struct SharedParams {
    bands: [BandShared; MAX_BANDS],
    pub threshold_db: AtomicF32,
    pub ceiling_db: AtomicF32,
    pub release_ms: AtomicF32,
    pub auto_release: AtomicBool,
    pub bypass: AtomicBool,
    /// Пишет аудиопоток, читает GUI: текущая gain reduction в дБ (положительное число).
    pub gr_db: AtomicF32,
}

impl Default for SharedParams {
    fn default() -> Self {
        Self::new()
    }
}

impl SharedParams {
    pub fn new() -> Self {
        let d = default_bands();
        let lp = LimiterParams::default();
        Self {
            bands: std::array::from_fn(|i| BandShared::new(&d[i])),
            threshold_db: AtomicF32::new(lp.threshold_db),
            ceiling_db: AtomicF32::new(lp.ceiling_db),
            release_ms: AtomicF32::new(lp.release_ms),
            auto_release: AtomicBool::new(lp.auto_release),
            bypass: AtomicBool::new(false),
            gr_db: AtomicF32::new(0.0),
        }
    }

    pub fn set_band(&self, i: usize, p: &BandParams) {
        if let Some(b) = self.bands.get(i) {
            b.kind.store(p.kind as u32, Relaxed);
            b.freq.set(p.freq);
            b.gain_db.set(p.gain_db);
            b.q.set(p.q);
            b.enabled.store(p.enabled, Relaxed);
        }
    }

    pub fn band(&self, i: usize) -> BandParams {
        let b = &self.bands[i];
        BandParams {
            kind: FilterType::from_u32(b.kind.load(Relaxed)),
            freq: b.freq.get(),
            gain_db: b.gain_db.get(),
            q: b.q.get(),
            enabled: b.enabled.load(Relaxed),
        }
    }

    pub fn limiter(&self) -> LimiterParams {
        LimiterParams {
            threshold_db: self.threshold_db.get(),
            ceiling_db: self.ceiling_db.get(),
            release_ms: self.release_ms.get(),
            auto_release: self.auto_release.load(Relaxed),
        }
    }
}
