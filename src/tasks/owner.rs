//! De qual conversa veio uma tarefa: é o que permite continuá-la depois e saber quando ela acabou.
use crate::agents::files::{env_dir, small_json, valid_id};
use serde_json::Value;
use std::path::Path;

/// Identificador da conversa que chamou este processo; vazio se não dá para saber.
pub fn session() -> String {
    let base = env_dir("CLAUDE_CONFIG_DIR", || crate::platform::home_dir().join(".claude"));
    // o registro vem antes da variável: depois de um /clear a conversa é outra, e a variável é a antiga
    ancestors().into_iter().find_map(|p| recorded(&base, p))
        .or_else(|| ["CLAUDE_CODE_SESSION_ID", "CODEX_THREAD_ID"].iter().filter_map(|k| std::env::var(k).ok()).find(|v| valid_id(v)))
        .unwrap_or_default()
}

pub fn recorded(claude: &Path, pid: u32) -> Option<String> {
    let v = small_json(&claude.join("sessions").join(format!("{pid}.json")))?;
    v.get("sessionId").and_then(Value::as_str).filter(|s| valid_id(s)).map(str::to_string)
}

/// Quem abriu este processo, quem abriu aquele…
#[cfg(target_os = "linux")]
pub fn ancestors() -> Vec<u32> {
    let mut out = Vec::new();
    let mut pid = std::process::id();
    while out.len() < 30 {
        // "pid (nome) estado pai ...": o nome pode ter espaços e parênteses
        let up = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok().and_then(|s| s.rsplit_once(") ")?.1.split(' ').nth(1)?.parse().ok());
        match up { Some(p) if p > 1 => { out.push(p); pid = p; } _ => break }
    }
    out
}
#[cfg(windows)]
pub fn ancestors() -> Vec<u32> { crate::winproc::ancestors().into_iter().map(|p| p.pid).collect() }
#[cfg(not(any(target_os = "linux", windows)))]
pub fn ancestors() -> Vec<u32> { Vec::new() }
