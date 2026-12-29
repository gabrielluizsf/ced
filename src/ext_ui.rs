//! Extensões dentro do app: botões na barra, painel (popup centralizado), consentimento de instalação e lista em Ajustes.

use crate::app::*;
use crate::ext::install::{self, Package};
use crate::ext::manifest::Risk;
use crate::ext::registry::{self, Registry};
use crate::ext::render::{self, UiEvent};
use crate::ext::translator::both;
use crate::ext::{ExtHost, Out, State};
use crate::i18n::{tr, tr_args};
use crate::theme::{col, mixc, with_alpha};
use eframe::egui::{self, Align2, Color32, Key, RichText, Sense, Vec2};
use serde_json::Value;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Instalação esperando a decisão do usuário. Nada foi gravado ainda.
pub struct Review { pub pkg: Package, pub previous: Option<crate::ext::manifest::Permissions> }

pub struct ExtState {
    pub host: ExtHost,
    pub reg: Registry,
    pub inputs: HashMap<String, HashMap<String, String>>,
    pub confirm: Option<(String, UiEvent)>,
    pub review: Option<Review>,
    pub link: String,
    pub fetching: bool,
    pub msg: String,
    fs_at: Option<Instant>,
    /// Painel em aba que está à frente dos arquivos.
    pub front: Option<String>,
}

impl ExtState {
    pub fn new() -> ExtState {
        ExtState { host: ExtHost::new(), reg: Registry::load(&registry::registry_file()), inputs: HashMap::new(), confirm: None, review: None,
            link: String::new(), fetching: false, msg: String::new(), fs_at: None, front: None }
    }
}

impl App {
    pub fn load_extensions(&mut self) {
        self.ext.reg = Registry::load(&registry::registry_file());
        let docked = self.ext.host.docked().to_vec();
        self.ext.host.clear();
        self.ext.host.agents.set_wake(self.wake.clone());
        self.ext.host.set_language(&self.s.language);
        self.ext.host.load_all(&registry::extensions_dir(), &self.ext.reg);
        crate::theme_list::set_extra(&self.ext.host.themes());
        self.refresh_theme();
        self.ext.host.set_root(self.root.clone());
        let panels = self.ext.host.panels();
        for k in docked { if panels.iter().any(|p| p.key == k) { self.ext.host.dock(&k); } }
        self.ext_pump();
    }

    pub fn ext_root_changed(&mut self) { self.ext.host.set_root(self.root.clone()); }

    pub fn ext_fs_event(&mut self) { self.ext.fs_at = Some(Instant::now() + Duration::from_millis(400)); }

    /// Atende pedidos das extensões (rodar programas fora da thread da interface, status, campos…).
    pub fn ext_pump(&mut self) {
        for o in self.ext.host.take_outs() {
            match o {
                Out::Status(s) => self.status = s,
                Out::Error(e, m) => { self.status = tr_args("Extension {ext}: {msg}", &[("ext", &e), ("msg", &m)]); eprintln!("[ext {e}] {m}"); }
                Out::SetInput { key, id, value } => { self.ext.inputs.entry(key).or_default().insert(id, value); }
                Out::Resume { provider, id, dir } => self.resume_agent(&provider, &id, &dir),
                Out::OpenPanel(k) => self.ext_open(&k),
                Out::SetLanguage(id) => { self.s.language = id; self.status.clear(); self.save_settings(); self.ctx.request_repaint(); }
                Out::Exec { ext, call, program, args, cwd } => {
                    let (tx, wake) = (self.tx.clone(), self.wake.clone());
                    std::thread::spawn(move || {
                        let result = crate::ext::run_exec(&program, &args, &cwd, crate::ext::EXEC_TIMEOUT);
                        let _ = tx.send(Msg::ExtExec { ext, call, result });
                        wake();
                    });
                }
            }
        }
    }

    pub fn ext_msg_exec(&mut self, ext: &str, call: u64, result: &Value) {
        self.ext.host.resolve(ext, call, result);
        self.ext_pump();
    }

