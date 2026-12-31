//! Abre o Ced de novo depois que a janela fecha: assim o novo não encontra o antigo ainda aberto.
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

static NEXT: Mutex<Option<(PathBuf, Vec<String>)>> = Mutex::new(None);

pub fn ask(exe: &Path, args: Vec<String>) { if let Ok(mut n) = NEXT.lock() { *n = Some((exe.to_path_buf(), args)); } }

pub fn command() -> Option<Command> {
    let (exe, args) = NEXT.lock().ok()?.take()?;
    let mut c = Command::new(exe);
    c.args(args);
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
