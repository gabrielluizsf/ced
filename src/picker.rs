//! Janela de abrir pasta e de abrir arquivo: navegar com o mouse, com setas de voltar, avançar e subir.
use crate::app::{App, Modal};
use crate::dialogs::After;
use crate::i18n::tr;
use crate::svgicons::{self, Icon};
use eframe::egui::{self, Align2, FontId, Pos2, RichText, Sense, Ui, Vec2};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const ROW: f32 = 26.0;
/// De quanto em quanto tempo a lista é relida, para mostrar o que mudou no disco.
const FRESH: Duration = Duration::from_secs(2);

pub struct Entry { pub name: String, pub path: PathBuf, pub dir: bool }

pub struct PickerState {
    pub cwd: PathBuf,
    /// Escolher um arquivo; se não, uma pasta.
    pub files: bool,
    pub hidden: bool,
    back: Vec<PathBuf>,
    forward: Vec<PathBuf>,
    list: Vec<Entry>,
    read: Option<Instant>,
}

impl PickerState {
    pub fn new(cwd: PathBuf, files: bool) -> PickerState { PickerState { cwd, files, hidden: false, back: vec![], forward: vec![], list: vec![], read: None } }

    pub fn go(&mut self, to: PathBuf) {
        if to == self.cwd { return; }
        self.back.push(std::mem::replace(&mut self.cwd, to));
        self.forward.clear();
        self.read = None;
    }

    pub fn go_back(&mut self) { if let Some(p) = self.back.pop() { self.forward.push(std::mem::replace(&mut self.cwd, p)); self.read = None; } }

    pub fn go_forward(&mut self) { if let Some(p) = self.forward.pop() { self.back.push(std::mem::replace(&mut self.cwd, p)); self.read = None; } }

    fn refresh(&mut self) {
        if self.read.is_some_and(|t| t.elapsed() < FRESH) { return; }
        self.list = list(&self.cwd, self.hidden, self.files);
        self.read = Some(Instant::now());
    }
}

/// Pasta acima de `p`. No Windows, a raiz de um drive sobe para a lista de drives (caminho vazio).
pub fn parent(p: &Path) -> Option<PathBuf> {
    if p.as_os_str().is_empty() { return None; }
    match p.parent() {
        Some(x) if !x.as_os_str().is_empty() => Some(x.to_path_buf()),
        _ => if cfg!(windows) { Some(PathBuf::new()) } else { None },
    }
}

/// O que há em `dir`: pastas primeiro, sem diferenciar maiúsculas. Caminho vazio = drives no Windows.
pub fn list(dir: &Path, hidden: bool, files: bool) -> Vec<Entry> {
    if dir.as_os_str().is_empty() {
        if !cfg!(windows) { return list(Path::new("/"), hidden, files); }
        return (b'A'..=b'Z').map(|c| c as char).map(|c| Entry { name: format!("{c}:"), path: PathBuf::from(format!("{c}:\\")), dir: true }).filter(|e| e.path.exists()).collect();
    }
    let mut v: Vec<Entry> = std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| {
        let name = e.file_name().to_string_lossy().into_owned();
        if !hidden && name.starts_with('.') { return None; }
        let (path, mut kind) = (e.path(), e.file_type().ok()?);
        if kind.is_symlink() { kind = std::fs::metadata(&path).ok()?.file_type(); }
        // só arquivos comuns: um canal ou dispositivo travaria a abertura
        (kind.is_dir() || files && kind.is_file()).then(|| Entry { name, path, dir: kind.is_dir() })
    }).collect();
    v.sort_by_cached_key(|e| (!e.dir, e.name.to_lowercase()));
    v
}

fn arrow(ui: &mut Ui, icon: Icon, tip: &str, t: &crate::theme::Theme, on: bool) -> bool {
    ui.add_enabled_ui(on, |ui| svgicons::sized_button(ui, icon, tip, t, false, 30.0, 17.0)).inner.clicked() && on
}

impl App {
    pub fn open_folder_dialog(&mut self) {
        let start = self.root.clone().or_else(|| self.s.recent.first().and_then(|r| Path::new(r).parent().map(|p| p.to_string_lossy().into_owned())));
        self.show_picker(start, false);
    }

    /// Começa na pasta do arquivo aberto.
    pub fn open_file_dialog(&mut self) {
        let start = self.docs.get(self.active).map(|d| crate::platform::dir_name(&d.path)).filter(|p| Path::new(p).is_dir()).or_else(|| self.root.clone());
        self.show_picker(start, true);
    }