    /// Chamado a cada quadro: atualização automática dos painéis abertos.
    pub fn ext_tick(&mut self) {
        if self.ext.fs_at.is_some_and(|t| Instant::now() >= t) { self.ext.fs_at = None; self.ext.host.fs_changed(); }
        self.ext.host.tick();
        self.ext.host.pump_translations();
        self.ext_pump();
    }

    pub fn ext_open(&mut self, key: &str) {
        if self.root.is_none() && self.ext_needs_folder(key) { self.status(tr("Open a folder first")); return; }
        if self.ext.host.panels().iter().any(|p| p.key == key && p.tab) { self.modal = None; self.ext_dock(key); return; }
        self.modal = Some(Modal::Ext(key.to_string()));
        self.ext.host.open_panel(key);
        self.ext_pump();
    }

    /// Painéis de extensões que usam a pasta do projeto só funcionam com uma aberta.
    fn ext_needs_folder(&self, key: &str) -> bool {
        let ext = key.split_once('/').map_or(key, |k| k.0);
        self.ext.host.infos().iter().any(|i| i.manifest.id == ext && i.manifest.permissions.workspace)
    }

    pub fn ext_fetch(&mut self) {
        let link = self.ext.link.trim().to_string();
        if link.is_empty() || self.ext.fetching { return; }
        let local = std::path::PathBuf::from(link.strip_prefix("~/").map_or(link.clone(), |r| crate::platform::home_dir().join(r).to_string_lossy().into_owned()));
        if local.is_absolute() { self.ext_fetched(install::package_from_dir(&local)); return; }
        if let Err(e) = install::parse_link(&link) { self.ext.msg = e; return; }
        self.ext.fetching = true;
        self.ext.msg = tr("Downloading…").into();
        let (tx, wake) = (self.tx.clone(), self.wake.clone());
        std::thread::spawn(move || { let _ = tx.send(Msg::ExtFetched(install::fetch(&link))); wake(); });
    }

    pub fn ext_fetched(&mut self, r: Result<Package, String>) {
        self.ext.fetching = false;
        match r {
            Err(e) => self.ext.msg = e,
            Ok(pkg) => {
                let id = pkg.manifest.id.clone();
                if crate::ext::bundled::EXTENSIONS.iter().any(|b| b.id == id) {
                    self.ext.msg = tr_args("«{id}» is a built-in extension and cannot be replaced.", &[("id", &id)]); return;
                }
                // textos do manifesto na tela de consentimento (antes de instalar)
                let mut texts = crate::ext::literals::Literals::default();
                for t in [&pkg.manifest.name, &pkg.manifest.description].into_iter().chain(&pkg.manifest.modifies) { texts.add(t); }
                self.ext.host.translator.get_mut().add(&id, texts, pkg.manifest.language.clone());
                let previous = self.ext.reg.get(&id).and_then(|g| {
                    self.ext.host.infos().into_iter().find(|i| i.manifest.id == id && g.perms == i.manifest.permissions.key()).map(|i| i.manifest.permissions)
                });
                self.ext.msg.clear();
                self.ext.review = Some(Review { pkg, previous });
            }
        }
    }

    fn ext_install_accepted(&mut self) {
        let Some(r) = self.ext.review.take() else { return };
        let name = r.pkg.manifest.name.clone();
        match install::commit(&r.pkg, &mut self.ext.reg, &registry::extensions_dir()) {
            Ok(()) => { self.ext.link.clear(); self.load_extensions(); self.ext.msg = tr_args("«{name}» installed.", &[("name", &name)]); }
            Err(e) => self.ext.msg = tr_args("Failed to install: {e}", &[("e", &e)]),
        }
    }

    fn ext_uninstall(&mut self, id: &str) {
        match install::uninstall(id, &mut self.ext.reg, &registry::extensions_dir()) {
            Ok(()) => { self.load_extensions(); self.ext.msg = tr_args("«{id}» removed.", &[("id", &id)]); }
            Err(e) => self.ext.msg = tr_args("Failed to remove: {e}", &[("e", &e)]),
        }
    }

