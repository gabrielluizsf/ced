//! `ced --install` / `ced --uninstall`: registra o editor para aparecer na busca do sistema, sem sudo/administrador.
//! Linux: binário em `$PREFIX/bin` (padrão ~/.local), ícone e `ced.desktop` (launcher/menu/busca).
//! Windows: binário em `%LOCALAPPDATA%\Programs\Ced`, `ced.ico`, atalho no Menu Iniciar (aparece na busca),
//! lista de aplicativos, "Abrir no Ced" no botão direito e comando `ced` no terminal.
use std::fs;
use std::path::{Path, PathBuf};

pub struct Report { pub lines: Vec<String> }

/// Aspas do Desktop Entry Spec para o campo Exec (argumento com espaços ou caracteres especiais).
pub fn desktop_quote(arg: &str) -> String {
    if arg.chars().any(|c| " \t\n\"'\\><~|&;$*?#()`".contains(c)) {
        let mut s = String::from("\"");
        for c in arg.chars() {
            if "\"`$\\".contains(c) { s.push('\\'); }
            s.push(c);
        }
        s.push('"');
        s
    } else { arg.to_string() }
}

pub fn desktop_entry(exe: &Path) -> String {
    format!("[Desktop Entry]\nType=Application\nName=Ced\nComment=Code editor with LSP, terminal and themes\nExec={} %F\nIcon=ced\nTerminal=false\nCategories=Development;TextEditor;\nStartupWMClass=ced\nKeywords=editor;code;lsp;rust;\n",
        desktop_quote(&exe.to_string_lossy()))
}

/// Caminhos de uma instalação estilo XDG dentro de `prefix`.
pub struct UnixPaths { pub bin: PathBuf, pub icon: PathBuf, pub desktop: PathBuf }

pub fn unix_paths(prefix: &Path) -> UnixPaths {
    UnixPaths {
        bin: prefix.join("bin").join("ced"),
        icon: prefix.join("share/icons/hicolor/128x128/apps/ced.png"),
        desktop: prefix.join("share/applications/ced.desktop"),
    }
}

fn mk_parent(p: &Path) -> Result<(), String> {
    if let Some(d) = p.parent() { fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?; }
    Ok(())
}

/// Copia `src` para `dst` (sobrescrevendo mesmo que o destino esteja em uso no Linux, trocando o arquivo).
fn copy_exe(src: &Path, dst: &Path) -> Result<bool, String> {
    mk_parent(dst)?;
    if let (Ok(a), Ok(b)) = (fs::canonicalize(src), fs::canonicalize(dst)) { if a == b { return Ok(false); } }
    let tmp = dst.with_extension("new");
    fs::copy(src, &tmp).map_err(|e| format!("copy to {}: {e}", dst.display()))?;
    #[cfg(unix)]
    { use std::os::unix::fs::PermissionsExt; let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o755)); }
    // no Windows um programa aberto não pode ser apagado, mas pode mudar de nome; a próxima abertura limpa o antigo
    if fs::remove_file(dst).is_err() && dst.exists() {
        use crate::update::swap::{exe_name, OLD};
        fs::rename(dst, dst.with_file_name(exe_name(OLD))).map_err(|e| format!("install {}: {e}", dst.display()))?;
    }
    fs::rename(&tmp, dst).map_err(|e| format!("install {}: {e}", dst.display()))?;
    Ok(true)
}

pub fn install_unix(prefix: &Path, exe: &Path) -> Result<Report, String> {
    let p = unix_paths(prefix);
    let mut lines = Vec::new();
    if copy_exe(exe, &p.bin)? { lines.push(format!("binary     {}", p.bin.display())); } else { lines.push(format!("binary     {} (already installed)", p.bin.display())); }
    mk_parent(&p.icon)?;
    crate::orb::write_icon(&p.icon)?;
    lines.push(format!("icon       {}", p.icon.display()));
    mk_parent(&p.desktop)?;
    fs::write(&p.desktop, desktop_entry(&p.bin)).map_err(|e| e.to_string())?;
    lines.push(format!("shortcut   {}", p.desktop.display()));
    Ok(Report { lines })
}

pub fn uninstall_unix(prefix: &Path) -> Report {
    let p = unix_paths(prefix);
    let mut lines = Vec::new();
    for f in [&p.bin, &p.icon, &p.desktop] {
        if fs::remove_file(f).is_ok() { lines.push(format!("removed    {}", f.display())); }
    }
    if lines.is_empty() { lines.push("nothing installed".into()); }
    Report { lines }
}

