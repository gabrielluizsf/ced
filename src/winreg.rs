//! O registro do Windows, só na parte do usuário.
#![cfg(windows)]
use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;

const HKCU: *mut c_void = 0x8000_0001u32 as i32 as isize as *mut c_void;
const REG_SZ: u32 = 1;
pub const REG_EXPAND_SZ: u32 = 2;
const REG_DWORD: u32 = 4;
const RRF_RT_REG_SZ: u32 = 2;
/// Texto com ou sem variáveis, do jeito que está gravado.
const RAW: u32 = 0x1000_0000 | 2 | 4;

#[link(name = "advapi32")]
extern "system" {
    fn RegSetKeyValueW(root: *mut c_void, key: *const u16, name: *const u16, kind: u32, data: *const c_void, size: u32) -> i32;
    fn RegGetValueW(root: *mut c_void, key: *const u16, name: *const u16, flags: u32, kind: *mut u32, data: *mut c_void, size: *mut u32) -> i32;
    fn RegDeleteTreeW(root: *mut c_void, key: *const u16) -> i32;
}

fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> { s.as_ref().encode_wide().chain(Some(0)).collect() }

fn put(key: &str, name: &str, kind: u32, data: &[u8]) -> Result<(), String> {
    let (k, n) = (wide(key), wide(name));
    // SAFETY: os textos terminam em zero e `data` vale durante a chamada, com o tamanho declarado.
    match unsafe { RegSetKeyValueW(HKCU, k.as_ptr(), n.as_ptr(), kind, data.as_ptr().cast(), data.len() as u32) } {
        0 => Ok(()),
        e => Err(format!("registry {name}: {}", std::io::Error::from_raw_os_error(e))),
    }
}
pub fn text(key: &str, name: &str, v: impl AsRef<std::ffi::OsStr>) -> Result<(), String> { put_text(key, name, REG_SZ, v) }
pub fn put_text(key: &str, name: &str, kind: u32, v: impl AsRef<std::ffi::OsStr>) -> Result<(), String> { put(key, name, kind, &wide(v).iter().flat_map(|c| c.to_le_bytes()).collect::<Vec<u8>>()) }
pub fn number(key: &str, name: &str, v: u32) -> Result<(), String> { put(key, name, REG_DWORD, &v.to_le_bytes()) }

pub fn read(key: &str, name: &str) -> Option<String> {
    let (k, n, mut buf) = (wide(key), wide(name), vec![0u16; 2048]);
    let mut size = (buf.len() * 2) as u32;
    // SAFETY: o sistema escreve no máximo `size` bytes em `buf`.
    if unsafe { RegGetValueW(HKCU, k.as_ptr(), n.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut size) } != 0 { return None; }
    buf.truncate(buf.iter().position(|c| *c == 0)?);
    String::from_utf16(&buf).ok()
}

/// O tipo e o texto gravados, sem trocar as variáveis, de qualquer tamanho. `None`: não existe.
pub fn raw(key: &str, name: &str) -> Result<Option<(u32, String)>, String> {
    let (k, n, mut buf) = (wide(key), wide(name), vec![0u16; 40_000]);
    let (mut size, mut kind) = ((buf.len() * 2) as u32, 0);
    // SAFETY: o sistema escreve no máximo `size` bytes em `buf`.
    match unsafe { RegGetValueW(HKCU, k.as_ptr(), n.as_ptr(), RAW, &mut kind, buf.as_mut_ptr().cast(), &mut size) } {
        0 => { buf.truncate(buf.iter().position(|c| *c == 0).unwrap_or(buf.len())); String::from_utf16(&buf).map(|s| Some((kind, s))).map_err(|e| e.to_string()) }
        2 => Ok(None),
        e => Err(format!("registry {name}: {}", std::io::Error::from_raw_os_error(e))),
    }
}

/// Apaga `key` e o que há dentro. Falso se não existia.
pub fn forget(key: &str) -> bool {
    let k = wide(key);
    // SAFETY: o texto termina em zero.
    unsafe { RegDeleteTreeW(HKCU, k.as_ptr()) == 0 }
}