    // ---------------- barra superior ----------------
    pub fn ext_buttons(&mut self, ui: &mut egui::Ui) {
        let t = self.theme;
        for p in self.ext.host.panels() {
            if self.root.is_none() && self.ext_needs_folder(&p.key) { continue; }
            let Some(svg) = self.ext.host.asset(&p.ext, &p.icon) else { continue };
            let (rect, resp) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
            let resp = resp.on_hover_text(&p.tooltip).on_hover_cursor(egui::CursorIcon::PointingHand);
            let open = self.ext.host.open_key() == Some(p.key.as_str()) || self.ext.host.is_docked(&p.key);
            if open { ui.painter().rect_filled(rect, 5.0, t.c_select()); } else if resp.hovered() { ui.painter().rect_filled(rect, 5.0, t.c_hover()); }
            let tint = if open || resp.hovered() { t.c_fg() } else { t.c_dim() };
            crate::crisp::icon(ui, &format!("ext-btn-{}", p.key.replace('/', "-")), svg.into_bytes(), tint, rect.center(), 16.0);
            if resp.clicked() { self.ext_open(&p.key); }
        }
    }

    // ---------------- painel (popup) ----------------
    pub fn ext_window(&mut self, ctx: &egui::Context, key: &str, esc: bool, after: &mut crate::dialogs::After) {
        let title = self.ext.host.panels().into_iter().find(|p| p.key == key).map(|p| p.title).unwrap_or_else(|| key.to_string());
        let confirming = self.ext.confirm.is_some();
        let mut open = true;
        let mut events = Vec::new();
        egui::Window::new(&title).id(egui::Id::new(("ext-window", key))).order(egui::Order::Foreground).collapsible(false).resizable(true)
            .default_size([640.0, 680.0]).min_size([420.0, 320.0]).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).open(&mut open).show(ctx, |ui| events = self.ext_draw(ui, key));
        self.ext_dispatch(key, events);
        self.ext_confirm(ctx, esc);
        if !confirming && self.ext.confirm.is_none() && (esc || !open) {
            self.ext.host.close_panel();
            *after = crate::dialogs::After::Close;
        }
        if self.ext.host.needs_repaint() { ctx.request_repaint_after(Duration::from_millis(250)); }
    }

    /// Desenha o painel `key` em `ui` e devolve o que o usuário acionou.
    pub fn ext_draw(&mut self, ui: &mut egui::Ui, key: &str) -> Vec<UiEvent> {
        let t = self.theme;
        let mut inputs = self.ext.inputs.remove(key).unwrap_or_default();
        let tree = self.ext.host.render(key, &inputs);
        let mut events: Vec<UiEvent> = Vec::new();
        ui.add_enabled_ui(self.ext.confirm.is_none(), |ui| match &tree {
            Some(tree) => render::render(ui, tree, &mut inputs, t, &mut events),
            None => { ui.label(RichText::new(tr("This extension has not drawn anything yet.")).color(t.c_dim())); }
        });
        // campos digitados voltam à extensão antes do próximo evento; mudanças nos campos redesenham
        self.ext.inputs.entry(key.to_string()).or_default().extend(inputs);
        events
    }

    pub fn ext_dispatch(&mut self, key: &str, events: Vec<UiEvent>) {
        let inputs = if events.is_empty() { HashMap::new() } else { self.ext.inputs.get(key).cloned().unwrap_or_default() };
        for ev in events {
            if ev.confirm.is_some() { self.ext.confirm = Some((key.to_string(), ev)); }
            else { self.ext.host.event(key, &ev.action, &ev.payload, &inputs); }
        }
        self.ext_pump();
    }

    /// Confirmação de ações destrutivas.
    pub fn ext_confirm(&mut self, ctx: &egui::Context, esc: bool) {
        let t = self.theme;
        let Some((k, ev)) = self.ext.confirm.clone() else { return };
        let mut decision = None;
        egui::Window::new(tr("Confirm")).order(egui::Order::Tooltip).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).fixed_size([380.0, 0.0]).show(ctx, |ui| {
            ui.label(ev.confirm.clone().unwrap_or_default());
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.add(egui::Button::new(RichText::new(tr("Confirm")).strong().color(Color32::WHITE)).fill(t.c_err())).clicked() { decision = Some(true); }
                if ui.button(tr("Cancel")).clicked() { decision = Some(false); }
            });
        });
        if esc && decision.is_none() { decision = Some(false); }
        match decision {
            Some(true) => { self.ext.confirm = None; let inp = self.ext.inputs.get(&k).cloned().unwrap_or_default(); self.ext.host.event(&k, &ev.action, &ev.payload, &inp); self.ext_pump(); }
            Some(false) => self.ext.confirm = None,
            None => {}
        }
    }

    // ---------------- consentimento ----------------
    pub fn ext_review_window(&mut self, ctx: &egui::Context) {
        let Some(r) = self.ext.review.as_ref() else { return };
        let t = self.theme;
        let m = r.pkg.manifest.clone();
        let source = r.pkg.source.clone();
        let ignored = r.pkg.ignored;
        let added = r.previous.as_ref().map(|old| m.permissions.added_vs(old));
        let lines = m.permissions.lines();
        let mut shown = |text: &str| self.ext.host.translator.get_mut().shown(&m.id, text);
        let (name, description) = (shown(&m.name), shown(&m.description));
        let modifies: Vec<String> = m.modifies.iter().map(|l| shown(l)).collect();
        let risk = m.permissions.max_risk();
        let mut decision = None;
        egui::Area::new(egui::Id::new("review-backdrop")).order(egui::Order::Foreground).fixed_pos(egui::Pos2::ZERO).show(ctx, |ui| {
            let rc = ctx.screen_rect();
            ui.painter().rect_filled(rc, 0.0, Color32::from_black_alpha(150));
            ui.allocate_rect(rc, Sense::click_and_drag());
        });
        egui::Window::new(tr("Install extension")).order(egui::Order::Tooltip).collapsible(false).resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0]).fixed_size([560.0, 0.0]).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&name).size(18.0).strong().color(t.c_accent()));
                    ui.label(RichText::new(format!("v{}", m.version)).color(t.c_dim()));
                    if !m.author.is_empty() { ui.label(RichText::new(tr_args("by {author}", &[("author", &m.author)])).color(t.c_dim())); }
                });
                if !m.description.is_empty() { ui.label(&description); }
                ui.label(RichText::new(tr_args("Source: {source}", &[("source", &source)])).size(12.0).color(t.c_dim()));
                if let Some(a) = &added {
                    ui.add_space(6.0);
                    let txt = if a.is_empty() { tr("Update: the permissions stay the same.").to_string() } else { tr_args("Update: it now also wants to {list}.", &[("list", &a.join(", "))]) };
                    ui.label(RichText::new(txt).color(if a.is_empty() { t.c_dim() } else { t.c_warn() }).strong());
                }
                ui.add_space(8.0);
                ui.label(RichText::new(tr("WHAT IT CHANGES IN CED")).size(11.0).color(t.c_dim()));
                for l in &modifies { ui.label(format!("•  {l}")); }
                if !m.themes.is_empty() {
                    ui.horizontal_wrapped(|ui| for s in &m.themes { crate::dialogs::swatch(ui, &s.name, &s.colors.each_ref().map(String::as_str), false); });
                }
                ui.add_space(8.0);
                ui.label(RichText::new(tr("PERMISSIONS IT ASKS FOR")).size(11.0).color(t.c_dim()));
                for l in &lines {
                    let (c, mark) = match l.risk { Risk::Danger => (t.c_err(), "⚠"), Risk::Warn => (t.c_warn(), "●"), Risk::Info => (t.c_dim(), "○") };
                    egui::Frame::new().fill(mixc(t.bg, t.fg, 0.05)).corner_radius(5.0).inner_margin(egui::Margin::symmetric(8, 5)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new(format!("{mark}  {}", both(&l.text, &l.original))).color(if l.risk == Risk::Info { t.c_fg() } else { c }));
                    });
                }
                ui.add_space(8.0);
                ui.label(RichText::new(tr("Extensions are code that runs on your computer. Only install from people you trust; it cannot do anything that is not listed above.")).size(11.5).color(t.c_dim()));
                if ignored > 0 { ui.label(RichText::new(tr_args("{n} file(s) from the repository were ignored (only code, icon and texts are installed).", &[("n", &ignored)])).size(11.0).color(t.c_dim())); }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let (label, fill) = if risk == Risk::Danger { (tr("Install anyway"), t.c_err()) } else { (tr("Accept and install"), t.c_accent()) };
                    if ui.add(egui::Button::new(RichText::new(label).strong().color(if risk == Risk::Danger { Color32::WHITE } else { t.c_bg() })).fill(fill)).clicked() { decision = Some(true); }
                    if ui.button(tr("Refuse")).clicked() { decision = Some(false); }
                });
            });
        if ctx.input(|i| i.key_pressed(Key::Escape)) { decision = Some(false); }
        match decision {
            Some(true) => self.ext_install_accepted(),
            Some(false) => { self.ext.review = None; self.ext.msg = tr("Installation refused: nothing was written.").into(); }
            None => {}
        }
    }

    // ---------------- lista em Ajustes ----------------
    pub fn ext_settings_section(&mut self, ui: &mut egui::Ui) {
        let t = self.theme;
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("EXTENSIONS")).size(11.0).color(t.c_dim()));
            if ui.small_button(tr("Reload")).clicked() { self.load_extensions(); }
            if ui.small_button(tr("Open folder")).clicked() {
                let d = registry::extensions_dir();
                let _ = crate::fsops::ensure_dir(&d);
                crate::platform::open_external(&d.to_string_lossy());
            }
        });
        ui.horizontal(|ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut self.ext.link).hint_text(tr("Repository link (github.com, gitlab.com, codeberg.org…) or a folder")).desired_width(430.0));
            let go = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if ui.add_enabled(!self.ext.fetching && !self.ext.link.trim().is_empty(), egui::Button::new(tr("Install"))).clicked() || go { self.ext_fetch(); }
        });
        if !self.ext.msg.is_empty() { ui.label(RichText::new(&self.ext.msg).size(12.0).color(t.c_accent2())); }
        let mut remove = None;
        for i in self.ext.host.infos() {
            let shown = |text: &str| if i.bundled { tr(text).to_string() } else { self.ext.host.translator.borrow_mut().shown(&i.manifest.id, text) };
            let (name, description) = (shown(&i.manifest.name), shown(&i.manifest.description));
            egui::Frame::new().fill(mixc(t.bg, t.fg, 0.04)).corner_radius(6.0).inner_margin(egui::Margin::symmetric(10, 6)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&name).strong());
                    ui.label(RichText::new(format!("v{}", i.manifest.version)).size(11.0).color(t.c_dim()));
                    let (txt, c) = match &i.state {
                        State::Active => (if i.bundled { tr("built-in").to_string() } else { tr("active").to_string() }, col(t.str_)),
                        State::Failed(e) => (tr_args("error: {e}", &[("e", &e)]), t.c_err()),
                        State::Blocked(e) => (tr_args("blocked: {e}", &[("e", &tr(e))]), t.c_warn()),
                    };
                    ui.label(RichText::new(txt).size(11.5).color(c));
                    if !i.bundled {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button(tr("Remove")).clicked() { remove = Some(i.manifest.id.clone()); }
                        });
                    }
                });
                if !i.manifest.description.is_empty() {
                    ui.label(RichText::new(&description).size(11.5).color(t.c_dim()));
                }
                for l in i.manifest.permissions.lines() {
                    let c = match l.risk { Risk::Danger => t.c_err(), Risk::Warn => t.c_warn(), Risk::Info => t.c_dim() };
                    ui.label(RichText::new(format!("   {}", both(&l.text, &l.original))).size(11.0).color(c));
                }
                if let Some(g) = self.ext.reg.get(&i.manifest.id) { ui.label(RichText::new(tr_args("   source: {source}", &[("source", &g.source)])).size(11.0).color(with_alpha(t.c_dim(), 0.9))); }
            });
        }
        if let Some(id) = remove { self.ext_uninstall(&id); }
    }
}
