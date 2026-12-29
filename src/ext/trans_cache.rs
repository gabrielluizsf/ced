//! Cache em disco das traduções: um arquivo por extensão e idioma, cada entrada pelo hash do original.
//! O conteúdo é revalidado na leitura (o arquivo pode ter sido editado).

use super::languages::check_pair;
use crate::doc::fnv;
use crate::translate::Answer;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const MAX_FILE: u64 = 4 << 20;

/// `ext` e `lang` já são ids validados (só letras, números e hífen): não saem da pasta.
pub fn file(dir: &Path, ext: &str, lang: &str) -> PathBuf {
    dir.join(ext).join(format!("{lang}.json"))
}

/// Vazio se não existir, for grande demais ou tiver sido gerado por outro dicionário.
pub fn load(path: &Path, stamp: u64) -> HashMap<String, Answer> {
    let mut out = HashMap::new();
    if std::fs::metadata(path).map_or(true, |m| m.len() > MAX_FILE) { return out; }
    let Some(v) = crate::fsops::read_text(path).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { return out };
    if v.get("stamp").and_then(Value::as_u64) != Some(stamp) { return out; }
    for (hash, e) in v.get("entries").and_then(Value::as_object).into_iter().flatten() {
        let (Some(src), Some(kind), Some(tr)) = (e[0].as_str(), e[1].as_str(), e[2].as_str()) else { continue };
        if format!("{:016x}", fnv(src)) != *hash || check_pair(src, tr).is_err() { continue; }
        out.insert(src.to_string(), if kind == "full" { Answer::Full(tr.to_string()) } else { Answer::Partial(tr.to_string()) });
    }
    out
}

pub fn save(path: &Path, stamp: u64, all: &HashMap<String, Answer>) {
    let entries: Map<String, Value> = all.iter().map(|(src, a)| {
        let (kind, tr) = match a { Answer::Full(t) => ("full", t), Answer::Partial(t) => ("partial", t) };
        (format!("{:016x}", fnv(src)), json!([src, kind, tr]))
    }).collect();
    let Some(dir) = path.parent() else { return };
    let text = json!({"stamp": stamp, "entries": entries}).to_string();
    if let Err(e) = crate::fsops::ensure_dir(dir).and_then(|()| crate::fsops::write_text(path, &text)) { eprintln!("translation cache: {e}"); }
}
