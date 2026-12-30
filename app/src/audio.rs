//! Слушаем "CABLE Input" (loopback), гоним через dsp::Chain, пишем на настоящее устройство вывода.
//! Пока приложение работает, "CABLE Input" стоит устройством по умолчанию, при выходе всё возвращается.
//!
//! Потоки cpal не Send, поэтому всё (и смена устройств) живёт в одном служебном потоке.

use crate::{system, win};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, SampleFormat, Stream};
use dsp::atomic::AtomicF32;
use dsp::chain::Chain;
use dsp::limiter::LimiterConfig;
use dsp::params::SharedParams;
use dsp::resample::Resampler;
use dsp::spectrum::Spectrum;
use ringbuf::{traits::*, HeapCons, HeapRb};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

pub const SPEC_BANDS: usize = 128;

pub enum Cmd {
    /// Пользователь выбрал устройство (id).
    Select(String),
    /// Ползунок в приложении двигает ползунок Windows.
    Volume(f32),
    Mute(bool),
    InstallCable,
    /// Вернуть устройство Windows и сообщить, что готово.
    Quit(Sender<()>),
}

#[derive(Serialize, Clone)]
struct DeviceDto {
    id: String,
    name: String,
}

#[derive(Serialize, Clone, Copy, PartialEq)]
struct VolumeDto {
    level: f32,
    muted: bool,
}

#[derive(Serialize, Clone, Default)]
struct StateDto {
    outputs: Vec<DeviceDto>,
    output: String,
    error: String,
    needs_cable: bool,
    /// Установщик VB-CABLE запущен: до перезагрузки кабель не трогаем.
    installing: bool,
    install_error: String,
}

#[derive(Serialize, Clone)]
struct Meters {
    spectrum: Vec<f32>,
    gr: f32,
}

struct Running {
    _input: Stream,
    _output: Stream,
    spec_cons: HeapCons<f32>,
    spectrum: Spectrum,
    scratch: Vec<f32>,
    bands: Vec<f32>,
    /// Взводится, если поток умер (например, выдернули наушники).
    failed: Arc<AtomicBool>,
    /// Ползунок Windows: пишет служебный поток, читает аудиопоток.
    gain: Arc<AtomicF32>,
    volume: Option<win::Volume>,
}

impl Running {
    fn sync_volume(&self) {
        if let Some(g) = self.volume.as_ref().and_then(|v| v.gain()) {
            self.gain.set(g);
        }
    }
}

impl Running {
    fn tick(&mut self, app: &AppHandle, params: &SharedParams) {
        loop {
            let n = self.spec_cons.pop_slice(&mut self.scratch);
            if n == 0 {
                break;
            }
            self.spectrum.push_mono(&self.scratch[..n]);
            if n < self.scratch.len() {
                break;
            }
        }
        self.spectrum.compute(&mut self.bands);
        let _ = app.emit("meters", Meters { spectrum: self.bands.clone(), gr: params.gr_db.get() });
    }
}

fn is_cable(name: &str) -> bool {
    let n = name.to_lowercase();
    n.contains("cable") && n.contains("vb-audio")
}