/// String entre aspas simples do PowerShell ('' escapa a aspa simples).
#[cfg(any(windows, test))]
pub fn ps_quote(s: &str) -> String { format!("'{}'", s.replace('\'', "''")) }

#[cfg(any(windows, test))]
pub fn shortcut_script(lnk: &Path, target: &Path, ico: &Path) -> String {
    let dir = target.parent().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
    format!(
        "$s=(New-Object -ComObject WScript.Shell).CreateShortcut({lnk}); $s.TargetPath={t}; $s.WorkingDirectory={d}; $s.IconLocation={i}; $s.Description='Ced - code editor'; $s.Save()",
        lnk = ps_quote(&lnk.to_string_lossy()), t = ps_quote(&target.to_string_lossy()), d = ps_quote(&dir),
        i = ps_quote(&format!("{},0", ico.to_string_lossy())))
}

#[cfg(any(windows, test))]
#[allow(dead_code)]
pub struct WinPaths { pub dir: PathBuf, pub exe: PathBuf, pub ico: PathBuf, pub lnk: PathBuf }

#[cfg(any(windows, test))]
pub fn win_paths(local_appdata: &Path, appdata: &Path) -> WinPaths {
    let dir = local_appdata.join("Programs").join("Ced");
    WinPaths {
        exe: dir.join("ced.exe"), ico: dir.join("ced.ico"),
        lnk: appdata.join("Microsoft").join("Windows").join("Start Menu").join("Programs").join("Ced.lnk"),
        dir,
    }
}

#[cfg(windows)]
fn win_dirs() -> Result<(PathBuf, PathBuf), String> {
    let get = |k: &str| std::env::var_os(k).map(PathBuf::from).ok_or_else(|| format!("variable {k} is not set"));
    Ok((get("LOCALAPPDATA")?, get("APPDATA")?))
}

#[cfg(windows)]
fn run_powershell(script: &str) -> Result<(), String> {
    let mut c = std::process::Command::new("powershell");
    c.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script]);
    crate::platform::quiet(&mut c);
    let o = c.output().map_err(|e| format!("powershell: {e}"))?;
    if o.status.success() { Ok(()) } else { Err(format!("powershell: {}", String::from_utf8_lossy(&o.stderr).trim())) }
}

#[cfg(windows)]
pub fn install_windows(exe: &Path) -> Result<Report, String> {
    let (local, roaming) = win_dirs()?;
    install_windows_at(&win_paths(&local, &roaming), &KEYS, exe)
}

/// Onde, no registro, ficam a lista de aplicativos, o menu do botão direito e o PATH.
#[cfg(windows)]
struct Keys<'a> { apps: &'a str, classes: &'a str, path: &'a str }
#[cfg(windows)]
const KEYS: Keys = Keys { apps: crate::win_apps::KEY, classes: crate::win_menu::CLASSES, path: crate::win_path::KEY };

#[cfg(windows)]
fn install_windows_at(p: &WinPaths, keys: &Keys, exe: &Path) -> Result<Report, String> {
    let mut lines = Vec::new();
    if copy_exe(exe, &p.exe)? { lines.push(format!("binary     {}", p.exe.display())); } else { lines.push(format!("binary     {} (already installed)", p.exe.display())); }
    crate::orb::write_ico(&p.ico)?;
    lines.push(format!("icon       {}", p.ico.display()));
    mk_parent(&p.lnk)?;
    run_powershell(&shortcut_script(&p.lnk, &p.exe, &p.ico))?;
    lines.push(format!("shortcut   {}", p.lnk.display()));
    crate::win_apps::register(keys.apps, &p.exe, &p.ico)?;
    lines.push("apps list  Ced (Windows Settings > Apps)".into());
    crate::win_menu::register(keys.classes, &p.exe, &p.ico)?;
    lines.push("menu       right-click a file or folder > Open in Ced".into());
    crate::win_path::add(keys.path, &p.dir)?;
    lines.push("command    ced (in terminals opened from now on)".into());
    Ok(Report { lines })
}

#[cfg(windows)]
pub fn uninstall_windows() -> Result<Report, String> {
    let (local, roaming) = win_dirs()?;
    Ok(uninstall_windows_at(&win_paths(&local, &roaming), &KEYS))
}

