//! Acesso aos arquivos dos provedores: só leitura, só arquivos comuns, nomes conferidos.

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const MAX_JSON: u64 = 1024 * 1024;

pub struct Found { pub id: String, pub path: PathBuf, pub modified: i64 }

pub fn now_ms() -> i64 { SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0) }

/// Pasta indicada por uma variável de ambiente, ou `other`.
pub fn env_dir(var: &str, other: impl FnOnce() -> PathBuf) -> PathBuf { std::env::var_os(var).filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(other) }

/// Identificadores viram parte de caminhos: só letras, números, `-` e `_`.
pub fn valid_id(id: &str) -> bool { (1..=80).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') }

/// Tamanho e data de um arquivo comum (atalhos não são seguidos).
pub fn regular(p: &Path) -> Option<(u64, i64)> {
    let m = std::fs::symlink_metadata(p).ok().filter(|m| m.is_file())?;
    Some((m.len(), m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_millis() as i64))
}

pub fn dirs(p: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(p).into_iter().flatten().flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()).collect()
}

pub fn small_json(p: &Path) -> Option<Value> {
    if regular(p)?.0 > MAX_JSON { return None; }
    serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok()
}

/// `<prefixo><id>.jsonl` de uma pasta, do mais recente para o mais antigo.
pub fn logs_in(dir: &Path, prefix: &str) -> Vec<Found> {
    let mut v: Vec<Found> = std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| {
        let name = e.file_name().into_string().ok()?;
        let id = name.strip_prefix(prefix)?.strip_suffix(".jsonl")?.to_string();
        if !valid_id(&id) { return None; }
        let path = e.path();
        let (_, modified) = regular(&path)?;
        Some(Found { id, path, modified })
    }).collect();
    v.sort_by_key(|f| std::cmp::Reverse(f.modified));
    v
}

#[cfg(target_os = "linux")]
pub fn alive(pid: u64) -> bool { Path::new(&format!("/proc/{pid}")).exists() }
#[cfg(windows)]
pub fn alive(pid: u64) -> bool { u32::try_from(pid).is_ok_and(crate::winproc::alive) }
/// Sem /proc: vale o registro da sessão, que o programa apaga ao sair.
#[cfg(not(any(target_os = "linux", windows)))]
pub fn alive(_pid: u64) -> bool { true }

/// Processos cujo nome começa com `name`.
#[cfg(target_os = "linux")]
pub fn processes(name: &str) -> Option<Vec<PathBuf>> {
    Some(dirs(Path::new("/proc")).into_iter().filter(|p| std::fs::read_to_string(p.join("comm")).is_ok_and(|c| c.starts_with(name))).collect())
}
/// Não dá para saber nesta plataforma.
#[cfg(not(target_os = "linux"))]
pub fn processes(_name: &str) -> Option<Vec<PathBuf>> { None }

/// Arquivos abertos por um processo.
pub fn open_files(process: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(process.join("fd")).into_iter().flatten().flatten().filter_map(|e| std::fs::read_link(e.path()).ok()).collect()
}