fn start(params: &Arc<SharedParams>, out_name: &str) -> Result<Running, String> {
    let host = cpal::default_host();

    let out_dev: Device = host
        .output_devices()
        .map_err(|e| e.to_string())?
        .find(|d| d.name().ok().as_deref() == Some(out_name))
        .ok_or_else(|| format!("device not found: {out_name}"))?;
    let out_cfg = out_dev.default_output_config().map_err(|e| e.to_string())?;
    if out_cfg.sample_format() != SampleFormat::F32 {
        return Err(format!("unsupported output format: {:?}", out_cfg.sample_format()));
    }
    let sr = out_cfg.sample_rate().0;
    let out_ch = out_cfg.channels() as usize;

    // Loopback: берём то, что играет на "CABLE Input". Устройство записи не открывается,
    // поэтому Windows не считает, что приложение использует микрофон.
    let in_dev = host
        .output_devices()
        .map_err(|e| e.to_string())?
        .find(|d| d.name().map(|n| is_cable(&n) && n.contains("CABLE Input")).unwrap_or(false))
        .ok_or_else(|| "CABLE Input is missing or disabled in Sound settings".to_string())?;
    // Для loopback нужен формат вывода; build_input_stream на устройстве вывода сам включает этот режим.
    let in_cfg = in_dev.default_output_config().map_err(|e| e.to_string())?;
    if in_cfg.sample_format() != SampleFormat::F32 {
        return Err(format!("unsupported cable format: {:?}", in_cfg.sample_format()));
    }
    let in_sr = in_cfg.sample_rate().0;
    let in_ch = in_cfg.channels() as usize;

    // Кольцо между входом и выходом: интерливный стерео f32, 0.5 с.
    let (mut prod, mut cons) = HeapRb::<f32>::new(sr as usize).split();
    let (mut spec_prod, spec_cons) = HeapRb::<f32>::new(16384).split();

    let failed = Arc::new(AtomicBool::new(false));
    let (in_failed, out_failed) = (failed.clone(), failed.clone());
    let mut resampler = (in_sr != sr).then(|| Resampler::new(in_sr, sr));

    let in_stream = in_dev
        .build_input_stream(
            &in_cfg.into(),
            {
                let mut buf: Vec<f32> = Vec::with_capacity(16384);
                move |data: &[f32], _: &cpal::InputCallbackInfo| {
                    buf.clear();
                    for fr in data.chunks_exact(in_ch) {
                        let pair = [fr[0], if in_ch > 1 { fr[1] } else { fr[0] }];
                        match resampler.as_mut() {
                            Some(r) => r.push(pair, &mut buf),
                            None => buf.extend_from_slice(&pair),
                        }
                    }
                    prod.push_slice(&buf);
                }
            },
            move |_| in_failed.store(true, Relaxed),
            None,
        )
        .map_err(|e| e.to_string())?;

    let mut chain = Chain::new(sr as f32, params.clone(), LimiterConfig::default());
    let prime = sr as usize * 2 * 30 / 1000; // 30 мс запаса перед стартом
    let max_fill = sr as usize * 2 / 10; // не копим больше 100 мс (дрейф часов)
    let mut primed = false;
    let gain = Arc::new(AtomicF32::new(0.0));
    let out_gain = gain.clone();
    let mut level = 0.0f32;
    let idle_params = params.clone();
    let mut stereo: Vec<f32> = vec![0.0; 16384];
    let mut mono: Vec<f32> = vec![0.0; 8192];

    let out_stream = out_dev
        .build_output_stream(
            &out_cfg.into(),
            move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                let frames = data.len() / out_ch;
                let need = frames * 2;
                if stereo.len() < need {
                    stereo.resize(need, 0.0);
                }
                if mono.len() < frames {
                    mono.resize(frames, 0.0);
                }
                let avail = cons.occupied_len();
                if !primed {
                    if avail < prime {
                        data.fill(0.0);
                        // Loopback молчит, когда ничего не играет: спектр и метр должны упасть сами.
                        spec_prod.push_slice(&[0.0; 512]);
                        idle_params.gr_db.set(0.0);
                        return;
                    }
                    primed = true;
                }
                if avail > max_fill + need {
                    cons.skip(avail - max_fill - need);
                }
                let got = cons.pop_slice(&mut stereo[..need]);
                if got < need {
                    stereo[got..need].fill(0.0);
                    primed = false;
                }
                chain.process_interleaved(&mut stereo[..need], 2);
                for f in 0..frames {
                    let (l, r) = (stereo[2 * f], stereo[2 * f + 1]);
                    mono[f] = 0.5 * (l + r);
                    // Плавно, чтобы при движении ползунка не щёлкало. Спектр от громкости не зависит.
                    level += (out_gain.get() - level) * 0.002;
                    for c in 0..out_ch {
                        data[f * out_ch + c] = match c {
                            0 if out_ch == 1 => mono[f] * level,
                            0 => l * level,
                            1 => r * level,
                            _ => 0.0,
                        };
                    }
                }
                spec_prod.push_slice(&mono[..frames]);
            },
            move |_| out_failed.store(true, Relaxed),
            None,
        )
        .map_err(|e| e.to_string())?;

    in_stream.play().map_err(|e| e.to_string())?;
    out_stream.play().map_err(|e| e.to_string())?;

    Ok(Running {
        _input: in_stream,
        _output: out_stream,
        spec_cons,
        spectrum: Spectrum::new(sr as f32, SPEC_BANDS, 20.0, 20000.0),
        scratch: vec![0.0; 4096],
        bands: vec![-100.0; SPEC_BANDS],
        failed,
        gain,
        volume: None,
    })
}

/// Здесь запоминается настоящее устройство: если приложение упадёт, при следующем запуске вернём его.
fn restore_path() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("eqlim").join("restore.txt")
}

fn read_saved() -> Option<String> {
    std::fs::read_to_string(restore_path()).ok().map(|s| s.trim().to_string())
}

fn write_saved(id: &str) -> std::io::Result<()> {
    let path = restore_path();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, id)
}

/// Снимает кабель с "по умолчанию" во всех ролях, где он стоит.
fn restore() {
    let list = win::outputs();
    let real = |id: &str| list.iter().any(|(i, n)| i == id && !is_cable(n));
    let target = read_saved()
        .filter(|id| real(id))
        .or_else(|| list.iter().find(|(_, n)| !is_cable(n)).map(|(i, _)| i.clone()));
    let Some(target) = target else { return };
    for role in win::ROLES {
        let on_cable = win::default_output(role).is_some_and(|d| list.iter().any(|(i, n)| *i == d && is_cable(n)));
        if on_cable {
            win::set_default_output(&target, role);
        }
    }
    let _ = std::fs::remove_file(restore_path());
}

struct Service {
    params: Arc<SharedParams>,
    running: Option<Running>,
    state: StateDto,
}

