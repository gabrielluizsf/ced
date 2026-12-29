//! Registro das extensões instaladas pelo usuário: de onde vieram e **quais permissões ele aceitou**.
//! Se o `extension.json` instalado pedir algo diferente do que foi aceito, a extensão não é carregada.

use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
pub struct Grant { pub perms: String, pub source: String, pub version: String }

#[derive(Debug, Clone, Default)]
pub struct Registry { map: BTreeMap<String, Grant>, path: PathBuf }

pub fn base_dir() -> PathBuf { crate::platform::config_dir().join("ced") }
pub fn extensions_dir() -> PathBuf { base_dir().join("extensions") }
pub fn registry_file() -> PathBuf { base_dir().join("extensions.json") }

impl Registry {
    pub fn load(path: &Path) -> Registry {
        let mut r = Registry { map: BTreeMap::new(), path: path.to_path_buf() };
        let Ok(text) = crate::fsops::read_text(path) else { return r };
        let Ok(v) = serde_json::from_str::<Value>(&text) else { return r };
        if let Some(o) = v.get("installed").and_then(Value::as_object) {
            for (id, g) in o {
                let s = |k: &str| g.get(k).and_then(Value::as_str).unwrap_or("").to_string();
                r.map.insert(id.clone(), Grant { perms: s("perms"), source: s("source"), version: s("version") });
            }
        }
        r
    }

    pub fn get(&self, id: &str) -> Option<&Grant> { self.map.get(id) }

    pub fn set(&mut self, id: &str, g: Grant) -> std::io::Result<()> { self.map.insert(id.to_string(), g); self.save() }

    pub fn remove(&mut self, id: &str) -> std::io::Result<()> { self.map.remove(id); self.save() }

    fn save(&self) -> std::io::Result<()> {
        let installed: serde_json::Map<String, Value> = self.map.iter()
            .map(|(k, g)| (k.clone(), json!({"perms": g.perms, "source": g.source, "version": g.version}))).collect();
        if let Some(d) = self.path.parent() { crate::fsops::ensure_dir(d)?; }
        crate::fsops::write_text(&self.path, &serde_json::to_string_pretty(&json!({"installed": installed})).unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grants_roundtrip_on_disk() {
        let d = std::env::temp_dir().join(format!("ced-reg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let f = d.join("extensions.json");
        let mut r = Registry::load(&f);
        assert!(r.get("x").is_none());
        r.set("x", Grant { perms: "exec=git".into(), source: "https://github.com/a/b".into(), version: "1.0".into() }).unwrap();
        let r2 = Registry::load(&f);
        assert_eq!(r2.get("x").unwrap().source, "https://github.com/a/b");
        let mut r3 = r2.clone();
        r3.remove("x").unwrap();
        assert!(Registry::load(&f).get("x").is_none());
        std::fs::remove_dir_all(d).unwrap();
    }
}
