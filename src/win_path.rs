//! O comando `ced` em qualquer terminal: a pasta do programa no PATH do usuário, sem mexer no que já está lá.
#![cfg(windows)]
use crate::winreg;
use std::path::Path;

pub const KEY: &str = "Environment";
const NAME: &str = "Path";

#[link(name = "user32")]
extern "system" { fn SendMessageTimeoutW(h: isize, m: u32, w: usize, l: *const u16, flags: u32, wait: u32, out: *mut usize) -> isize; }

fn is(entry: &str, dir: &str) -> bool { entry.trim().trim_matches('"').trim_end_matches('\\').eq_ignore_ascii_case(dir.trim_end_matches('\\')) }

/// `None`: já estava.
fn with(path: &str, dir: &str) -> Option<String> {
    if path.split(';').any(|e| is(e, dir)) { return None; }
    let sep = if path.is_empty() || path.ends_with(';') { "" } else { ";" };
    Some(format!("{path}{sep}{dir}"))
}

/// `None`: não estava.
fn without(path: &str, dir: &str) -> Option<String> {
    path.split(';').any(|e| is(e, dir)).then(|| path.split(';').filter(|e| !is(e, dir)).collect::<Vec<_>>().join(";"))
}

/// Os programas abertos a partir de agora recebem o PATH novo.
fn announce(key: &str) {
    if key != KEY { return; }
    let text: Vec<u16> = "Environment\0".encode_utf16().collect();
    // SAFETY: `text` termina em zero e vale durante a chamada, que espera no máximo 2 s por janela travada.
    unsafe { SendMessageTimeoutW(0xFFFF, 0x001A, 0, text.as_ptr(), 2, 2000, std::ptr::null_mut()) };
}

fn change(key: &str, new: impl Fn(&str) -> Option<String>) -> Result<bool, String> {
    // se não deu para ler, não grava: apagaria o PATH do usuário
    let (kind, old) = winreg::raw(key, NAME)?.unwrap_or((winreg::REG_EXPAND_SZ, String::new()));
    let Some(new) = new(&old) else { return Ok(false) };
    winreg::put_text(key, NAME, kind, new)?;
    announce(key);
    Ok(true)
}

pub fn add(key: &str, dir: &Path) -> Result<bool, String> {
    let dir = dir.to_string_lossy();
    if dir.contains(';') { return Err("PATH: the folder name has «;»".into()); }
    change(key, |p| with(p, &dir))
}
pub fn remove(key: &str, dir: &Path) -> Result<bool, String> { let dir = dir.to_string_lossy(); change(key, |p| without(p, &dir)) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rest_of_the_path_never_changes() {
        let key = format!(r"Software\ced-test-path-{}", std::process::id());
        let dir = Path::new(r"C:\Users\Zé\Programs\Ced");
        // mais longo que os 1024 em que o `setx` corta, com variável e item vazio
        let old = format!(r"%USERPROFILE%\bin;;C:\x y;{}", r"C:\pasta;".repeat(400));
        winreg::put_text(&key, NAME, winreg::REG_EXPAND_SZ, &old).unwrap();
        let now = || winreg::raw(&key, NAME).unwrap().unwrap();
        assert!(add(&key, dir).unwrap());
        assert_eq!(now(), (winreg::REG_EXPAND_SZ, format!("{old}{}", dir.display())), "as variáveis continuam valendo");
        assert!(!add(&key, dir).unwrap(), "uma vez só");
        assert!(remove(&key, dir).unwrap() && !remove(&key, dir).unwrap());
        assert_eq!(now().1.trim_end_matches(';'), old.trim_end_matches(';'));
        winreg::forget(&key);
        assert!(add(&key, dir).unwrap(), "quem não tinha PATH próprio");
        assert_eq!(now().1, dir.to_string_lossy());
        winreg::forget(&key);
    }

    #[test]
    fn the_folder_is_recognized_however_it_was_written() {
        for p in [r"c:\ced\", r#""C:\Ced""#, r"C:\CED"] { assert_eq!(with(&format!("a;{p}"), r"C:\Ced"), None, "{p}"); }
        assert_eq!(with(r"C:\Ced2", r"C:\Ced").as_deref(), Some(r"C:\Ced2;C:\Ced"));
    }
}
