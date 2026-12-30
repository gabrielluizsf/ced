//! Nomes que o usuário dá aos robôs: um arquivo por agente, numa pasta só dele.
//! Os registros do Claude Code, do Codex e do OpenCode não são tocados.

use super::store::{bad_id, private_dir, Store};
use crate::agents::clean;
use crate::agents::files::{regular, valid_id};
use std::collections::HashMap;

/// Letras de um nome: precisa caber no cartão do grafo.
const MAX_NAME: usize = 40;
/// Um arquivo maior que isto não foi o Ced que gravou.
const MAX_BYTES: u64 = 1024;

impl Store {
    /// Guarda o nome já limpo e o devolve; vazio volta ao nome automático.
    pub fn name_agent(&self, id: &str, name: &str) -> Result<String, String> {
        if !valid_id(id) { return Err(bad_id(id)); }
        let name = clean::one_line(name.trim(), MAX_NAME);
        let (d, file) = (self.dir().join("names"), format!("names/{id}"));
        private_dir(self.dir()).and_then(|_| private_dir(&d)).map_err(|e| e.to_string())?;
        if name.is_empty() {
            return match std::fs::remove_file(self.dir().join(file)) { Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()), _ => Ok(name) };
        }
        std::fs::write(self.dir().join(file), &name).map_err(|e| e.to_string())?;
        Ok(name)
    }

    pub fn agent_names(&self) -> HashMap<String, String> {
        std::fs::read_dir(self.dir().join("names")).into_iter().flatten().flatten().filter_map(|e| {
            let id = e.file_name().into_string().ok().filter(|id| valid_id(id))?;
            regular(&e.path()).filter(|(size, _)| *size <= MAX_BYTES)?;
            let name = clean::one_line(std::fs::read_to_string(e.path()).ok()?.trim(), MAX_NAME);
            (!name.is_empty()).then_some((id, name))
        }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_kept_cleaned_and_can_be_removed() {
        let d = std::env::temp_dir().join(format!("ced-names-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let s = Store::new(d.clone());
        assert!(s.agent_names().is_empty());
        assert_eq!(s.name_agent("a-1", " \n  Zé\u{202e} da Loja \nresto").unwrap(), "Zé da Loja");
        assert_eq!(s.agent_names()["a-1"], "Zé da Loja");
        assert!(s.name_agent("b", &"x".repeat(500)).unwrap().chars().count() <= MAX_NAME + 1);
        s.name_agent("a-1", " ").unwrap();
        s.name_agent("a-1", "").unwrap();
        assert!(!s.agent_names().contains_key("a-1"));
        for bad in ["", "../x", "a/b", ".."] { assert!(s.name_agent(bad, "x").is_err(), "{bad:?}"); }
        std::fs::write(d.join("names/grande"), vec![b'x'; 4096]).unwrap();
        assert!(!s.agent_names().contains_key("grande"));
        std::fs::remove_dir_all(d).unwrap();
    }
}
