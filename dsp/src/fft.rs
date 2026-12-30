//! Радикс-2 FFT на месте. Таблицы считаются один раз в `new`.

use std::f64::consts::PI;

pub struct Fft {
    n: usize,
    cos: Vec<f32>,
    sin: Vec<f32>,
    rev: Vec<usize>,
}

impl Fft {
    pub fn new(n: usize) -> Self {
        assert!(n.is_power_of_two() && n >= 2);
        let bits = n.trailing_zeros();
        let rev = (0..n).map(|i| i.reverse_bits() >> (usize::BITS - bits)).collect();
        let cos = (0..n / 2).map(|k| (-2.0 * PI * k as f64 / n as f64).cos() as f32).collect();
        let sin = (0..n / 2).map(|k| (-2.0 * PI * k as f64 / n as f64).sin() as f32).collect();
        Self { n, cos, sin, rev }
    }

    pub fn size(&self) -> usize {
        self.n
    }

    pub fn forward(&self, re: &mut [f32], im: &mut [f32]) {
        let n = self.n;
        assert!(re.len() == n && im.len() == n);
        for i in 0..n {
            let j = self.rev[i];
            if j > i {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let mut len = 2;
        while len <= n {
            let half = len / 2;
            let step = n / len;
            let mut start = 0;
            while start < n {
                for j in 0..half {
                    let (wr, wi) = (self.cos[j * step], self.sin[j * step]);
                    let a = start + j;
                    let b = a + half;
                    let tr = re[b] * wr - im[b] * wi;
                    let ti = re[b] * wi + im[b] * wr;
                    re[b] = re[a] - tr;
                    im[b] = im[a] - ti;
                    re[a] += tr;
                    im[a] += ti;
                }
                start += len;
            }
            len <<= 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sine_lands_in_right_bin() {
        let n = 4096;
        let fft = Fft::new(n);
        let mut re: Vec<f32> =
            (0..n).map(|i| (2.0 * std::f32::consts::PI * 100.0 * i as f32 / n as f32).sin()).collect();
        let mut im = vec![0.0f32; n];
        fft.forward(&mut re, &mut im);
        let mag: Vec<f32> = (0..n / 2).map(|k| re[k] * re[k] + im[k] * im[k]).collect();
        let argmax = mag.iter().enumerate().max_by(|a, b| a.1.partial_cmp(b.1).unwrap()).unwrap().0;
        assert_eq!(argmax, 100);
        assert!((mag[100].sqrt() - n as f32 / 2.0).abs() < 1.0);
    }
}
