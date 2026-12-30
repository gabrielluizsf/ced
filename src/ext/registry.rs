//! Registro das extensões instaladas pelo usuário: de onde vieram e **quais permissões ele aceitou**.
//! Se o `extension.json` instalado pedir algo diferente do que foi aceito, a extensão não é carregada.

use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
pub struct Grant { pub perms: String, pub source: String, pub version: String }

#[derive(Debug, Clone, Default)]
pub struct Registry { map: BTreeMap<String, Grant>, off: BTreeSet<String>, path: PathBuf }

pub fn base_dir() -> PathBuf { crate::platform::config_dir().join("ced") }
pub fn extensions_dir() -> PathBuf { base_dir().join("extensions") }
pub fn registry_file() -> PathBuf { base_dir().join("extensions.json") }

impl Registry {
    pub fn load(path: &Path) -> Registry {
        let mut r = Registry { map: BTreeMap::new(), off: BTreeSet::new(), path: path.to_path_buf() };
        let Ok(text) = crate::fsops::read_text(path) else { return r };
        let Ok(v) = serde_json::from_str::<Value>(&text) else { return r };
        if let Some(o) = v.get("installed").and_then(Value::as_object) {
            for (id, g) in o {
                let s = |k: &str| g.get(k).and_then(Value::as_str).unwrap_or("").to_string();
                r.map.insert(id.clone(), Grant { perms: s("perms"), source: s("source"), version: s("version") });
            }
        }
        if let Some(a) = v.get("off").and_then(Value::as_array) { r.off = a.iter().filter_map(Value::as_str).map(str::to_string).collect(); }
        r
    }

    /// Desligada pelo usuário. As que fazem parte do editor nunca estão.
    pub fn is_off(&self, id: &str) -> bool { !super::bundled::always_on(id) && self.off.contains(id) }

    pub fn set_off(&mut self, id: &str, off: bool) -> std::io::Result<()> {
        if off { self.off.insert(id.to_string()); } else { self.off.remove(id); }
        self.save()
    }

    pub fn get(&self, id: &str) -> Option<&Grant> { self.map.get(id) }

    pub fn set(&mut self, id: &str, g: Grant) -> std::io::Result<()> { self.map.insert(id.to_string(), g); self.save() }

    pub fn remove(&mut self, id: &str) -> std::io::Result<()> { self.map.remove(id); self.off.remove(id); self.save() }

    fn save(&self) -> std::io::Result<()> {
        let installed: serde_json::Map<String, Value> = self.map.iter()
            .map(|(k, g)| (k.clone(), json!({"perms": g.perms, "source": g.source, "version": g.version}))).collect();
        if let Some(d) = self.path.parent() { crate::fsops::ensure_dir(d)?; }
        crate::fsops::write_text(&self.path, &serde_json::to_string_pretty(&json!({"installed": installed, "off": self.off})).unwrap_or_default())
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

    #[test]
    fn off_is_remembered_and_forgotten_with_the_extension() {
        let d = std::env::temp_dir().join(format!("ced-reg-off-{}", std::process::id()));
        let f = d.join("extensions.json");
        let mut r = Registry::load(&f);
        r.set_off("git", true).unwrap();
        r.set_off(crate::ext::bundled::MANAGER, true).unwrap();
        let mut r = Registry::load(&f);
        assert!(r.is_off("git") && !r.is_off("docker"));
        assert!(!r.is_off(crate::ext::bundled::MANAGER), "sem ela não haveria como religar as outras");
        r.remove("git").unwrap();
        assert!(!Registry::load(&f).is_off("git"));
        std::fs::remove_dir_all(d).unwrap();
    }
}
