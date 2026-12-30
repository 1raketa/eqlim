//! Цепочка EQ -> лимитер. Живёт в аудиопотоке, параметры берёт из SharedParams.

use crate::eq::{Equalizer, MAX_BANDS};
use crate::limiter::{Limiter, LimiterConfig};
use crate::params::SharedParams;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;

const CHUNK: usize = 1024;

pub struct Chain {
    pub eq: Equalizer,
    pub limiter: Limiter,
    params: Arc<SharedParams>,
    sl: Vec<f32>,
    sr: Vec<f32>,
}

impl Chain {
    pub fn new(sample_rate: f32, params: Arc<SharedParams>, cfg: LimiterConfig) -> Self {
        Self {
            eq: Equalizer::new(sample_rate),
            limiter: Limiter::new(sample_rate, cfg),
            params,
            sl: vec![0.0; CHUNK],
            sr: vec![0.0; CHUNK],
        }
    }

    pub fn latency_samples(&self) -> usize {
        if self.params.bypass.load(Relaxed) {
            0
        } else {
            self.limiter.latency_samples()
        }
    }

    /// Подтянуть изменившиеся параметры EQ (дёшево: сравнение 10 структур).
    fn sync(&mut self) {
        for i in 0..MAX_BANDS {
            let p = self.params.band(i);
            if p != self.eq.band(i) {
                self.eq.set_band(i, &p);
            }
        }
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        if self.params.bypass.load(Relaxed) {
            self.params.gr_db.set(0.0);
            return;
        }
        self.sync();
        self.eq.process_block(l, r);
        let lp = self.params.limiter();
        self.limiter.process_block(&lp, l, r);
        self.params.gr_db.set(self.limiter.take_max_gr_db());
    }

    /// Интерлив-буфер (cpal / APO). Моно дублируется, лишние каналы остаются нетронутыми.
    pub fn process_interleaved(&mut self, buf: &mut [f32], channels: usize) {
        if channels < 2 {
            return;
        }
        for chunk in buf.chunks_mut(CHUNK * channels) {
            let frames = chunk.len() / channels;
            for f in 0..frames {
                self.sl[f] = chunk[f * channels];
                self.sr[f] = chunk[f * channels + 1];
            }
            let (mut l, mut r) = (std::mem::take(&mut self.sl), std::mem::take(&mut self.sr));
            self.process(&mut l[..frames], &mut r[..frames]);
            for f in 0..frames {
                chunk[f * channels] = l[f];
                chunk[f * channels + 1] = r[f];
            }
            self.sl = l;
            self.sr = r;
        }
    }
}
