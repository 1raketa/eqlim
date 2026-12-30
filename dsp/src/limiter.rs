//! Лимитер в стиле Waves L1 с lookahead.
//!
//! Схема на каждый сэмпл:
//!   вход * (-threshold) -> детектор пика (стерео-связанный, опционально true-peak)
//!   -> цель g = ceiling/peak -> минимум по окну lookahead
//!   -> release-огибающая (мгновенно вниз, экспонента вверх)
//!   -> скользящее среднее длиной lookahead (плавный attack)
//!   -> умножение на задержанный сигнал.
//! Минимум по окну + среднее той же длины дают гарантию: усиление всегда не выше
//! цели для любого сэмпла, перегрузок нет (проверяется тестом `clamp_events == 0`).

use crate::{db_to_lin, lin_to_db};
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LimiterParams {
    /// Порог в дБ (<= 0). Чем ниже, тем больше входное усиление, как у L1.
    pub threshold_db: f32,
    pub ceiling_db: f32,
    pub release_ms: f32,
    pub auto_release: bool,
}

impl Default for LimiterParams {
    fn default() -> Self {
        Self { threshold_db: 0.0, ceiling_db: -0.3, release_ms: 100.0, auto_release: true }
    }
}

/// Параметры, которые требуют пересоздания лимитера (не меняются на лету).
#[derive(Clone, Copy, Debug)]
pub struct LimiterConfig {
    pub lookahead_ms: f32,
    /// 1 = только sample-peak, 2 или 4 = true-peak с оверсэмплингом.
    pub oversample: usize,
}

impl Default for LimiterConfig {
    fn default() -> Self {
        Self { lookahead_ms: 2.0, oversample: 2 }
    }
}

const TP_HALF: usize = 8; // полуширина интерполяционного ядра, в сэмплах

pub struct Limiter {
    sr: f32,
    la: usize,
    os: usize,
    det_delay: usize,

    dl: Vec<f32>,
    dr: Vec<f32>,
    dpos: usize,

    targets: Vec<f32>,
    tpos: usize,

    rel_state: f32,

    box_buf: Vec<f32>,
    box_pos: usize,
    box_sum: f64,

    hist_l: Vec<f32>,
    hist_r: Vec<f32>,
    hpos: usize,
    kernels: Vec<f32>,

    avg_gr_db: f32,
    avg_coef: f32,
    cur_gr_db: f32,
    max_gr_db: f32,
    clamp_hits: u32,
}

fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-12 {
        1.0
    } else {
        (PI * x).sin() / (PI * x)
    }
}

fn blackman(d: f64, half: f64) -> f64 {
    0.42 + 0.5 * (PI * d / half).cos() + 0.08 * (2.0 * PI * d / half).cos()
}

impl Limiter {
    pub fn new(sr: f32, cfg: LimiterConfig) -> Self {
        let la = ((cfg.lookahead_ms.clamp(0.5, 10.0) * 0.001 * sr).round() as usize).max(1);
        let os = match cfg.oversample {
            4.. => 4,
            2..=3 => 2,
            _ => 1,
        };
        let det_delay = if os > 1 { TP_HALF } else { 0 };
        let dlen = la + det_delay;
        let taps = 2 * TP_HALF;

        let mut kernels = Vec::new();
        for p in 1..os {
            let frac = p as f64 / os as f64;
            for k in 0..taps {
                let d = (TP_HALF as f64 - 1.0 - k as f64) + frac;
                kernels.push((sinc(d) * blackman(d, TP_HALF as f64)) as f32);
            }
        }

        Self {
            sr,
            la,
            os,
            det_delay,
            dl: vec![0.0; dlen],
            dr: vec![0.0; dlen],
            dpos: 0,
            targets: vec![1.0; la + 1],
            tpos: 0,
            rel_state: 1.0,
            box_buf: vec![1.0; la + 1],
            box_pos: 0,
            box_sum: (la + 1) as f64,
            hist_l: vec![0.0; taps],
            hist_r: vec![0.0; taps],
            hpos: 0,
            kernels,
            avg_gr_db: 0.0,
            avg_coef: 1.0 - (-1.0 / (0.5 * sr)).exp(),
            cur_gr_db: 0.0,
            max_gr_db: 0.0,
            clamp_hits: 0,
        }
    }

    /// Задержка сигнала в сэмплах (для компенсации в APO / расширении).
    pub fn latency_samples(&self) -> usize {
        self.la + self.det_delay
    }

    pub fn gain_reduction_db(&self) -> f32 {
        self.cur_gr_db
    }

