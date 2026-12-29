//! Arquivos que uma extensão declarou abrir (`"opens"` no `extension.json`).

use super::{q, ExtHost, State};
use std::path::Path;

impl ExtHost {
    /// Painel que abre o arquivo `path`. Só extensões instaladas e ativas, e nunca para o que o Ced já
    /// mostra sozinho (imagens e linguagens conhecidas).
    pub fn opener(&self, path: &str) -> Option<String> {
        if crate::image_file::kind(path).is_some() || crate::lang::detect(path).is_some() { return None; }
        let ending = Path::new(path).extension()?.to_str()?.to_ascii_lowercase();
        let ext = self.exts.iter().find(|e| !e.info.bundled && e.info.state == State::Active && e.info.manifest.permissions.opens.contains(&ending))?;
        self.panels().into_iter().find(|p| p.ext == ext.info.manifest.id).map(|p| p.key)
    }

    /// Entrega o caminho ao `onFile` do painel.
    pub fn open_file(&mut self, key: &str, path: &str) {
        let (_, id) = Self::split(key);
        let code = format!("__ced_file({}, {})", q(id), q(path));
        self.call(key, code);
    }
}
