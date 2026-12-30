//! Recarrega as extensões no Ced aberto quando os arquivos delas mudam.

use crate::app::*;
use crate::ext::live::{self, Print};
use crate::ext::registry;
use crate::i18n::tr_args;
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Um salvar gera vários avisos: espera eles pararem.
const CALM: Duration = Duration::from_millis(250);

#[derive(Default)]
pub struct Live {
    watcher: Option<RecommendedWatcher>,
    at: Option<Instant>,
    print: Print,
    /// Pedido de permissão já mostrado: não insiste enquanto os arquivos forem os mesmos.
    asked: Vec<(String, String)>,
}

impl App {
    /// Pasta com o código das extensões embutidas, para quem desenvolve o Ced (settings.ini, `[extensions] dev=`).
    fn ext_dev(&self) -> Option<PathBuf> { Some(PathBuf::from(&self.s.extensions_dev)).filter(|p| p.is_absolute()) }

    /// Antes de carregar: o que foi editado com o Ced fechado também vale.
    pub fn ext_live_before(&mut self) {
        self.ext.host.dev = self.ext_dev();
        live::sync(&registry::extensions_dir(), &mut self.ext.reg);
    }

    /// Depois de carregar: guarda o que está em uso e vigia de novo (instalar troca a pasta por outra).
    pub fn ext_live_after(&mut self) {
        let (dir, dev) = (registry::extensions_dir(), self.ext_dev());
        self.ext.live.print = live::print(&dir, dev.as_deref());
        if self.ext.live.watcher.is_none() {
            let (tx, wake) = (self.tx.clone(), self.wake.clone());
            self.ext.live.watcher = notify::recommended_watcher(move |e: notify::Result<notify::Event>| {
                // ler os arquivos também gera aviso, e recarregar lê
                if e.is_ok_and(|e| !e.kind.is_access()) { let _ = tx.send(Msg::ExtFiles); wake(); }
            }).ok();
        }
        let Some(w) = self.ext.live.watcher.as_mut() else { return };
        for d in live::watched(&dir, &self.ext.reg, dev.as_deref()) { let _ = w.watch(Path::new(&d), RecursiveMode::NonRecursive); }
    }

    pub fn ext_live_event(&mut self) { self.ext.live.at = Some(Instant::now() + CALM); self.ctx.request_repaint_after(CALM); }

    /// A cada quadro: passado o sossego, aplica o que mudou.
    pub fn ext_live_tick(&mut self) {
        let Some(at) = self.ext.live.at else { return };
        let now = Instant::now();
        if now < at { self.ctx.request_repaint_after(at - now); return; }
        self.ext.live.at = None;
        let (dir, dev) = (registry::extensions_dir(), self.ext_dev());
        let done = live::sync(&dir, &mut self.ext.reg);
        let print = live::print(&dir, dev.as_deref());
        let error = done.errors.into_iter().next().or_else(|| live::broken(&self.ext.live.print, &print));
        if error.is_none() && print != self.ext.live.print {
            self.load_extensions();
            self.status(crate::i18n::tr("Extensions updated"));
        }
        if let Some((ext, msg)) = error { self.status(tr_args("Extension {ext}: {msg}", &[("ext", &ext), ("msg", &msg)])); }
        for pkg in done.ask {
            if self.ext.review.is_some() || self.ext.live.asked == pkg.files { continue; }
            self.ext.live.asked = pkg.files.clone();
            self.ext_fetched(Ok(pkg));
        }
        self.ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ext::install::{commit, package_from_dir};
    use eframe::{egui, App as _};
    use std::collections::HashMap;

    /// O caminho inteiro: salvar o arquivo, o aviso do sistema e o painel aberto com o texto novo.
    /// `XDG_CONFIG_HOME=/tmp/vazio cargo test live_reload -- --ignored`
    #[test]
    #[ignore = "usa a pasta de configuração: precisa de um XDG_CONFIG_HOME fora da pasta do usuário"]
    fn live_reload_reaches_the_open_panel() {
        assert!(!crate::platform::config_dir().starts_with(crate::platform::home_dir()), "use um XDG_CONFIG_HOME fora da pasta do usuário");
        let src = std::env::temp_dir().join(format!("ced-live-app-{}", std::process::id()));
        std::fs::create_dir_all(&src).unwrap();
        let code = |t: &str| std::fs::write(src.join("index.ts"), format!("ced.ui.registerPanel({{ id: 'p', title: 'P', place: 'tab', render: () => ced.text('{t}') }});")).unwrap();
        std::fs::write(src.join("extension.json"), r#"{"id":"demo","name":"Demo","permissions":{"ui":["panel"]},"modifies":["x"]}"#).unwrap();
        code("um");
        let ctx = egui::Context::default();
        egui_extras::install_image_loaders(&ctx);
        let mut app = App::new(ctx.clone(), crate::settings::Settings::load(&crate::settings::default_file()));
        commit(&package_from_dir(&src).unwrap(), &mut app.ext.reg, &registry::extensions_dir()).unwrap();
        app.load_extensions();
        app.ext_open("demo/p");
        let mut frame = eframe::Frame::_new_kittest();
        let mut wait = |app: &mut App, want: &str| {
            let start = Instant::now();
            loop {
                let _ = ctx.run(egui::RawInput::default(), |ctx| app.update(ctx, &mut frame));
                if app.ext.host.is_docked("demo/p") && app.ext.host.render("demo/p", &HashMap::new()).is_some_and(|v| v["text"] == want) { return start.elapsed(); }
                assert!(start.elapsed() < Duration::from_secs(5), "«{want}» não apareceu");
                std::thread::sleep(Duration::from_millis(16));
            }
        };
        wait(&mut app, "um");
        // duas vezes: a pasta instalada é trocada por outra e precisa continuar vigiada
        for t in ["dois", "três"] { code(t); println!("«{t}» apareceu em {:?}", wait(&mut app, t)); }
        std::fs::remove_dir_all(src).unwrap();
    }
}
