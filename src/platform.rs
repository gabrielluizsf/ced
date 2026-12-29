//! Diferenças entre Linux/macOS e Windows concentradas num lugar só.
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Evita abrir uma janela de console para processos auxiliares no Windows.
#[cfg(windows)]
pub fn quiet(cmd: &mut Command) -> &mut Command {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(0x0800_0000) // CREATE_NO_WINDOW
}
#[cfg(not(windows))]
pub fn quiet(cmd: &mut Command) -> &mut Command { cmd }

pub fn home_dir() -> PathBuf {
    let v = if cfg!(windows) { std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) } else { std::env::var_os("HOME") };
    v.filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."))
}

/// Pasta de configuração do usuário: $XDG_CONFIG_HOME ou ~/.config (Linux), %APPDATA% (Windows).
pub fn config_dir() -> PathBuf {
    if cfg!(windows) {
        if let Some(a) = std::env::var_os("APPDATA").filter(|v| !v.is_empty()) { return PathBuf::from(a); }
        return home_dir().join("AppData").join("Roaming");
    }
    if let Some(x) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) { return PathBuf::from(x); }
    home_dir().join(".config")
}

/// Último componente do caminho (funciona com `/` e `\`).
pub fn file_name(path: &str) -> String {
    Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string())
}

/// Pasta que contém o caminho.
pub fn dir_name(path: &str) -> String {
    match Path::new(path).parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_string_lossy().into_owned(),
        _ => ".".to_string(),
    }
}

/// Caminho com `/` como separador (para exibir e comparar de forma estável entre sistemas).
pub fn slashed(p: &Path) -> String { p.to_string_lossy().replace('\\', "/") }

/// `path` está dentro de `root` (ou é o próprio)? Compara por componentes, então "/p/sitezz" não está em "/p/site".
pub fn is_within(path: &str, root: &str) -> bool { Path::new(path).starts_with(root) }

/// Caminho relativo a `root`, sempre com `/`.
pub fn rel_to(path: &str, root: &str) -> String {
    Path::new(path).strip_prefix(root).map(slashed).unwrap_or_else(|_| slashed(Path::new(path)))
}

/// Abre um arquivo ou URL no programa padrão do sistema.
pub fn open_external(target: &str) {
    let mut c;
    if cfg!(windows) {
        c = Command::new("rundll32");
        c.arg("url.dll,FileProtocolHandler").arg(target);
    } else if cfg!(target_os = "macos") {
        c = Command::new("open");
        c.arg(target);
    } else {
        c = Command::new("xdg-open");
        c.arg(target);
    }
    quiet(&mut c).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let _ = c.spawn();
}

/// Garante ~/.local/bin (no Windows, %LOCALAPPDATA%\ced\bin) no PATH (LSPs instalados sem sudo; o menu do desktop nem sempre o inclui).
pub fn ensure_local_bin_in_path() {
    let lb = if cfg!(windows) {
        let Some(l) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) else { return };
        PathBuf::from(l).join("ced").join("bin")
    } else { home_dir().join(".local").join("bin") };
    let cur = std::env::var_os("PATH").unwrap_or_default();
    let mut parts: Vec<PathBuf> = std::env::split_paths(&cur).collect();
    if parts.iter().any(|p| p == &lb) { return; }
    parts.push(lb);
    if let Ok(np) = std::env::join_paths(parts) { std::env::set_var("PATH", np); }
}

/// Programa/args do shell do terminal. `None` = padrão do sistema ($SHELL no Unix).
/// No Windows o padrão é o cmd.exe (os comandos de Run/Test são gerados para ele); `CED_SHELL` troca.
pub fn terminal_shell() -> Option<(String, Vec<String>)> {
    shell_from(std::env::var("CED_SHELL").ok().as_deref(), cfg!(windows))
}

/// Pura (sem tocar no ambiente): o que `CED_SHELL` pede, ou o padrão da plataforma.
pub fn shell_from(ced_shell: Option<&str>, windows: bool) -> Option<(String, Vec<String>)> {
    if let Some(s) = ced_shell.filter(|s| !s.trim().is_empty()) {
        let mut it = s.split_whitespace().map(str::to_string);
        let prog = it.next()?;
        return Some((prog, it.collect()));
    }
    if windows { Some(("cmd.exe".to_string(), vec![])) } else { None }
}

/// O programa existe no PATH?
#[allow(dead_code)]
pub fn which(prog: &str) -> bool {
    let Some(paths) = std::env::var_os("PATH") else { return false };
    let exts: Vec<String> = if cfg!(windows) {
        std::env::var("PATHEXT").unwrap_or(".COM;.EXE;.BAT;.CMD".into()).split(';').map(|s| s.to_lowercase()).collect()
    } else { vec![String::new()] };
    for dir in std::env::split_paths(&paths) {
        for e in &exts {
            let p = dir.join(format!("{prog}{e}"));
            if p.is_file() { return true; }
        }
        if Path::new(prog).extension().is_some() && dir.join(prog).is_file() { return true; }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_dirs() {
        assert_eq!(file_name("/a/b/c.txt"), "c.txt");
        assert_eq!(dir_name("/a/b/c.txt"), "/a/b");
        assert_eq!(dir_name("c.txt"), ".");
        #[cfg(windows)]
        { assert_eq!(file_name(r"C:\a\b\c.txt"), "c.txt"); assert_eq!(dir_name(r"C:\a\b\c.txt"), r"C:\a\b"); }
    }

    #[test]
    fn within_and_rel() {
        let root = std::env::temp_dir().join("ced-p-site");
        let inside = root.join("src").join("a.c");
        let outside = std::env::temp_dir().join("ced-p-sitezz").join("x.c");
        assert!(is_within(inside.to_str().unwrap(), root.to_str().unwrap()));
        assert!(!is_within(outside.to_str().unwrap(), root.to_str().unwrap()), "prefixo de nome não conta");
        assert_eq!(rel_to(inside.to_str().unwrap(), root.to_str().unwrap()), "src/a.c");
    }

    #[test]
    fn config_dir_is_absolute_ish() {
        let c = config_dir();
        assert!(!c.as_os_str().is_empty());
        if cfg!(windows) { assert!(c.ends_with("Roaming") || std::env::var_os("APPDATA").is_some()); }
    }

    #[test]
    fn shell_choice() {
        assert_eq!(shell_from(None, false), None, "Unix: $SHELL do sistema");
        assert_eq!(shell_from(None, true), Some(("cmd.exe".into(), vec![])));
        assert_eq!(shell_from(Some("  "), true), Some(("cmd.exe".into(), vec![])));
        assert_eq!(shell_from(Some("pwsh -NoLogo"), true), Some(("pwsh".into(), vec!["-NoLogo".into()])));
        assert_eq!(shell_from(Some("zsh"), false), Some(("zsh".into(), vec![])));
    }

    #[test]
    fn which_finds_cargo_or_sh() {
        assert!(!which("ced-programa-inexistente-xyz"));
        assert!(which(if cfg!(windows) { "cmd" } else { "sh" }));
    }
}
