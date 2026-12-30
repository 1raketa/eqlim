//! Установка VB-CABLE и автозапуск вместе с Windows.

use std::ffi::c_void;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::ptr::{null, null_mut};

/// Официальный пакет VB-CABLE (VB-Audio, www.vb-cable.com), вложен без изменений.
/// Это donationware отдельного автора, на него не распространяется лицензия eqlim.
const CABLE_PACK: &[u8] = include_bytes!("../vendor/VBCABLE_Driver_Pack46.zip");

const HKCU: isize = 0x8000_0001u32 as i32 as isize;
const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const VALUE: &str = "eqlim";
pub const TRAY_ARG: &str = "--tray";

#[link(name = "shell32")]
extern "system" {
    fn ShellExecuteW(hwnd: *mut c_void, verb: *const u16, file: *const u16, args: *const u16, dir: *const u16, show: i32) -> isize;
}

#[link(name = "advapi32")]
extern "system" {
    fn RegGetValueW(key: isize, sub: *const u16, name: *const u16, flags: u32, kind: *mut u32, data: *mut c_void, size: *mut u32) -> i32;
    fn RegSetKeyValueW(key: isize, sub: *const u16, name: *const u16, kind: u32, data: *const c_void, size: u32) -> i32;
    fn RegDeleteKeyValueW(key: isize, sub: *const u16, name: *const u16) -> i32;
}

fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    s.as_ref().encode_wide().chain([0]).collect()
}

/// Распаковывает пакет во временную папку и запускает официальный установщик с запросом прав.
pub fn install_cable() -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!("eqlim-vbcable-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let zip = dir.join("vbcable.zip");
    std::fs::write(&zip, CABLE_PACK).map_err(|e| e.to_string())?;

    // tar.exe есть в Windows 10/11 и умеет zip. Полный путь, чтобы не запустить чужой из PATH.
    let system = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    let ok = std::process::Command::new(PathBuf::from(system).join("System32\\tar.exe"))
        .arg("-xf")
        .arg(&zip)
        .arg("-C")
        .arg(&dir)
        .creation_flags(0x0800_0000) // без консольного окна
        .status()
        .map_err(|e| e.to_string())?
        .success();
    if !ok {
        return Err("could not unpack the VB-CABLE package".into());
    }

    let (verb, file, folder) = (wide("runas"), wide(dir.join("VBCABLE_Setup_x64.exe")), wide(&dir));
    let code = unsafe { ShellExecuteW(null_mut(), verb.as_ptr(), file.as_ptr(), null(), folder.as_ptr(), 1) };
    if code > 32 {
        Ok(())
    } else {
        Err("the VB-CABLE setup was not started (administrator rights are required)".into())
    }
}

pub fn autostart_enabled() -> bool {
    let (key, name) = (wide(RUN_KEY), wide(VALUE));
    // 2 = RRF_RT_REG_SZ
    unsafe { RegGetValueW(HKCU, key.as_ptr(), name.as_ptr(), 2, null_mut(), null_mut(), null_mut()) == 0 }
}

pub fn set_autostart(on: bool) -> Result<(), String> {
    let (key, name) = (wide(RUN_KEY), wide(VALUE));
    let status = if on {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let data = wide(format!("\"{}\" {TRAY_ARG}", exe.display()));
        // 1 = REG_SZ, размер в байтах вместе с нулём
        unsafe { RegSetKeyValueW(HKCU, key.as_ptr(), name.as_ptr(), 1, data.as_ptr().cast(), (data.len() * 2) as u32) }
    } else {
        match unsafe { RegDeleteKeyValueW(HKCU, key.as_ptr(), name.as_ptr()) } {
            2 => 0, // значения и так нет
            s => s,
        }
    };
    (status == 0).then_some(()).ok_or_else(|| format!("registry error {status}"))
}

fn asked_path() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("eqlim").join("autostart-asked")
}

/// Спрашиваем про автозапуск только один раз.
pub fn should_ask_autostart() -> bool {
    !autostart_enabled() && !asked_path().exists()
}

pub fn remember_asked() {
    let path = asked_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, "");
}
