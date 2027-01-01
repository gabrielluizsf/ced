//! "Abrir no Ced" no botão direito do Windows: arquivos, pastas, discos e o fundo de uma pasta aberta.
#![cfg(windows)]
use crate::winreg::{self, text};
use std::path::Path;

pub const CLASSES: &str = r"Software\Classes";
/// Onde clicar, e como o Windows passa o caminho.
const PLACES: [(&str, &str); 4] = [(r"*\shell\Ced", "%1"), (r"Directory\shell\Ced", "%1"), (r"Directory\Background\shell\Ced", "%V"), (r"Drive\shell\Ced", "%1")];

#[link(name = "kernel32")]
extern "system" { fn GetUserDefaultUILanguage() -> u16; }

/// Português só no Windows em português do Brasil; em inglês em qualquer outro.
fn label(language: u16) -> &'static str { if language == 0x0416 { "Abrir no Ced" } else { "Open in Ced" } }

pub fn register(classes: &str, exe: &Path, ico: &Path) -> Result<(), String> {
    // SAFETY: só lê uma preferência do sistema.
    let label = label(unsafe { GetUserDefaultUILanguage() });
    for (place, path) in PLACES {
        let key = format!(r"{classes}\{place}");
        text(&key, "", label)?;
        text(&key, "Icon", ico)?;
        // um Ced por vez: com vários itens marcados abriria uma janela para cada um
        text(&key, "MultiSelectModel", "Single")?;
        text(&format!(r"{key}\command"), "", format!("\"{}\" \"{path}\"", exe.display()))?;
    }
    Ok(())
}

/// Tira só o que é do Ced.
pub fn forget(classes: &str) -> bool { PLACES.iter().filter(|(p, _)| winreg::forget(&format!(r"{classes}\{p}"))).count() > 0 }

/// O Windows manda a raiz de um disco como `"C:\"`, e a barra antes das aspas as transforma em letra: chega `C:"`.
pub fn argument(a: String) -> String { match a.strip_suffix('"') { Some(s) => format!("{s}\\"), None => a } }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_folders_and_drives_open_in_ced() {
        let classes = format!(r"Software\ced-test-menu-{}", std::process::id());
        register(&classes, Path::new(r"C:\a b\ced.exe"), Path::new(r"C:\a b\ced.ico")).unwrap();
        for (place, path) in PLACES {
            let key = format!(r"{classes}\{place}");
            assert!(winreg::read(&key, "").unwrap().ends_with("Ced"));
            assert_eq!(winreg::read(&format!(r"{key}\command"), "").unwrap(), format!("\"C:\\a b\\ced.exe\" \"{path}\""));
        }
        // o que é de outros programas fica
        text(&format!(r"{classes}\*\shell\Outro"), "", "x").unwrap();
        assert!(forget(&classes) && !forget(&classes));
        assert_eq!(winreg::read(&format!(r"{classes}\*\shell\Outro"), "").as_deref(), Some("x"));
        winreg::forget(&classes);
    }

    #[test]
    fn the_menu_speaks_the_language_of_windows() {
        assert_eq!([0x0416, 0x0816, 0x0409, 0x0C0A].map(label), ["Abrir no Ced", "Open in Ced", "Open in Ced", "Open in Ced"]);
    }

    #[test]
    fn the_root_of_a_drive_arrives_whole() {
        assert_eq!(argument("C:\"".into()), "C:\\");
        assert_eq!(argument(r"C:\a b\c.txt".into()), r"C:\a b\c.txt");
    }
}
