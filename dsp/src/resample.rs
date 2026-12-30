//! Простой стерео-ресемплер (Catmull-Rom) на случай разных частот у кабеля и устройства вывода.

pub struct Resampler {
    step: f64,
    t: f64,
    h: [[f32; 2]; 4],
}

impl Resampler {
    pub fn new(from_hz: u32, to_hz: u32) -> Self {
        Self { step: from_hz as f64 / to_hz as f64, t: 0.0, h: [[0.0; 2]; 4] }
    }

    /// Принимает один входной кадр, дописывает в `out` готовые интерливные сэмплы.
    pub fn push(&mut self, frame: [f32; 2], out: &mut Vec<f32>) {
        self.h = [self.h[1], self.h[2], self.h[3], frame];
        while self.t < 1.0 {
            let t = self.t as f32;
            for c in 0..2 {
                let (a, b, d, e) = (self.h[0][c], self.h[1][c], self.h[2][c], self.h[3][c]);
                out.push(
                    b + 0.5 * t * (d - a + t * (2.0 * a - 5.0 * b + 4.0 * d - e + t * (3.0 * (b - d) + e - a))),
                );
            }
            self.t += self.step;
        }
        self.t -= 1.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_length_follows_ratio() {
        let mut r = Resampler::new(44100, 48000);
        let mut out = Vec::new();
        for _ in 0..44100 {
            r.push([0.5, -0.5], &mut out);
        }
        assert!((out.len() as i64 - 96000).abs() <= 4);
        assert!((out[out.len() - 2] - 0.5).abs() < 1e-5);
    }
}
