//! Список устройств вывода и смена устройства по умолчанию в Windows.
//! Для смены есть только недокументированный COM-интерфейс IPolicyConfig.

use std::ffi::c_void;
use std::ptr::{null, null_mut};

type Obj = *mut c_void;
type Hr = i32;

#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);

#[repr(C)]
struct PropertyKey(Guid, u32);

/// PROPVARIANT на x64: тип, резерв и 16 байт данных.
#[repr(C)]
struct PropVariant {
    vt: u16,
    reserved: [u16; 3],
    ptr: *const u16,
    extra: usize,
}

#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(reserved: *const c_void, flags: u32) -> Hr;
    fn CoCreateInstance(clsid: *const Guid, outer: Obj, ctx: u32, iid: *const Guid, out: *mut Obj) -> Hr;
    fn CoTaskMemFree(p: *const c_void);
    fn PropVariantClear(v: *mut PropVariant) -> Hr;
}

const CLSID_ENUMERATOR: Guid = Guid(0xBCDE0395, 0xE52F, 0x467C, [0x8E, 0x3D, 0xC4, 0x57, 0x92, 0x91, 0x69, 0x2E]);
const IID_ENUMERATOR: Guid = Guid(0xA95664D2, 0x9614, 0x4F35, [0xA7, 0x46, 0xDE, 0x8D, 0xB6, 0x36, 0x17, 0xE6]);
const CLSID_POLICY: Guid = Guid(0x870AF99C, 0x171D, 0x4F9E, [0xAF, 0x0D, 0xE6, 0x3D, 0xF4, 0x0C, 0x2B, 0xC9]);
const IID_POLICY: Guid = Guid(0xF8679F50, 0x850A, 0x41CF, [0x9C, 0x72, 0x43, 0x0F, 0x29, 0x02, 0x90, 0xC8]);
const FRIENDLY_NAME: PropertyKey =
    PropertyKey(Guid(0xA45C254E, 0xDF1C, 0x4EFD, [0x80, 0x20, 0x67, 0xD1, 0x46, 0xA8, 0x50, 0xE0]), 14);

const IID_VOLUME: Guid = Guid(0x5CDF2C82, 0x841E, 0x4546, [0x97, 0x22, 0x0C, 0xF7, 0x40, 0x78, 0x22, 0x9A]);

/// Роли устройства по умолчанию: console, multimedia, communications.
pub const ROLES: [u32; 3] = [0, 1, 2];

struct Com(Obj);

impl Com {
    /// Указатель на метод с номером `i` в таблице виртуальных функций.
    unsafe fn method(&self, i: usize) -> *const c_void {
        *(*(self.0 as *const *const *const c_void)).add(i)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let release: unsafe extern "system" fn(Obj) -> u32 = std::mem::transmute(self.method(2));
                release(self.0);
            }
        }
    }
}

unsafe fn create(clsid: &Guid, iid: &Guid) -> Option<Com> {
    // Повторная инициализация безвредна.
    CoInitializeEx(null(), 0);
    let mut out = null_mut();
    let hr = CoCreateInstance(clsid, null_mut(), 23, iid, &mut out);
    (hr >= 0 && !out.is_null()).then(|| Com(out))
}

unsafe fn wide_len(p: *const u16) -> usize {
    let mut n = 0;
    while *p.add(n) != 0 {
        n += 1;
    }
    n
}

unsafe fn device_id(device: &Com) -> Option<String> {
    let get_id: unsafe extern "system" fn(Obj, *mut *const u16) -> Hr = std::mem::transmute(device.method(5));
    let mut p = null();
    if get_id(device.0, &mut p) < 0 || p.is_null() {
        return None;
    }
    let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, wide_len(p)));
    CoTaskMemFree(p as *const c_void);
    Some(s)
}

unsafe fn device_name(device: &Com) -> Option<String> {
    let open: unsafe extern "system" fn(Obj, u32, *mut Obj) -> Hr = std::mem::transmute(device.method(4));
    let mut store = null_mut();
    if open(device.0, 0, &mut store) < 0 || store.is_null() {
        return None;
    }
    let store = Com(store);
    let get: unsafe extern "system" fn(Obj, *const PropertyKey, *mut PropVariant) -> Hr =
        std::mem::transmute(store.method(5));
    let mut v = PropVariant { vt: 0, reserved: [0; 3], ptr: null(), extra: 0 };
    if get(store.0, &FRIENDLY_NAME, &mut v) < 0 {
        return None;
    }
    // 31 = VT_LPWSTR
    let name = (v.vt == 31 && !v.ptr.is_null())
        .then(|| String::from_utf16_lossy(std::slice::from_raw_parts(v.ptr, wide_len(v.ptr))));
    PropVariantClear(&mut v);
    name
}