    fn show_picker(&mut self, start: Option<String>, files: bool) {
        let start = start.map(PathBuf::from).filter(|p| p.is_dir()).unwrap_or_else(crate::platform::home_dir);
        self.modal = Some(Modal::Pick(PickerState::new(start, files)));
    }

    /// Sem projeto aberto, a pasta do arquivo vira o projeto, como em `ced ARQUIVO`.
    pub fn open_picked(&mut self, path: &Path) {
        let full = crate::settings::canonical(&path.to_string_lossy());
        if self.root.is_none() { self.set_root(&crate::platform::dir_name(&full)); }
        self.open_doc(&full);
    }

    pub fn picker_window(&mut self, ctx: &egui::Context, st: &mut PickerState, esc: bool, after: &mut After) {
        let t = self.theme;
        st.refresh();
        let screen = ctx.screen_rect().size();
        let size = Vec2::new((screen.x * 0.8).min(900.0), (screen.y * 0.86 - 40.0).min(860.0));
        let title = if st.files { tr("Open file") } else { tr("Open folder") };
        egui::Window::new(title).order(egui::Order::Foreground).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).fixed_size(size).show(ctx, |ui| {
            let mut to = None;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if arrow(ui, Icon::ArrowLeft, tr("Back"), t, !st.back.is_empty()) { st.go_back(); }
                if arrow(ui, Icon::ArrowRight, tr("Forward"), t, !st.forward.is_empty()) { st.go_forward(); }
                let up = parent(&st.cwd);
                if arrow(ui, Icon::ArrowUp, tr("Up"), t, up.is_some()) { to = up; }
                if arrow(ui, Icon::Home, tr("Home"), t, true) { to = Some(crate::platform::home_dir()); }
                ui.add_space(6.0);
                ui.add(egui::Label::new(RichText::new(st.cwd.to_string_lossy()).size(13.0).color(t.c_dim())).selectable(false).truncate());
            });
            ui.separator();
            let height = (ui.available_height() - 48.0).max(ROW * 3.0);
            ui.spacing_mut().item_spacing.y = 1.0;
            // cada pasta com a sua rolagem: entrar numa começa do topo
            egui::ScrollArea::vertical().id_salt(&st.cwd).max_height(height).min_scrolled_height(height).auto_shrink([false, false]).show_rows(ui, ROW, st.list.len().max(1), |ui, rows| {
                if st.list.is_empty() { ui.label(RichText::new(if st.files { tr("(empty folder)") } else { tr("(no subfolders)") }).color(t.c_dim())); }
                for e in st.list.get(rows).unwrap_or_default() {
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), Sense::click());
                    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                    if resp.hovered() { ui.painter().rect_filled(rect, 4.0, t.c_hover()); }
                    let path = e.path.to_string_lossy();
                    let kind = crate::icons::kind_for(&path, e.dir, false);
                    crate::file_icons::paint(ui, egui::Rect::from_center_size(Pos2::new(rect.left() + 14.0, rect.center().y), Vec2::splat(16.0)), &path, kind, t, 0.0);
                    ui.painter().with_clip_rect(rect.intersect(ui.clip_rect())).text(Pos2::new(rect.left() + 30.0, rect.center().y), Align2::LEFT_CENTER, &e.name, FontId::proportional(13.5), t.c_fg());
                    if !resp.clicked() { continue; }
                    let p = e.path.clone();
                    if e.dir { to = Some(p); } else { *after = After::Run(Box::new(move |a: &mut App| a.open_picked(&p))); }
                }
            });
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.separator();
            ui.horizontal(|ui| {
                if !st.files {
                    let ok = !st.cwd.as_os_str().is_empty() && st.cwd.is_dir();
                    if ui.add_enabled(ok, egui::Button::new(RichText::new(tr("Open this folder")).strong().color(t.c_bg())).fill(t.c_accent())).clicked() {
                        let p = st.cwd.to_string_lossy().into_owned();
                        *after = After::Run(Box::new(move |a: &mut App| a.set_root(&p)));
                    }
                }
                if ui.button(tr("Cancel")).clicked() || esc { *after = After::Close; }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.checkbox(&mut st.hidden, if st.files { tr("Show hidden files") } else { tr("Show hidden folders") }).changed() { st.read = None; }
                });
            });
            if let Some(p) = to { st.go(p); }
        });
    }
}

#[cfg(test)]
#[path = "picker_tests.rs"]
mod tests;
