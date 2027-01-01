//! O Ced na lista "Aplicativos instalados" do Windows, com o botão Desinstalar. Só na conta do usuário: sem administrador.
#![cfg(windows)]
use crate::winreg::{number, read, text};
use std::path::Path;

pub const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Ced";
pub fn register(key: &str, exe: &Path, ico: &Path) -> Result<(), String> {
    // entre aspas: um caminho com espaços não pode virar outro programa
    let remove = format!("\"{}\" --uninstall", exe.display());
    text(key, "DisplayName", "Ced")?;
    text(key, "DisplayVersion", env!("CARGO_PKG_VERSION"))?;
    text(key, "Publisher", env!("CARGO_PKG_AUTHORS"))?;
    text(key, "DisplayIcon", ico)?;
    text(key, "InstallLocation", exe.parent().unwrap_or(exe))?;
    text(key, "UninstallString", &remove)?;
    text(key, "QuietUninstallString", &remove)?;
    number(key, "EstimatedSize", std::fs::metadata(exe).map_or(0, |m| (m.len() / 1024) as u32))?;
    number(key, "NoModify", 1)?;
    number(key, "NoRepair", 1)
}

/// O Ced aberto é o instalado, e a lista ainda não o conhece nesta versão.
pub fn outdated(key: &str, running: &Path, exe: &Path) -> bool {
    let same = matches!((std::fs::canonicalize(running), std::fs::canonicalize(exe)), (Ok(a), Ok(b)) if a == b);
    same && read(key, "DisplayVersion").as_deref() != Some(env!("CARGO_PKG_VERSION"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::winreg::forget;

    #[test]
    fn the_program_is_listed_kept_up_to_date_and_forgotten() {
        let key = format!(r"Software\ced-test-apps-{}", std::process::id());
        let d = std::env::temp_dir().join(format!("ced apps {}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (exe, ico) = (d.join("ced.exe"), d.join("ced.ico"));
        std::fs::write(&exe, vec![0; 4096]).unwrap();
        register(&key, &exe, &ico).unwrap();
        let get = |n: &str| read(&key, n).unwrap_or_default();
        assert_eq!((get("DisplayName"), get("DisplayVersion")), ("Ced".into(), env!("CARGO_PKG_VERSION").into()));
        assert_eq!(get("UninstallString"), format!("\"{}\" --uninstall", exe.display()));
        text(&key, "DisplayVersion", "0.0.1").unwrap();
        assert!(outdated(&key, &exe, &exe));
        assert!(!outdated(&key, &std::env::current_exe().unwrap(), &exe), "um Ced que não é o instalado não mexe na lista");
        register(&key, &exe, &ico).unwrap();
        assert!(!outdated(&key, &exe, &exe));
        assert!(forget(&key) && read(&key, "DisplayName").is_none() && !forget(&key));
        std::fs::remove_dir_all(d).unwrap();
    }
}