#[cfg(windows)]
fn uninstall_windows_at(p: &WinPaths, keys: &Keys) -> Report {
    let mut lines = Vec::new();
    for f in [&p.lnk, &p.ico] { if fs::remove_file(f).is_ok() { lines.push(format!("removed    {}", f.display())); } }
    for f in crate::update::swap::leftovers(&p.exe) { let _ = fs::remove_file(f); }
    if p.exe.exists() {
        match crate::win_remove::program(&p.exe) { Ok(()) => lines.push(format!("removed    {}", p.exe.display())), Err(e) => lines.push(format!("could not remove {} ({e}) — delete it later", p.exe.display())) }
    }
    let _ = fs::remove_dir(&p.dir);
    if crate::winreg::forget(keys.apps) { lines.push("removed    Ced from the apps list".into()); }
    if crate::win_menu::forget(keys.classes) { lines.push("removed    Open in Ced from the right-click menu".into()); }
    if crate::win_path::remove(keys.path, &p.dir) == Ok(true) { lines.push("removed    ced from the PATH".into()); }
    if lines.is_empty() { lines.push("nothing installed".into()); }
    Report { lines }
}

/// Lista de aplicativos, menu do botão direito e comando `ced` acompanham as atualizações; quem instalou antes de existirem também os recebe.
#[cfg(windows)]
pub fn refresh_listing(running: &Path) {
    let Ok((local, roaming)) = win_dirs() else { return };
    let p = win_paths(&local, &roaming);
    if !crate::win_apps::outdated(crate::win_apps::KEY, running, &p.exe) { return; }
    // a lista por último: é ela que diz que já foi feito
    if crate::win_menu::register(crate::win_menu::CLASSES, &p.exe, &p.ico).and_then(|()| crate::win_path::add(crate::win_path::KEY, &p.dir)).is_ok() { let _ = crate::win_apps::register(crate::win_apps::KEY, &p.exe, &p.ico); }
}

#[cfg(not(windows))]
fn unix_prefix() -> PathBuf {
    std::env::var_os("PREFIX").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| crate::platform::home_dir().join(".local"))
}

pub fn install() -> Result<Report, String> {
    let mut r = install_editor()?;
    r.lines.push(crate::claude_skill::install());
    Ok(r)
}

fn install_editor() -> Result<Report, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    #[cfg(windows)] { install_windows(&exe) }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let r = install_unix(&unix_prefix(), &exe)?;
        let apps = unix_prefix().join("share/applications");
        let _ = std::process::Command::new("update-desktop-database").arg(&apps).output();
        Ok(r)
    }
    #[cfg(target_os = "macos")] { let _ = exe; Err("automatic installation is not supported on macOS".into()) }
}

pub fn uninstall() -> Result<Report, String> {
    let mut r = uninstall_editor()?;
    r.lines.extend(crate::claude_skill::uninstall());
    Ok(r)
}

