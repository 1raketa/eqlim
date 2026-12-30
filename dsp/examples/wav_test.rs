//! Проверка на файле: cargo run --release -p dsp --example wav_test -- in.wav out.wav [threshold_db] [ceiling_db]
//! Читает PCM16/24 или float32, обрабатывает цепочкой, пишет float32 stereo.

use dsp::chain::Chain;
use dsp::limiter::LimiterConfig;
use dsp::params::SharedParams;
use std::{env, fs, sync::Arc};

fn parse_wav(d: &[u8]) -> Result<(u32, Vec<f32>, Vec<f32>), String> {
    if d.len() < 12 || &d[0..4] != b"RIFF" || &d[8..12] != b"WAVE" {
        return Err("не WAV".into());
    }
    let mut pos = 12;
    let mut fmt: Option<(u16, u16, u32, u16)> = None;
    let mut pcm: &[u8] = &[];
    while pos + 8 <= d.len() {
        let id = &d[pos..pos + 4];
        let size = u32::from_le_bytes([d[pos + 4], d[pos + 5], d[pos + 6], d[pos + 7]]) as usize;
        let body = pos + 8;
        let end = (body + size).min(d.len());
        if id == b"fmt " && end - body >= 16 {
            let b = &d[body..end];
            fmt = Some((
                u16::from_le_bytes([b[0], b[1]]),
                u16::from_le_bytes([b[2], b[3]]),
                u32::from_le_bytes([b[4], b[5], b[6], b[7]]),
                u16::from_le_bytes([b[14], b[15]]),
            ));
        } else if id == b"data" {
            pcm = &d[body..end];
        }
        pos = body + size + (size & 1);
    }
    let (tag, ch, sr, bits) = fmt.ok_or_else(|| "нет fmt".to_string())?;
    let float = tag == 3 || (tag == 0xFFFE && bits == 32);
    let samples: Vec<f32> = match (float, bits) {
        (false, 16) => pcm.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect(),
        (false, 24) => pcm
            .chunks_exact(3)
            .map(|b| (i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8) as f32 / 8388608.0)
            .collect(),
        (true, 32) => pcm.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect(),
        _ => return Err(format!("формат не поддержан: tag {tag}, {bits} бит")),
    };
    let ch = ch.max(1) as usize;
    let frames = samples.len() / ch;
    let l = (0..frames).map(|i| samples[i * ch]).collect();
    let r = (0..frames).map(|i| samples[i * ch + (ch > 1) as usize]).collect();
    Ok((sr, l, r))
}

fn write_wav(path: &str, sr: u32, l: &[f32], r: &[f32]) {
    let data_len = (l.len() * 8) as u32;
    let mut o = Vec::with_capacity(44 + data_len as usize);
    o.extend_from_slice(b"RIFF");
    o.extend_from_slice(&(36 + data_len).to_le_bytes());
    o.extend_from_slice(b"WAVEfmt ");
    o.extend_from_slice(&16u32.to_le_bytes());
    o.extend_from_slice(&3u16.to_le_bytes());
    o.extend_from_slice(&2u16.to_le_bytes());
    o.extend_from_slice(&sr.to_le_bytes());
    o.extend_from_slice(&(sr * 8).to_le_bytes());
    o.extend_from_slice(&8u16.to_le_bytes());
    o.extend_from_slice(&32u16.to_le_bytes());
    o.extend_from_slice(b"data");
    o.extend_from_slice(&data_len.to_le_bytes());
    for i in 0..l.len() {
        o.extend_from_slice(&l[i].to_le_bytes());
        o.extend_from_slice(&r[i].to_le_bytes());
    }
    fs::write(path, o).expect("запись");
}

fn peak_db(l: &[f32], r: &[f32]) -> f32 {
    let p = l.iter().chain(r.iter()).fold(0.0f32, |a, &x| a.max(x.abs()));
    20.0 * p.max(1e-9).log10()
}

fn main() {
    let a: Vec<String> = env::args().collect();
    if a.len() < 3 {
        eprintln!("usage: wav_test in.wav out.wav [threshold_db=-6] [ceiling_db=-0.3]");
        return;
    }
    let thr: f32 = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(-6.0);
    let ceil: f32 = a.get(4).and_then(|s| s.parse().ok()).unwrap_or(-0.3);

    let (sr, mut l, mut r) = parse_wav(&fs::read(&a[1]).expect("чтение")).expect("разбор WAV");
    let in_peak = peak_db(&l, &r);

    let params = Arc::new(SharedParams::new());
    params.threshold_db.set(thr);
    params.ceiling_db.set(ceil);
    let mut chain = Chain::new(sr as f32, params.clone(), LimiterConfig { lookahead_ms: 2.0, oversample: 4 });
    let lat = chain.latency_samples();

    // Хвост: прогоняем нули на длину задержки, затем отбрасываем начальную задержку.
    l.extend(std::iter::repeat(0.0).take(lat));
    r.extend(std::iter::repeat(0.0).take(lat));
    let mut max_gr = 0.0f32;
    let mut s = 0;
    while s < l.len() {
        let e = (s + 512).min(l.len());
        chain.process(&mut l[s..e], &mut r[s..e]);
        max_gr = max_gr.max(params.gr_db.get());
        s = e;
    }
    let (l, r) = (&l[lat..], &r[lat..]);

    println!("вход:  пик {:.2} dBFS", in_peak);
    println!("выход: пик {:.2} dBFS (потолок {:.2})", peak_db(l, r), ceil);
    println!("макс. GR: {:.2} dB, подрезок клипом: {}", max_gr, chain.limiter.clamp_events());
    write_wav(&a[2], sr, l, r);
}