    /// Максимум GR с прошлого вызова (для метра, читается раз в блок).
    pub fn take_max_gr_db(&mut self) -> f32 {
        let m = self.max_gr_db;
        self.max_gr_db = self.cur_gr_db;
        m
    }

    /// Сколько раз пришлось подрезать выход жёстким клипом. Должно быть 0.
    pub fn clamp_events(&self) -> u32 {
        self.clamp_hits
    }

    pub fn reset(&mut self) {
        self.dl.fill(0.0);
        self.dr.fill(0.0);
        self.targets.fill(1.0);
        self.box_buf.fill(1.0);
        self.box_sum = self.box_buf.len() as f64;
        self.hist_l.fill(0.0);
        self.hist_r.fill(0.0);
        self.rel_state = 1.0;
        self.avg_gr_db = 0.0;
        self.cur_gr_db = 0.0;
        self.max_gr_db = 0.0;
    }

    pub fn process_block(&mut self, p: &LimiterParams, l: &mut [f32], r: &mut [f32]) {
        let n = l.len().min(r.len());
        let in_gain = db_to_lin(-p.threshold_db.clamp(-30.0, 0.0));
        let ceil = db_to_lin(p.ceiling_db.clamp(-20.0, 0.0));
        let rel_ms = if p.auto_release {
            // Короткие пики восстанавливаются быстро, долгая нагрузка медленнее (меньше "дыхания").
            40.0 + 360.0 * (self.avg_gr_db / 6.0).clamp(0.0, 1.0)
        } else {
            p.release_ms.clamp(1.0, 1000.0)
        };
        let rel_coef = (-1.0 / (rel_ms * 0.001 * self.sr)).exp();

        for i in 0..n {
            let (a, b) = self.tick(l[i], r[i], in_gain, ceil, rel_coef);
            l[i] = a;
            r[i] = b;
        }
    }