fn uninstall_editor() -> Result<Report, String> {
    #[cfg(windows)] { uninstall_windows() }
    #[cfg(not(windows))] { Ok(uninstall_unix(&unix_prefix())) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ced-inst-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn desktop_exec_quoting() {
        assert_eq!(desktop_quote("/home/ana/.local/bin/ced"), "/home/ana/.local/bin/ced");
        assert_eq!(desktop_quote("/home/ana maria/bin/ced"), "\"/home/ana maria/bin/ced\"");
        assert_eq!(desktop_quote("/a/$b/c d"), "\"/a/\\$b/c d\"");
        let e = desktop_entry(Path::new("/home/ana maria/.local/bin/ced"));
        assert!(e.contains("Exec=\"/home/ana maria/.local/bin/ced\" %F\n"));
        assert!(e.starts_with("[Desktop Entry]\n") && e.contains("Icon=ced\n") && e.contains("Categories=Development;TextEditor;\n"));
    }

    #[test]
    fn unix_install_and_uninstall_in_a_temp_prefix() {
        let d = tmp("unix");
        let fake = d.join("ced-src");
        fs::write(&fake, b"#!/bin/sh\necho oi\n").unwrap();
        let prefix = d.join("pre fixo");
        let r = install_unix(&prefix, &fake).unwrap();
        let p = unix_paths(&prefix);
        assert!(p.bin.is_file() && p.icon.is_file() && p.desktop.is_file());
        assert_eq!(fs::read(&p.bin).unwrap(), b"#!/bin/sh\necho oi\n");
        #[cfg(unix)]
        { use std::os::unix::fs::PermissionsExt; assert_eq!(fs::metadata(&p.bin).unwrap().permissions().mode() & 0o111, 0o111, "executável"); }
        let desk = fs::read_to_string(&p.desktop).unwrap();
        assert!(desk.contains(&format!("Exec={} %F", desktop_quote(&p.bin.to_string_lossy()))), "{desk}");
        assert_eq!(&fs::read(&p.icon).unwrap()[1..4], b"PNG");
        assert_eq!(r.lines.len(), 3);
        // reinstalar por cima funciona e instalar a partir do próprio binário instalado não quebra
        install_unix(&prefix, &fake).unwrap();
        let again = install_unix(&prefix, &p.bin).unwrap();
        assert!(again.lines[0].contains("already installed"));
        assert!(p.bin.is_file());
        let u = uninstall_unix(&prefix);
        assert_eq!(u.lines.len(), 3);
        assert!(!p.bin.exists() && !p.icon.exists() && !p.desktop.exists());
        assert_eq!(uninstall_unix(&prefix).lines, vec!["nothing installed".to_string()]);
        fs::remove_dir_all(&d).unwrap();
    }

    /// Instala e desinstala de verdade, com o programa aberto, em pastas e numa chave só do teste.
    #[cfg(windows)]
    #[test]
    fn windows_install_over_an_open_program_and_full_uninstall() {
        let d = tmp("win dows");
        let base = format!(r"Software\ced-test-install-{}", std::process::id());
        let (key, classes, path) = (format!(r"{base}\apps"), format!(r"{base}\classes"), format!(r"{base}\env"));
        let keys = Keys { apps: &key, classes: &classes, path: &path };
        let ping = Path::new(&std::env::var_os("SystemRoot").unwrap()).join(r"System32\ping.exe");
        let p = win_paths(&d.join("local"), &d.join("roaming"));
        install_windows_at(&p, &keys, &ping).unwrap();
        assert!(p.exe.is_file() && p.ico.is_file() && p.lnk.is_file());
        assert!(crate::winreg::read(&key, "UninstallString").unwrap().contains(&*p.exe.to_string_lossy()));
        assert_eq!(crate::winreg::raw(&path, "Path").unwrap().unwrap().1, p.dir.to_string_lossy());
        let mut open = std::process::Command::new(&p.exe).args(["-n", "60", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        let new = d.join("new.exe");
        fs::write(&new, b"novo").unwrap();
        install_windows_at(&p, &keys, &new).expect("instala por cima do programa aberto");
        assert_eq!(fs::read(&p.exe).unwrap(), b"novo");
        open.kill().unwrap();
        open.wait().unwrap();
        uninstall_windows_at(&p, &keys);
        assert_eq!(crate::winreg::raw(&path, "Path").unwrap().unwrap().1, "");
        assert!(!p.dir.exists() && !p.lnk.exists() && crate::winreg::read(&key, "DisplayName").is_none());
        assert_eq!(uninstall_windows_at(&p, &keys).lines, ["nothing installed"]);
        crate::winreg::forget(&base);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn powershell_shortcut_script() {
        assert_eq!(ps_quote("C:\\Users\\O'Neil\\x"), "'C:\\Users\\O''Neil\\x'");
        let w = win_paths(Path::new(r"C:\Users\Ana\AppData\Local"), Path::new(r"C:\Users\Ana\AppData\Roaming"));
        assert!(w.exe.to_string_lossy().ends_with("Programs/Ced/ced.exe") || w.exe.to_string_lossy().ends_with(r"Programs\Ced\ced.exe"));
        assert!(w.lnk.to_string_lossy().contains("Start Menu") && w.lnk.to_string_lossy().ends_with("Ced.lnk"));
        let s = shortcut_script(&w.lnk, &w.exe, &w.ico);
        assert!(s.contains("CreateShortcut(") && s.contains("$s.TargetPath=") && s.contains("$s.IconLocation=") && s.ends_with("$s.Save()"));
        assert!(s.contains("ced.ico,0'"), "{s}");
        let odd = shortcut_script(Path::new("C:\\a\\O'Neil.lnk"), Path::new("C:\\b\\ced.exe"), Path::new("C:\\b\\ced.ico"));
        assert!(odd.contains("O''Neil.lnk"), "aspa simples escapada");
    }
}
