//! Pergunta ao GitHub qual é a última versão. Nada do usuário é enviado.
use super::{version, Release};
use crate::own::download;
use serde_json::Value;

pub const REPO: &str = "gabrielluizsf/ced";
pub const ASSET: &str = if cfg!(windows) { "ced-windows-x86_64.zip" } else { "ced-linux-x86_64.tar.gz" };
pub const SUMS: &str = "SHA256SUMS";
const NOTES: usize = 1500;

pub fn newer() -> Result<Option<Release>, String> {
    let data = download::get(&format!("https://api.github.com/repos/{REPO}/releases/latest"), 2 << 20)?;
    Ok(read(&serde_json::from_slice(&data).map_err(|e| e.to_string())?, &version::current()))
}

/// A release, se for mais nova que `current` e já tiver os arquivos deste sistema. Voltar de versão nunca é oferecido.
pub fn read(v: &Value, current: &str) -> Option<Release> {
    let tag = v["tag_name"].as_str()?;
    if v["draft"] == true || v["prerelease"] == true || !version::newer(tag, current) { return None; }
    let has = |n: &str| v["assets"].as_array().is_some_and(|a| a.iter().any(|x| x["name"] == n && x["state"] == "uploaded"));
    if !has(ASSET) || !has(SUMS) { return None; }
    let notes: String = v["body"].as_str().unwrap_or("").chars().filter(|c| *c == '\n' || !c.is_control()).take(NOTES).collect();
    Some(Release { tag: tag.to_string(), notes: notes.replace("**", "").trim().to_string() })
}
