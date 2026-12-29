//! Quanto cada passo costuma levar: aprende com os tempos medidos em cada projeto.

use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const FILE: &str = "times.jsonl";
/// Só o fim do arquivo conta: os tempos recentes.
const MAX: u64 = 256 * 1024;

pub struct Times(HashMap<(String, String), Vec<i64>>);

fn file(dir: &Path) -> PathBuf { dir.join(FILE) }

pub fn record(dir: &Path, project: &str, name: &str, seconds: i64) -> std::io::Result<()> {
    let line = json!({ "project": project, "name": name, "seconds": seconds }).to_string() + "\n";
    // uma escrita só por linha: dois processos não se misturam
    std::fs::OpenOptions::new().create(true).append(true).open(file(dir))?.write_all(line.as_bytes())
}

impl Times {
    pub fn load(dir: &Path) -> Times {
        let mut data = Vec::new();
        if let Ok(mut f) = std::fs::File::open(file(dir)) {
            let len = f.metadata().map(|m| m.len()).unwrap_or(0);
            let _ = f.seek(SeekFrom::Start(len.saturating_sub(MAX)));
            let _ = f.take(MAX).read_to_end(&mut data);
        }
        let mut m: HashMap<(String, String), Vec<i64>> = HashMap::new();
        for v in String::from_utf8_lossy(&data).lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()) {
            let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
            if let Some(n) = v.get("seconds").and_then(Value::as_i64).filter(|n| *n >= 0) { m.entry((s("project"), s("name"))).or_default().push(n); }
        }
        Times(m)
    }

    /// O do meio entre os tempos anteriores; com um só, a estimativa do agente vale mais. 0 = não se sabe.
    pub fn expect(&self, project: &str, name: &str, guess: i64) -> i64 {
        let past = self.0.get(&(project.to_string(), name.to_string())).map(Vec::as_slice).unwrap_or(&[]);
        if past.len() < 2 && (guess > 0 || past.is_empty()) { return guess; }
        let mut v = past.to_vec();
        v.sort_unstable();
        v[v.len() / 2]
    }
}
