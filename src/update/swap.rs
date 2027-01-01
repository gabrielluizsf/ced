//! Troca o programa instalado pelo novo. O novo é gravado ao lado e testado antes; se algo falhar, o antigo continua.
use super::version;
use crate::i18n::{tr, tr_args};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// No Windows um programa aberto não pode ser apagado, só renomeado: o antigo fica com este nome até a próxima abertura.
pub const OLD: &str = "ced-old-";

pub fn exe_name(prefix: &str) -> String { format!("{prefix}{}{}", std::process::id(), std::env::consts::EXE_SUFFIX) }

pub fn install(exe: &Path, data: &[u8], works: impl Fn(&Path) -> Result<(), String>) -> Result<(), String> {
    let dir = exe.parent().ok_or("no folder")?;
    let new = dir.join(exe_name(".ced-new-"));
    let _ = fs::remove_file(&new);
    let r = write_program(&new, data).map_err(|e| tr_args("Could not write in {folder}: {e}", &[("folder", &dir.display()), ("e", &e)]))
        .and_then(|()| works(&new))
        .and_then(|()| replace(cfg!(windows), &new, exe, &dir.join(exe_name(OLD))).map_err(|e| e.to_string()));
    if r.is_err() { let _ = fs::remove_file(&new); }
    r
}

fn write_program(path: &Path, data: &[u8]) -> io::Result<()> {
    let mut o = fs::OpenOptions::new();
    // só um arquivo novo: nunca escreve por cima de um link preparado por outro programa
    o.write(true).create_new(true);
    #[cfg(unix)]
    { use std::os::unix::fs::OpenOptionsExt; o.mode(0o755); }
    let mut f = o.open(path)?;
    f.write_all(data)?;
    f.sync_all()
}

pub fn replace(windows: bool, new: &Path, exe: &Path, old: &Path) -> io::Result<()> {
    if !windows { return fs::rename(new, exe); }
    fs::rename(exe, old)?;
    fs::rename(new, exe).inspect_err(|_| { let _ = fs::rename(old, exe); })
}

/// O programa novo abre nesta máquina e é a versão esperada?
pub fn runs(program: &Path, tag: &str) -> Result<(), String> {
    let bad = || tr("The new version does not run on this computer. Nothing was changed.").to_string();
    if version::parse(tag).is_none() { return Err(bad()); }
    let mut tries = 0;
    let mut child = loop {
        let mut c = Command::new(program);
        c.args(["--is-version", &tag[1..]]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        match crate::platform::quiet(&mut c).spawn() {
            Ok(c) => break c,
            // outro programa que o Ced acabou de abrir ainda segura o arquivo por um instante
            Err(e) if e.kind() == io::ErrorKind::ExecutableFileBusy && tries < 20 => { tries += 1; std::thread::sleep(Duration::from_millis(100)); }
            Err(_) => return Err(bad()),
        }
    };
    let t = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(s)) => return if s.success() { Ok(()) } else { Err(bad()) },
            Ok(None) if t.elapsed() < Duration::from_secs(30) => std::thread::sleep(Duration::from_millis(50)),
            _ => { let _ = child.kill(); let _ = child.wait(); return Err(bad()); }
        }
    }
}

/// Apaga o programa antigo que uma atualização deixou para trás.
pub fn clean(exe: &Path) {
    if !cfg!(windows) { return; }
    for f in leftovers(exe) { let _ = fs::remove_file(f); }
}

pub fn leftovers(exe: &Path) -> Vec<PathBuf> {
    let Some(rd) = exe.parent().and_then(|d| fs::read_dir(d).ok()) else { return vec![] };
    rd.flatten().map(|e| e.path()).filter(|p| p.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_prefix(OLD)).and_then(|n| n.strip_suffix(std::env::consts::EXE_SUFFIX))
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))).collect()
}
