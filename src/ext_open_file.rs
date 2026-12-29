//! Abrir um arquivo no painel da extensão que o declarou, em vez do editor.

use crate::app::App;

impl App {
    /// `true`: o arquivo é de uma extensão e não deve ir para o editor.
    pub fn ext_open_file(&mut self, path: &str) -> bool {
        let Some(key) = self.ext.host.opener(path) else { return false };
        self.ext_open(&key);
        // sem pasta aberta o painel pode não abrir (o aviso já está na barra de status)
        if self.ext.host.is_docked(&key) || self.ext.host.open_key() == Some(key.as_str()) {
            self.ext.host.open_file(&key, path);
            self.ext_pump();
        }
        true
    }
}