    #[inline]
    fn tick(&mut self, l: f32, r: f32, in_gain: f32, ceil: f32, rel_coef: f32) -> (f32, f32) {
        let l = if l.is_finite() { l } else { 0.0 };
        let r = if r.is_finite() { r } else { 0.0 };
        let xl = l * in_gain;
        let xr = r * in_gain;

        // Детектор пика.
        let peak = if self.os == 1 {
            xl.abs().max(xr.abs())
        } else {
            let n = 2 * TP_HALF;
            self.hist_l[self.hpos] = xl;
            self.hist_r[self.hpos] = xr;
            self.hpos = (self.hpos + 1) % n;
            // hpos указывает на самый старый сэмпл; центр ядра = k = TP_HALF - 1.
            let c = (self.hpos + TP_HALF - 1) % n;
            let mut pk = self.hist_l[c].abs().max(self.hist_r[c].abs());
            for ph in 0..self.os - 1 {
                let ker = &self.kernels[ph * n..(ph + 1) * n];
                let mut sl = 0.0f32;
                let mut sr = 0.0f32;
                for k in 0..n {
                    let idx = (self.hpos + k) % n;
                    sl += self.hist_l[idx] * ker[k];
                    sr += self.hist_r[idx] * ker[k];
                }
                pk = pk.max(sl.abs()).max(sr.abs());
            }
            pk
        };

        // Линия задержки аудио: la + det_delay сэмплов.
        let dl_out = self.dl[self.dpos];
        let dr_out = self.dr[self.dpos];
        self.dl[self.dpos] = xl;
        self.dr[self.dpos] = xr;
        self.dpos = (self.dpos + 1) % self.dl.len();

        // Цель и минимум по окну lookahead (la + 1 последних целей).
        let t = if peak > ceil { ceil / peak } else { 1.0 };
        self.targets[self.tpos] = t;
        self.tpos = (self.tpos + 1) % self.targets.len();
        let mut m = 1.0f32;
        for &v in &self.targets {
            if v < m {
                m = v;
            }
        }

        // Release: вниз мгновенно, вверх экспонентой к 1.
        self.rel_state = m.min(1.0 - (1.0 - self.rel_state) * rel_coef);

        // Скользящее среднее длины la + 1: плавный attack.
        self.box_sum += (self.rel_state - self.box_buf[self.box_pos]) as f64;
        self.box_buf[self.box_pos] = self.rel_state;
        self.box_pos = (self.box_pos + 1) % self.box_buf.len();
        let g = ((self.box_sum / self.box_buf.len() as f64) as f32).min(1.0);

        let gr = -lin_to_db(g);
        self.cur_gr_db = gr;
        if gr > self.max_gr_db {
            self.max_gr_db = gr;
        }
        self.avg_gr_db += (gr - self.avg_gr_db) * self.avg_coef;

        let mut ol = dl_out * g;
        let mut or = dr_out * g;
        let lim = ceil * (1.0 + 1e-5);
        if ol.abs() > lim || or.abs() > lim {
            self.clamp_hits += 1;
        }
        ol = ol.clamp(-ceil, ceil);
        or = or.clamp(-ceil, ceil);
        (ol, or)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48000.0;

    fn noise_bursts(n: usize) -> (Vec<f32>, Vec<f32>) {
        let mut seed = 12345u32;
        let mut l = vec![0.0f32; n];
        let mut r = vec![0.0f32; n];
        for i in 0..n {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let v = (seed >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0;
            l[i] = v * 0.95 * (i as f32 * 0.002).sin().abs();
            r[i] = -v * 0.7;
        }
        (l, r)
    }

    #[test]
    fn never_exceeds_ceiling_sample_peak() {
        let mut lim = Limiter::new(SR, LimiterConfig { lookahead_ms: 3.0, oversample: 1 });
        let p = LimiterParams { threshold_db: -12.0, ceiling_db: -0.3, release_ms: 80.0, auto_release: false };
        let (mut l, mut r) = noise_bursts(96000);
        lim.process_block(&p, &mut l, &mut r);
        assert_eq!(lim.clamp_events(), 0);
        let ceil = db_to_lin(-0.3);
        assert!(l.iter().chain(r.iter()).all(|x| x.abs() <= ceil + 1e-6));
    }

    #[test]
    fn never_clamps_with_true_peak_and_auto_release() {
        let mut lim = Limiter::new(SR, LimiterConfig { lookahead_ms: 2.0, oversample: 4 });
        let p = LimiterParams { threshold_db: -9.0, ceiling_db: -1.0, release_ms: 100.0, auto_release: true };
        let (mut l, mut r) = noise_bursts(96000);
        for chunk in 0..(96000 / 512) {
            let s = chunk * 512;
            lim.process_block(&p, &mut l[s..s + 512], &mut r[s..s + 512]);
        }
        assert_eq!(lim.clamp_events(), 0);
    }

    #[test]
    fn threshold_boosts_quiet_signal() {
        let mut lim = Limiter::new(SR, LimiterConfig { lookahead_ms: 2.0, oversample: 1 });
        let p = LimiterParams { threshold_db: -10.0, ceiling_db: -0.3, release_ms: 100.0, auto_release: false };
        let n = 48000;
        let mut l: Vec<f32> =
            (0..n).map(|i| 0.1 * (2.0 * std::f32::consts::PI * 1000.0 * i as f32 / SR).sin()).collect();
        let mut r = l.clone();
        lim.process_block(&p, &mut l, &mut r);
        let peak = l[n / 2..].iter().fold(0.0f32, |a, &x| a.max(x.abs()));
        // -20 dBFS + 10 dB = -10 dBFS, лимитер молчит.
        assert!((lin_to_db(peak) + 10.0).abs() < 0.05, "peak {} dB", lin_to_db(peak));
    }

    #[test]
    fn true_peak_catches_intersample_peaks() {
        // sin(pi*n/2 + pi/4): сэмплы +-0.707, истинный пик 1.0.
        let n = 9600;
        let sig: Vec<f32> =
            (0..n).map(|i| (std::f32::consts::FRAC_PI_2 * i as f32 + std::f32::consts::FRAC_PI_4).sin()).collect();
        let p = LimiterParams { threshold_db: 0.0, ceiling_db: -3.0, release_ms: 100.0, auto_release: false };

        let run = |os: usize| {
            let mut lim = Limiter::new(SR, LimiterConfig { lookahead_ms: 2.0, oversample: os });
            let mut l = sig.clone();
            let mut r = sig.clone();
            lim.process_block(&p, &mut l, &mut r);
            l[n / 2..].iter().fold(0.0f32, |a, &x| a.max(x.abs()))
        };
        let without = run(1);
        let with = run(4);
        assert!(without > 0.69, "without {without}");
        assert!(with < 0.56, "with {with}");
    }

    #[test]
    fn latency_reported() {
        let lim = Limiter::new(SR, LimiterConfig { lookahead_ms: 2.0, oversample: 1 });
        assert_eq!(lim.latency_samples(), 96);
        let lim = Limiter::new(SR, LimiterConfig { lookahead_ms: 2.0, oversample: 4 });
        assert_eq!(lim.latency_samples(), 96 + TP_HALF);
    }
}
