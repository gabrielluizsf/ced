//! Abre o Ced de novo depois que a janela fecha: assim o novo não encontra o antigo ainda aberto.
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

static NEXT: Mutex<Option<(PathBuf, Option<String>)>> = Mutex::new(None);

pub fn ask(exe: &Path, folder: Option<&str>) { if let Ok(mut n) = NEXT.lock() { *n = Some((exe.to_path_buf(), folder.map(str::to_string))); } }

pub fn command() -> Option<Command> {
    let (exe, folder) = NEXT.lock().ok()?.take()?;
    let mut c = Command::new(exe);
    c.args(folder);
    Some(c)
}

/// Chame por último, com a janela já fechada.
pub fn run() {
    let Some(mut c) = command() else { return };
    #[cfg(unix)]
    { use std::os::unix::process::CommandExt; eprintln!("ced: {}", c.exec()); }
    #[cfg(not(unix))]
    if let Err(e) = c.spawn() { eprintln!("ced: {e}"); }
}
