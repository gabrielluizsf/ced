//! Apagar o próprio programa no Windows: aberto ele não pode ser apagado, só renomeado. Sai da pasta já,
//! e quem termina de apagar é um comando do sistema, depois que ele fechar.
#![cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;

/// Tenta por uns 30 s. Os caminhos vão em variáveis, nunca no texto do comando.
const LATER: &str = r#"/d /v:off /c for /l %i in (1,1,30) do @if exist "%CED_OLD%" (ping -n 2 127.0.0.1 >nul & del /f /q "%CED_OLD%")"#;

pub fn program(exe: &Path) -> std::io::Result<()> {
    if !exe.exists() || std::fs::remove_file(exe).is_ok() { return Ok(()); }
    let name = format!("ced-old-{}.exe", std::process::id());
    let old = std::env::temp_dir().join(&name);
    // a pasta temporária pode estar em outro disco
    let old = if std::fs::rename(exe, &old).is_ok() { old } else { let beside = exe.with_file_name(name); std::fs::rename(exe, &beside)?; beside };
    let system = std::env::var_os("SystemRoot").map_or_else(|| r"C:\Windows".into(), std::path::PathBuf::from).join("System32");
    let mut c = Command::new(system.join("cmd.exe"));
    c.raw_arg(LATER).env("CED_OLD", &old).current_dir(&system);
    crate::platform::quiet(&mut c).spawn().map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// Um programa de verdade, aberto, sai da pasta na hora e do disco quando fecha.
    #[test]
    fn a_running_program_is_removed() {
        let d = std::env::temp_dir().join(format!("ced remove & {}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let exe = d.join("ced.exe");
        std::fs::copy(Path::new(&std::env::var_os("SystemRoot").unwrap()).join(r"System32\ping.exe"), &exe).unwrap();
        let mut run = Command::new(&exe).args(["-n", "60", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert!(std::fs::remove_file(&exe).is_err(), "aberto, o Windows não deixa apagar");
        program(&exe).unwrap();
        std::fs::remove_dir(&d).expect("a pasta ficou vazia");
        let old = std::env::temp_dir().join(format!("ced-old-{}.exe", std::process::id()));
        assert!(old.exists());
        run.kill().unwrap();
        run.wait().unwrap();
        let end = Instant::now() + Duration::from_secs(20);
        while old.exists() { assert!(Instant::now() < end, "ficou no disco"); std::thread::sleep(Duration::from_millis(100)); }
    }
}
