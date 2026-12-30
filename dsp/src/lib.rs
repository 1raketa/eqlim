//! Чистая DSP-математика: без ОС, без зависимостей, совместима с wasm32.
//! Цепочка: EQ -> лимитер.

pub mod atomic;
pub mod biquad;
pub mod chain;
pub mod eq;
pub mod fft;
pub mod limiter;
pub mod params;
pub mod spectrum;

#[inline]
pub fn db_to_lin(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

#[inline]
pub fn lin_to_db(x: f32) -> f32 {
    20.0 * x.max(1e-12).log10()
}

pub mod resample;
