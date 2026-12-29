//! O que o Ced usa de outras pessoas e a licença de cada parte. A lista (`assets/licenses.json`) é gerada por
//! `cargo test licenses::collect_test::write -- --ignored`; um teste avisa quando ela fica para trás das dependências.
#[cfg(test)]
mod collect_test;
pub mod view;

use serde_json::Value;
use std::sync::OnceLock;

pub struct Lib {
    pub name: String,
    pub version: String,
    pub license: String,
    pub url: String,
    /// Índices em `List::texts`: muitas partes têm exatamente a mesma licença.
    pub texts: Vec<usize>,
}

pub struct List { pub libs: Vec<Lib>, pub texts: Vec<String> }

pub fn parse(json: &str) -> List {
    let v: Value = serde_json::from_str(json).unwrap_or_default();
    let arr = |v: &Value, k: &str| v.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
    let libs = arr(&v, "libs").iter().map(|l| {
        let s = |k: &str| l.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        Lib { name: s("name"), version: s("version"), license: s("license"), url: s("url"), texts: arr(l, "texts").iter().filter_map(|n| n.as_u64().map(|n| n as usize)).collect() }
    }).collect();
    List { libs, texts: arr(&v, "texts").iter().filter_map(|t| t.as_str().map(str::to_string)).collect() }
}

/// Lida só quando alguém abre a lista.
pub fn list() -> &'static List {
    static LIST: OnceLock<List> = OnceLock::new();
    LIST.get_or_init(|| parse(include_str!("../../assets/licenses.json")))
}
