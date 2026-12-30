#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod system;
mod win;

use audio::Cmd;
use dsp::biquad::FilterType;
use dsp::eq::{BandParams, MAX_BANDS};
use dsp::params::SharedParams;
use serde::Deserialize;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::Sender;
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;
use tauri::menu::{CheckMenuItem, Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, RunEvent, State, WindowEvent, Wry};

struct AppState {
    params: Arc<SharedParams>,
    tx: Mutex<Sender<Cmd>>,
}

#[derive(Deserialize)]
struct BandDto {
    #[serde(rename = "type")]
    kind: String,
    freq: f32,
    gain: f32,
    q: f32,
    on: bool,
}

#[derive(Deserialize)]
struct LimDto {
    threshold: f32,
    ceiling: f32,
    release: f32,
    auto: bool,
}

#[tauri::command]
fn set_bands(state: State<'_, AppState>, bands: Vec<BandDto>) {
    // Слоты после присланных полос выключаем, иначе удалённые продолжали бы звучать.
    for i in bands.len()..MAX_BANDS {
        let mut off = state.params.band(i);
        off.enabled = false;
        state.params.set_band(i, &off);
    }
    for (i, b) in bands.iter().enumerate().take(MAX_BANDS) {
        let kind = match b.kind.as_str() {
            "lowshelf" => FilterType::LowShelf,
            "highshelf" => FilterType::HighShelf,
            _ => FilterType::Peaking,
        };
        state.params.set_band(i, &BandParams { kind, freq: b.freq, gain_db: b.gain, q: b.q, enabled: b.on });
    }
}

#[tauri::command]
fn set_limiter(state: State<'_, AppState>, lim: LimDto) {
    let p = &state.params;
    p.threshold_db.set(lim.threshold);
    p.ceiling_db.set(lim.ceiling);
    p.release_ms.set(lim.release);
    p.auto_release.store(lim.auto, Relaxed);
}

#[tauri::command]
fn set_bypass(state: State<'_, AppState>, bypass: bool) {
    state.params.bypass.store(bypass, Relaxed);
}

#[tauri::command]
fn set_output(state: State<'_, AppState>, id: String) {
    let _ = state.tx.lock().unwrap().send(Cmd::Select(id));
}

#[tauri::command]
fn set_volume(state: State<'_, AppState>, level: f32) {
    let _ = state.tx.lock().unwrap().send(Cmd::Volume(level));
}

#[tauri::command]
fn set_mute(state: State<'_, AppState>, muted: bool) {
    let _ = state.tx.lock().unwrap().send(Cmd::Mute(muted));
}

/// Галочка в меню трея: её нужно обновлять, когда выбор сделан в окне.
struct AutostartItem(CheckMenuItem<Wry>);

#[tauri::command]
fn install_cable(state: State<'_, AppState>) {
    let _ = state.tx.lock().unwrap().send(Cmd::InstallCable);
}

#[tauri::command]
fn should_ask_autostart() -> bool {
    system::should_ask_autostart()
}

#[tauri::command]
fn set_autostart(app: AppHandle, enabled: bool) -> Result<(), String> {
    apply_autostart(&app, enabled)
}

fn apply_autostart(app: &AppHandle, enabled: bool) -> Result<(), String> {
    system::remember_asked();
    let result = system::set_autostart(enabled);
    let _ = app.state::<AutostartItem>().0.set_checked(system::autostart_enabled());
    result
}

#[tauri::command]
fn open_cable_site() {
    let _ = std::process::Command::new("explorer").arg("https://vb-audio.com/Cable/").spawn();
}

fn show_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn main() {
    let params = Arc::new(SharedParams::new());
    tauri::Builder::default()
        // Два экземпляра дрались бы за устройство: второй запуск только показывает окно.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if !args.iter().any(|a| a == system::TRAY_ARG) {
                show_window(app);
            }
        }))
        .setup(move |app| {
            let tx = audio::spawn(app.handle().clone(), params.clone());
            app.manage(AppState { params, tx: Mutex::new(tx) });

            let open = MenuItem::with_id(app, "open", "Open", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            // Если exe переместили, обновляем путь в автозапуске.
            if system::autostart_enabled() {
                let _ = system::set_autostart(true);
            }
            let autostart = CheckMenuItem::with_id(app, "autostart", "Start with Windows", true, system::autostart_enabled(), None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &autostart, &quit])?;
            app.manage(AutostartItem(autostart));
            let mut tray = TrayIconBuilder::new()
                .tooltip("eqlim")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, e| match e.id.as_ref() {
                    "open" => show_window(app),
                    "autostart" => {
                        // Windows уже переключила галочку: применяем новое значение.
                        if let Ok(checked) = app.state::<AutostartItem>().0.is_checked() {
                            let _ = apply_autostart(app, checked);
                        }
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, e| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                        show_window(tray.app_handle());
                    }
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;
            // Окно создаётся скрытым: при запуске вместе с Windows остаёмся только в трее.
            if !std::env::args().any(|a| a == system::TRAY_ARG) {
                show_window(app.handle());
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![set_bands, set_limiter, set_bypass, set_output, set_volume, set_mute, open_cable_site, install_cable, should_ask_autostart, set_autostart])
        .build(tauri::generate_context!())
        .expect("error while running tauri application")
        .run(|app, event| {
            if let RunEvent::Exit = event {
                let (done_tx, done_rx) = mpsc::channel();
                let sent = app.state::<AppState>().tx.lock().unwrap().send(Cmd::Quit(done_tx));
                if sent.is_ok() {
                    let _ = done_rx.recv_timeout(Duration::from_secs(3));
                }
            }
        });
}