impl Service {
    /// Запустить обработку на выбранное или текущее устройство и переключить Windows на кабель.
    fn engage(&mut self, wanted: Option<String>) {
        self.running = None; // сначала закрыть старые потоки
        let list = win::outputs();
        self.state.outputs = list
            .iter()
            .filter(|(_, n)| !is_cable(n))
            .map(|(id, name)| DeviceDto { id: id.clone(), name: name.clone() })
            .collect();
        let cable = list.iter().find(|(_, n)| is_cable(n) && n.contains("CABLE Input"));
        self.state.needs_cable = cable.is_none() || self.state.installing;
        if self.state.installing {
            return;
        }
        let Some((cable_id, _)) = cable else {
            self.state.error = "VB-Cable not found".into();
            return;
        };

        // Порядок: выбор пользователя, текущее устройство Windows, сохранённое, первое попавшееся.
        let find = |id: Option<String>| id.and_then(|id| self.state.outputs.iter().find(|d| d.id == id).cloned());
        let target = find(wanted)
            .or_else(|| find(win::default_output(0)))
            .or_else(|| find(read_saved()))
            .or_else(|| self.state.outputs.first().cloned());
        let Some(target) = target else {
            self.state.error = "no output device".into();
            return;
        };

        let result = start(&self.params, &target.name).and_then(|running| {
            // Сначала запоминаем, куда вернуть, и только потом переключаем.
            write_saved(&target.id).map_err(|e| e.to_string())?;
            let ok = [0, 1].iter().all(|&role| win::set_default_output(cable_id, role));
            ok.then_some(running).ok_or_else(|| "Windows refused to switch the output device".to_string())
        });
        match result {
            Ok(mut r) => {
                r.volume = win::Volume::open(cable_id);
                // Если ползунок прочитать нельзя, играем на полной, а не молчим.
                r.gain.set(1.0);
                r.sync_volume();
                self.running = Some(r);
                self.state.output = target.id;
                self.state.error.clear();
            }
            Err(e) => {
                self.state.error = e;
                restore();
            }
        }
    }

    fn install_cable(&mut self) {
        // Установщик может сделать кабель устройством по умолчанию: запоминаем нынешнее заранее.
        let list = win::outputs();
        if let Some(id) = win::default_output(0).filter(|d| list.iter().any(|(i, n)| i == d && !is_cable(n))) {
            let _ = write_saved(&id);
        }
        match system::install_cable() {
            Ok(()) => {
                self.state.installing = true;
                self.state.install_error.clear();
            }
            Err(e) => self.state.install_error = e,
        }
    }

    fn volume(&self) -> Option<&win::Volume> {
        self.running.as_ref()?.volume.as_ref()
    }

    /// Раз в секунду: не сменил ли пользователь устройство и живы ли потоки.
    fn watch(&mut self) {
        let Some(running) = self.running.as_ref() else {
            self.engage(None);
            return;
        };
        let list = win::outputs();
        let current = win::default_output(0);
        let user_switched = current
            .as_ref()
            .is_some_and(|c| list.iter().any(|(i, n)| i == c && !is_cable(n)));
        let lost = running.failed.load(Relaxed) || !list.iter().any(|(i, _)| *i == self.state.output);
        if user_switched {
            self.engage(current);
        } else if lost {
            self.engage(None);
        }
    }
}

pub fn spawn(app: AppHandle, params: Arc<SharedParams>) -> Sender<Cmd> {
    let (tx, rx) = mpsc::channel::<Cmd>();
    thread::spawn(move || {
        let mut service = Service { params, running: None, state: StateDto::default() };
        service.engage(None);
        let mut checked = Instant::now();
        let mut sent: Option<VolumeDto> = None;
        loop {
            match rx.recv_timeout(Duration::from_millis(20)) {
                Ok(Cmd::Select(id)) => service.engage(Some(id)),
                Ok(Cmd::Volume(level)) => {
                    if let Some(v) = service.volume() {
                        v.set_position(level);
                        v.set_mute(false);
                    }
                }
                Ok(Cmd::Mute(muted)) => {
                    if let Some(v) = service.volume() {
                        v.set_mute(muted);
                    }
                }
                Ok(Cmd::InstallCable) => service.install_cable(),
                Ok(Cmd::Quit(done)) => {
                    service.running = None;
                    restore();
                    let _ = done.send(());
                    break;
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            if checked.elapsed() >= Duration::from_secs(1) {
                checked = Instant::now();
                service.watch();
                // Шлём постоянно: окно могло подписаться позже запуска.
                let _ = app.emit("state", service.state.clone());
                sent = None; // повторить и громкость
            }
            let now = service.volume().and_then(|v| v.read()).map(|(level, muted)| VolumeDto { level, muted });
            if now != sent {
                if let Some(v) = now {
                    let _ = app.emit("volume", v);
                }
                sent = now;
            }
            if let Some(r) = service.running.as_mut() {
                r.sync_volume();
                r.tick(&app, &service.params);
            }
        }
    });
    tx
}