/// Активные устройства вывода: (id, имя).
pub fn outputs() -> Vec<(String, String)> {
    unsafe {
        let Some(en) = create(&CLSID_ENUMERATOR, &IID_ENUMERATOR) else { return Vec::new() };
        let list: unsafe extern "system" fn(Obj, i32, u32, *mut Obj) -> Hr = std::mem::transmute(en.method(3));
        let mut col = null_mut();
        if list(en.0, 0, 1, &mut col) < 0 || col.is_null() {
            return Vec::new();
        }
        let col = Com(col);
        let count: unsafe extern "system" fn(Obj, *mut u32) -> Hr = std::mem::transmute(col.method(3));
        let item: unsafe extern "system" fn(Obj, u32, *mut Obj) -> Hr = std::mem::transmute(col.method(4));
        let mut n = 0;
        if count(col.0, &mut n) < 0 {
            return Vec::new();
        }
        (0..n)
            .filter_map(|i| {
                let mut d = null_mut();
                if item(col.0, i, &mut d) < 0 || d.is_null() {
                    return None;
                }
                let d = Com(d);
                Some((device_id(&d)?, device_name(&d)?))
            })
            .collect()
    }
}

pub fn default_output(role: u32) -> Option<String> {
    unsafe {
        let en = create(&CLSID_ENUMERATOR, &IID_ENUMERATOR)?;
        let get: unsafe extern "system" fn(Obj, i32, u32, *mut Obj) -> Hr = std::mem::transmute(en.method(4));
        let mut d = null_mut();
        if get(en.0, 0, role, &mut d) < 0 || d.is_null() {
            return None;
        }
        device_id(&Com(d))
    }
}

/// Ползунок громкости устройства (IAudioEndpointVolume).
pub struct Volume(Com);

impl Volume {
    pub fn open(id: &str) -> Option<Self> {
        let wide: Vec<u16> = id.encode_utf16().chain([0]).collect();
        unsafe {
            let en = create(&CLSID_ENUMERATOR, &IID_ENUMERATOR)?;
            let get: unsafe extern "system" fn(Obj, *const u16, *mut Obj) -> Hr = std::mem::transmute(en.method(5));
            let mut d = null_mut();
            if get(en.0, wide.as_ptr(), &mut d) < 0 || d.is_null() {
                return None;
            }
            let device = Com(d);
            let activate: unsafe extern "system" fn(Obj, *const Guid, u32, *const c_void, *mut Obj) -> Hr =
                std::mem::transmute(device.method(3));
            let mut v = null_mut();
            if activate(device.0, &IID_VOLUME, 23, null(), &mut v) < 0 || v.is_null() {
                return None;
            }
            Some(Self(Com(v)))
        }
    }

    /// Положение ползунка (0..1) и выключен ли звук.
    pub fn read(&self) -> Option<(f32, bool)> {
        unsafe {
            let scalar: unsafe extern "system" fn(Obj, *mut f32) -> Hr = std::mem::transmute(self.0.method(9));
            let mute: unsafe extern "system" fn(Obj, *mut i32) -> Hr = std::mem::transmute(self.0.method(15));
            let (mut pos, mut muted) = (0.0f32, 0i32);
            if scalar(self.0 .0, &mut pos) < 0 || mute(self.0 .0, &mut muted) < 0 {
                return None;
            }
            Some((pos, muted != 0))
        }
    }

    pub fn set_position(&self, pos: f32) {
        unsafe {
            let set: unsafe extern "system" fn(Obj, f32, *const Guid) -> Hr = std::mem::transmute(self.0.method(7));
            set(self.0 .0, pos.clamp(0.0, 1.0), null());
        }
    }

    pub fn set_mute(&self, muted: bool) {
        unsafe {
            let set: unsafe extern "system" fn(Obj, i32, *const Guid) -> Hr = std::mem::transmute(self.0.method(14));
            set(self.0 .0, muted as i32, null());
        }
    }

    /// Во сколько раз умножать сигнал: положение ползунка и кнопка выключения звука.
    pub fn gain(&self) -> Option<f32> {
        unsafe {
            let level: unsafe extern "system" fn(Obj, *mut f32) -> Hr = std::mem::transmute(self.0.method(8));
            let scalar: unsafe extern "system" fn(Obj, *mut f32) -> Hr = std::mem::transmute(self.0.method(9));
            let mute: unsafe extern "system" fn(Obj, *mut i32) -> Hr = std::mem::transmute(self.0.method(15));
            let (mut db, mut pos, mut muted) = (0.0f32, 0.0f32, 0i32);
            if level(self.0 .0, &mut db) < 0 || scalar(self.0 .0, &mut pos) < 0 || mute(self.0 .0, &mut muted) < 0 {
                return None;
            }
            if muted != 0 || pos <= 0.0 {
                return Some(0.0);
            }
            Some(10f32.powf(db.min(0.0) / 20.0))
        }
    }
}

pub fn set_default_output(id: &str, role: u32) -> bool {
    let wide: Vec<u16> = id.encode_utf16().chain([0]).collect();
    unsafe {
        let Some(policy) = create(&CLSID_POLICY, &IID_POLICY) else { return false };
        // SetDefaultEndpoint: 14-й метод таблицы.
        let set: unsafe extern "system" fn(Obj, *const u16, u32) -> Hr = std::mem::transmute(policy.method(13));
        set(policy.0, wide.as_ptr(), role) >= 0
    }
}
