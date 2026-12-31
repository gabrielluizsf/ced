//! Painéis principais: barra superior, status, árvore, abas, boas-vindas, terminais e o laço `update`.
use crate::app::*;
use crate::i18n::{tr, tr_args};
use crate::keymap;
use crate::md;
use crate::{titlebar, window_edges};
use crate::svgicons::{self, Icon};
use crate::term_layout::{Node, SplitDir};
use crate::theme::with_alpha;
use eframe::egui::{self, Align, Align2, FontId, Key, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use std::collections::HashMap;
use std::time::Duration;

/// Remove (e informa) uma tecla pressionada com exatamente estes modificadores.
pub fn take_key(ctx: &egui::Context, key: Key, ctrl: bool, shift: bool, alt: bool) -> bool {
    ctx.input_mut(|i| {
        let before = i.events.len();
        i.events.retain(|e| !matches!(e, egui::Event::Key { key: k, pressed: true, modifiers: m, .. } if *k == key && m.ctrl == ctrl && m.shift == shift && m.alt == alt));
        i.events.len() != before
    })
}

/// Shift+Delete. No Windows o egui o entrega como "recortar", o atalho antigo do sistema.
fn shift_delete(ctx: &egui::Context) -> bool {
    take_key(ctx, Key::Delete, false, true, false) || (cfg!(windows) && ctx.input_mut(|i| {
        if !i.modifiers.shift || i.modifiers.ctrl { return false; }
        let before = i.events.len();
        i.events.retain(|e| !matches!(e, egui::Event::Cut));
        i.events.len() != before
    }))
}

enum TreeAct { Import(String), Drag(crate::tree_drag::Act), Activate(String, bool), Select(String), New(bool), Rename, Delete }

struct Row { path: String, name: String, is_dir: bool, depth: usize, expanded: bool, kind: crate::icons::Kind }

#[derive(Default)]
pub struct TermActs { pub split: Option<(i32, SplitDir)>, pub close: Option<i32>, pub focus: Option<i32>, pub mv: Option<(i32, i32, SplitDir, bool)> }

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.tick();
        self.screen_tick(ctx);
        if self.need_title {
            let t = titlebar::window_title(self.root.as_deref());
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(t));
            self.need_title = false;
        }
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        if self.focus_prev && !focused { self.save_all(); }
        self.focus_prev = focused;
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_close {
            self.save_all();
            let jobs = self.all_jobs();
            if !jobs.is_empty() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.modal = Some(Modal::Confirm { msg: App::jobs_msg(&jobs, tr("Close the editor")), ok: tr("Close anyway").into(), danger: true, action: ConfirmAction::QuitWithJobs });
            }
        }
        self.handle_shortcuts(ctx);
        if ctx.input(|i| i.pointer.button_pressed(egui::PointerButton::Extra1)) { self.nav_back(); }

        self.ui_top(ctx);
        self.ui_status(ctx);
        if self.root.is_some() {
            if self.term_visible { self.ui_terminal(ctx); }
            self.ui_tree(ctx);
            self.drop_elsewhere(ctx);
        }
        egui::CentralPanel::default().frame(egui::Frame::new().fill(self.theme.c_bg())).show(ctx, |ui| {
            if self.root.is_none() { self.ui_welcome(ui); } else { self.ui_main(ui); }
        });
        self.ui_popups(ctx);
        self.ui_search(ctx);
        self.ui_modal(ctx);
        self.ext_review_window(ctx);
        window_edges::paint(ctx, self.theme);

        if self.root.is_none() && self.modal.is_none() { crate::motion::animate(ctx); }
        else if self.needs_repaint_soon() { ctx.request_repaint_after(Duration::from_millis(60)); }
    }

    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) { window_edges::take_resize_press(ctx, raw); }

    // a cor do tema, para nenhuma outra aparecer nas beiradas ao redimensionar
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] { self.theme.c_bg().to_normalized_gamma_f32() }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) { self.save_all(); }
}

impl App {
    pub fn orb_phase(&self) -> f32 { self.icon_phase_t0.elapsed().as_secs_f32() * 1.1 }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if self.capturing.is_some() { return; }
        if self.modal.is_some() && !matches!(self.modal, Some(Modal::Settings)) { return; }
        let in_term = self.focus == Focus::Term;
        let events = ctx.input(|i| i.events.clone());
        for ev in events {
            let egui::Event::Key { key, pressed: true, modifiers, repeat: false, .. } = ev else { continue };
            for c in keymap::CMDS.iter().filter(|c| !c.fixed) {
                if !self.keys.matches(c.id, key, &modifiers) { continue; }
                if in_term && !c.global { continue; }
                if self.search.open && c.id != "search" { continue; }
                take_key(ctx, key, modifiers.ctrl, modifiers.shift, modifiers.alt);
                if c.id == "search" && self.search.open { self.search_close(); } else { self.run_command(c.id); }
                break;
            }
        }
        // atalhos do explorador
        if self.focus == Focus::Tree && !ctx.wants_keyboard_input() && self.root.is_some() {
            if take_key(ctx, Key::F2, false, false, false) { self.tree_rename(); }
            if take_key(ctx, Key::Delete, false, false, false) || shift_delete(ctx) { self.tree_delete(); }
        }
    }

    pub(crate) fn ui_top(&mut self, ctx: &egui::Context) {
        let t = self.theme;
        egui::TopBottomPanel::top("top").frame(egui::Frame::new().fill(t.c_panel()).inner_margin(egui::Margin::symmetric(10, 6)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
                    crate::orb::paint(ui.painter(), r, self.orb_phase(), t, 1.0);
                    let brand = ui.add(egui::Label::new(RichText::new("CED").strong().size(15.0).color(t.c_accent())).selectable(false));
                    titlebar::drag_region(ui, r.union(brand.rect), "titlebar-brand");
                    ui.add_space(8.0);
                    if svgicons::button(ui, Icon::FileOpen, &tr_args("Open file  ({key})", &[("key", &keymap::label(self.keys.accel("open_file")))]), t, false).clicked() { self.open_file_dialog(); }
                    if svgicons::button(ui, Icon::FolderOpen, &tr_args("Open folder  ({key})", &[("key", &keymap::label(self.keys.accel("open_folder")))]), t, false).clicked() { self.open_folder_dialog(); }
                    if self.root.is_some() {
                        if svgicons::button(ui, Icon::Flask, tr("Test"), t, false).clicked() { self.do_test_click(); }
                        if svgicons::primary(ui, Icon::Play, &tr_args("Run  ({key})", &[("key", &keymap::label(self.keys.accel("run")))]), t).clicked() { self.do_run(false); }
                    }
                    self.ext_buttons(ui);
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        titlebar::window_buttons(ui, t);
                        if svgicons::button(ui, Icon::Sliders, tr("Settings and shortcuts"), t, false).clicked() { self.modal = Some(Modal::Settings); }
                        let r = svgicons::theme_button(ui, tr("Theme"), t);
                        let pid = egui::Id::new("theme-popup");
                        if r.clicked() { ui.memory_mut(|m| m.toggle_popup(pid)); }
                        egui::popup::popup_below_widget(ui, pid, &r, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
                            ui.set_width(3.0 * 86.0 + 2.0 * 8.0);
                            ui.label(RichText::new(tr("THEME")).size(11.0).color(t.c_dim()));
                            ui.add_space(2.0);
                            egui::ScrollArea::vertical().max_height(372.0).show(ui, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = Vec2::splat(8.0);
                                    for th in crate::theme_list::all() {
                                        if crate::dialogs::theme_swatch(ui, th, th.id == self.theme.id).clicked() {
                                            self.set_theme(th.id);
                                            ui.memory_mut(|m| m.close_popup());
                                        }
                                    }
                                });
                            });
                        });
                        self.update_button(ui);
                        titlebar::free_area(ui, t, &titlebar::window_title(self.root.as_deref()), 6.0);
                    });
                });
            });
    }

    fn do_test_click(&mut self) { self.do_test(); }

    fn ui_status(&mut self, ctx: &egui::Context) {
        let t = self.theme;
        let (err, warn, lang_name, pos) = match self.docs.get(self.active) {
            Some(d) => {
                let (e, w) = d.counts();
                (e, w, crate::lang::detect(&d.path).map(|l| l.name).unwrap_or_else(|| tr("Text")), Some((d.cursor.0 + 1, d.cursor.1 + 1)))
            }
            None => (0, 0, "", None),
        };
        egui::TopBottomPanel::bottom("status").frame(egui::Frame::new().fill(t.c_panel()).inner_margin(egui::Margin::symmetric(10, 3)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                    let c = r.center();
                    let d = 4.5;
                    ui.painter().add(egui::Shape::convex_polygon(vec![Pos2::new(c.x, c.y - d), Pos2::new(c.x + d, c.y), Pos2::new(c.x, c.y + d), Pos2::new(c.x - d, c.y)], t.c_accent(), Stroke::NONE));
                    ui.label(RichText::new(if self.status.is_empty() { tr("Ready").to_uppercase() } else { self.status.to_uppercase() }).size(11.5).color(t.c_dim()));
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        if let Some((l, c)) = pos { ui.label(RichText::new(format!("Ln {l}, Col {c}")).size(11.5).color(t.c_dim())); }
                        if !lang_name.is_empty() { ui.label(RichText::new(lang_name).size(11.5).color(t.c_accent2())); }
                        if warn > 0 { ui.label(RichText::new(tr_args("{n} warning(s)", &[("n", &warn)])).size(11.5).color(t.c_warn())); }
                        if err > 0 { ui.label(RichText::new(tr_args("{n} error(s)", &[("n", &err)])).size(11.5).color(t.c_err())); }
                        self.ext_status_items(ui);
                    });
                });
            });
    }

    // ---------------- árvore ----------------
    fn flatten(&mut self, dir: &str, depth: usize, out: &mut Vec<Row>) {
        self.load_dir(dir);
        let entries = self.tree_cache.get(dir).cloned().unwrap_or_default();
        for e in entries {
            let expanded = e.is_dir && self.expanded.contains(&e.path);
            let kind = if e.is_dir { if expanded { crate::icons::Kind::FolderOpen } else { crate::icons::Kind::Folder } } else { e.kind };
            out.push(Row { path: e.path.clone(), name: e.name, is_dir: e.is_dir, depth, expanded, kind });
            if expanded { self.flatten(&e.path, depth + 1, out); }
        }
    }

    fn ui_tree(&mut self, ctx: &egui::Context) {
        let t = self.theme;
        let Some(root) = self.root.clone() else { return };
        let mut rows = Vec::new();
        self.flatten(&root, 0, &mut rows);
        let mut acts: Vec<TreeAct> = Vec::new();
        let phase = self.orb_phase();
        let resp = egui::SidePanel::left("tree").resizable(true).default_width(250.0).width_range(160.0..=620.0)
            .frame(egui::Frame::new().fill(t.c_panel())).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(8.0);
                    ui.label(RichText::new(crate::platform::file_name(&root).to_uppercase()).size(11.5).strong().color(t.c_accent()));
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        if svgicons::sized_button(ui, Icon::FolderPlus, tr("New folder"), t, false, 24.0, 15.0).clicked() { acts.push(TreeAct::New(true)); }
                        if svgicons::sized_button(ui, Icon::FilePlus, tr("New file"), t, false, 24.0, 15.0).clicked() { acts.push(TreeAct::New(false)); }
                    });
                });
                ui.separator();
                egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let mut targets = Vec::with_capacity(rows.len());
                    for row in &rows {
                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 22.0), Sense::click_and_drag());
                        crate::tree_drag::source(&resp, &row.path);
                        targets.push(crate::tree_drag::Target { rect, path: row.path.clone(), is_dir: row.is_dir, expanded: row.expanded });
                        let selected = self.tree_sel.as_deref() == Some(row.path.as_str());
                        if selected { ui.painter().rect_filled(rect, 0.0, t.c_select()); }
                        else if resp.hovered() { ui.painter().rect_filled(rect, 0.0, t.c_hover()); }
                        let x = rect.left() + 8.0 + row.depth as f32 * 14.0;
                        if row.is_dir {
                            let c = Pos2::new(x + 4.0, rect.center().y);
                            let pts = if row.expanded { vec![Pos2::new(c.x - 4.0, c.y - 2.5), Pos2::new(c.x + 4.0, c.y - 2.5), Pos2::new(c.x, c.y + 3.0)] }
                                      else { vec![Pos2::new(c.x - 2.5, c.y - 4.0), Pos2::new(c.x + 3.0, c.y), Pos2::new(c.x - 2.5, c.y + 4.0)] };
                            ui.painter().add(egui::Shape::convex_polygon(pts, t.c_dim(), Stroke::NONE));
                        }
                        crate::file_icons::paint(ui, Rect::from_center_size(Pos2::new(x + 20.0, rect.center().y), Vec2::splat(16.0)), &row.path, row.kind, t, phase);
                        ui.painter().text(Pos2::new(x + 34.0, rect.center().y), Align2::LEFT_CENTER, &row.name, FontId::proportional(13.5),
                            if selected { t.c_fg() } else { with_alpha(t.c_fg(), 0.88) });
                        if resp.clicked() { acts.push(TreeAct::Activate(row.path.clone(), row.is_dir)); }
                        resp.context_menu(|ui| {
                            acts.push(TreeAct::Select(row.path.clone()));
                            if ui.button(tr("New file")).clicked() { acts.push(TreeAct::New(false)); ui.close_menu(); }
                            if ui.button(tr("New folder")).clicked() { acts.push(TreeAct::New(true)); ui.close_menu(); }
                            ui.separator();
                            if ui.button(tr("Rename  (F2)")).clicked() { acts.push(TreeAct::Rename); ui.close_menu(); }
                            if ui.button(tr("Delete  (Del)")).clicked() { acts.push(TreeAct::Delete); ui.close_menu(); }
                        });
                    }
                    let rest = ui.available_size().max(Vec2::new(10.0, 40.0));
                    let (_, bg) = ui.allocate_exact_size(rest, Sense::click());
                    acts.extend(crate::tree_drag::over(ui, &targets, &root, t).map(TreeAct::Drag));
                    acts.extend(crate::tree_drag::outside(ui, &targets, &root, self.dropped.is_some(), t).map(TreeAct::Import));
                    bg.context_menu(|ui| {
                        if ui.button(tr("New file")).clicked() { self.tree_sel = None; acts.push(TreeAct::New(false)); ui.close_menu(); }
                        if ui.button(tr("New folder")).clicked() { self.tree_sel = None; acts.push(TreeAct::New(true)); ui.close_menu(); }
                    });
                });
            });
        if resp.response.contains_pointer() && ctx.input(|i| i.pointer.any_pressed()) { self.focus = Focus::Tree; }
        // teclado do explorador: setas e Enter
        if self.focus == Focus::Tree && self.modal.is_none() && !ctx.wants_keyboard_input() {
            let cur = self.tree_sel.as_ref().and_then(|s| rows.iter().position(|r| &r.path == s));
            if take_key(ctx, Key::ArrowDown, false, false, false) {
                let n = cur.map(|c| (c + 1).min(rows.len().saturating_sub(1))).unwrap_or(0);
                if let Some(r) = rows.get(n) { acts.push(TreeAct::Select(r.path.clone())); }
            }
            if take_key(ctx, Key::ArrowUp, false, false, false) {
                let n = cur.map(|c| c.saturating_sub(1)).unwrap_or(0);
                if let Some(r) = rows.get(n) { acts.push(TreeAct::Select(r.path.clone())); }
            }
            if take_key(ctx, Key::ArrowRight, false, false, false) { if let Some(r) = cur.and_then(|c| rows.get(c)) { if r.is_dir { self.expanded.insert(r.path.clone()); } } }
            if take_key(ctx, Key::ArrowLeft, false, false, false) { if let Some(r) = cur.and_then(|c| rows.get(c)) { if r.is_dir { self.expanded.remove(&r.path); } } }
            if take_key(ctx, Key::Enter, false, false, false) { if let Some(r) = cur.and_then(|c| rows.get(c)) { acts.push(TreeAct::Activate(r.path.clone(), r.is_dir)); } }
        }
        for a in acts {
            match a {
                TreeAct::Drag(crate::tree_drag::Act::Open(p)) => { self.expanded.insert(p); }
                TreeAct::Drag(crate::tree_drag::Act::Move { from, dir }) => self.ask_move(vec![from], dir, false),
                TreeAct::Import(dir) => self.import_dropped(dir),
                TreeAct::Select(p) => self.tree_sel = Some(p),
                TreeAct::Activate(p, is_dir) => {
                    self.tree_sel = Some(p.clone());
                    if is_dir { if !self.expanded.remove(&p) { self.expanded.insert(p); } } else { self.open_doc(&p); if self.ext_front().is_none() { self.focus = Focus::Editor; } }
                }
                TreeAct::New(d) => self.tree_new(d),
                TreeAct::Rename => self.tree_rename(),
                TreeAct::Delete => self.tree_delete(),
            }
        }
    }

    // ---------------- boas-vindas ----------------
    pub(crate) fn ui_welcome(&mut self, ui: &mut egui::Ui) {
        let t = self.theme;
        let rect = ui.max_rect();
        let mut open: Option<String> = None;
        let mut remove: Option<String> = None;
        let (mut want_open, mut want_file) = (false, false);
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(Rect::from_center_size(rect.center(), Vec2::new(rect.width().min(520.0), rect.height()))), |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space((rect.height() * 0.08).max(10.0));
                let (r, _) = ui.allocate_exact_size(Vec2::splat(180.0), Sense::hover());
                crate::orb::paint(ui.painter(), r, self.orb_phase(), t, 4.0);
                ui.add_space(8.0);
                ui.label(RichText::new(tr("SYSTEM ONLINE")).size(11.0).color(t.c_accent()));
                ui.label(RichText::new("CED").size(52.0).strong().color(t.c_fg()));
                ui.label(RichText::new(crate::brand::MOTTO).size(14.0).color(t.c_dim()));
                ui.add_space(8.0);
                crate::tags::show(ui, t, &crate::brand::TAGS);
                ui.add_space(16.0);
                let (row, _) = ui.allocate_exact_size(Vec2::new(372.0, 40.0), Sense::hover());
                for (k, (icon, text)) in [(Icon::FileOpen, tr("Open file")), (Icon::FolderOpen, tr("Open folder"))].into_iter().enumerate() {
                    let rect = Rect::from_min_size(row.min + Vec2::new(k as f32 * 192.0, 0.0), Vec2::new(180.0, 40.0));
                    let resp = ui.interact(rect, ui.id().with(("welcome-open", k)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                    ui.painter().rect_filled(rect, 6.0, if resp.hovered() { crate::theme::mixc(t.accent, t.fg, 0.2) } else { t.c_accent() });
                    svgicons::paint(ui, Rect::from_center_size(Pos2::new(rect.left() + 34.0, rect.center().y), Vec2::splat(20.0)), icon, t.c_bg(), 20.0);
                    ui.painter().text(Pos2::new(rect.left() + 56.0, rect.center().y), Align2::LEFT_CENTER, text, FontId::proportional(15.0), t.c_bg());
                    if resp.clicked() { if k == 0 { want_file = true; } else { want_open = true; } }
                }
                ui.add_space(18.0);
                if !self.s.recent.is_empty() {
                    ui.label(RichText::new(tr("RECENT")).size(11.0).color(t.c_dim()));
                    ui.add_space(4.0);
                    for r in self.s.recent.clone() {
                        ui.horizontal(|ui| {
                            // só o nome; o caminho aparece ao passar o mouse, para distinguir pastas de mesmo nome
                            let btn = ui.add(egui::Button::new(RichText::new(crate::platform::file_name(&r)).size(13.0)).frame(false).min_size(Vec2::new(440.0, 24.0))).on_hover_text(&r);
                            if btn.clicked() { open = Some(r.clone()); }
                            if svgicons::sized_button(ui, Icon::X, tr("Remove from the list"), t, false, 22.0, 11.0).clicked() { remove = Some(r.clone()); }
                        });
                    }
                }
            });
        });
        if want_open { self.open_folder_dialog(); }
        if want_file { self.open_file_dialog(); }
        if let Some(r) = remove { self.s.remove_recent(&r); self.save_settings(); }
        if let Some(r) = open {
            if std::path::Path::new(&r).is_dir() { self.set_root(&r); } else { self.s.remove_recent(&r); self.save_settings(); self.status(tr("The folder no longer exists")); }
        }
    }

    // ---------------- abas + conteúdo ----------------
    fn ui_main(&mut self, ui: &mut egui::Ui) {
        let t = self.theme;
        let mut activate: Option<usize> = None;
        let mut close: Option<usize> = None;
        let (ext_tabs, front) = (self.ext_tab_list(), self.ext_front());
        let mut ext_act = None;
        if !self.docs.is_empty() || !ext_tabs.is_empty() {
            egui::Frame::new().fill(t.c_panel()).show(ui, |ui| {
                egui::ScrollArea::horizontal().id_salt("tabs").auto_shrink([false, true]).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        for (i, d) in self.docs.iter().enumerate() {
                            let name = if d.dirty { format!("{} •", d.name()) } else { d.name() };
                            let galley = ui.painter().layout_no_wrap(name, FontId::proportional(13.0), t.c_fg());
                            let (rect, resp) = ui.allocate_exact_size(Vec2::new(galley.size().x + 44.0, 30.0), Sense::click());
                            let active = i == self.active && front.is_none();
                            if active { ui.painter().rect_filled(rect, 0.0, t.c_bg()); ui.painter().hline(rect.x_range(), rect.top() + 1.0, Stroke::new(2.0_f32, t.c_accent())); }
                            else if resp.hovered() { ui.painter().rect_filled(rect, 0.0, t.c_hover()); }
                            let kind = crate::icons::kind_for(&d.path, false, false);
                            crate::file_icons::paint(ui, Rect::from_center_size(Pos2::new(rect.left() + 14.0, rect.center().y), Vec2::splat(16.0)), &d.path, kind, t, 0.0);
                            ui.painter().galley(Pos2::new(rect.left() + 26.0, rect.center().y - galley.size().y / 2.0), galley.clone(), if active { t.c_fg() } else { t.c_dim() });
                            let xr = Rect::from_center_size(Pos2::new(rect.right() - 11.0, rect.center().y), Vec2::splat(16.0));
                            let over_x = ui.input(|inp| inp.pointer.hover_pos()).is_some_and(|p| xr.contains(p)) && resp.hovered();
                            if over_x { ui.painter().rect_filled(xr, 4.0, t.c_hover()); }
                            svgicons::paint(ui, xr, Icon::X, if over_x { t.c_err() } else { t.c_dim() }, 10.0);
                            if resp.clicked() { if over_x { close = Some(i); } else { activate = Some(i); } }
                            if resp.middle_clicked() { close = Some(i); }
                            resp.on_hover_text(&d.path);
                        }
                        crate::ext_tabs::strip(ui, &ext_tabs, front.as_deref(), t, &mut ext_act);
                    });
                });
            });
        }
        if let Some(i) = activate { self.ext.front = None; self.active = i; self.focus = Focus::Editor; self.docs[i].focus_editor = true; self.popup = None; self.comp = None; }
        if let Some(i) = close { self.close_doc(i, true); }
        self.ext_tab_act(ext_act);
        if let Some(k) = self.ext_front() { self.ext_tab_body(ui, &k); return; }

        if self.docs.is_empty() {
            ui.centered_and_justified(|ui| {
                ui.label(RichText::new(tr_args("Pick a file in the tree  ·  {key} searches files and contents", &[("key", &keymap::label(self.keys.accel("search")))])).color(t.c_dim()));
            });
            return;
        }
        let idx = self.active.min(self.docs.len() - 1);
        self.active = idx;
        for (i, d) in self.docs.iter_mut().enumerate() { if i != idx { if let Some(v) = &mut d.image { v.rest(); } } }
        if self.docs[idx].two_views() {
            let mut toggle = false;
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                let prev = self.docs[idx].preview;
                let tip = keymap::label(self.keys.accel("md_preview"));
                if svgicons::button(ui, Icon::Code, &tr_args("Code  ({key})", &[("key", &tip)]), t, !prev).clicked() && prev { toggle = true; }
                if svgicons::button(ui, Icon::Eye, &tr_args("Preview  ({key})", &[("key", &tip)]), t, prev).clicked() && !prev { toggle = true; }
            });
            if toggle { let d = &mut self.docs[idx]; d.preview = !d.preview; d.focus_editor = !d.preview; }
        }
        if self.docs[idx].huge.is_some() { self.huge_tab(ui, idx); return; }
        if self.docs[idx].image.is_some() && self.docs[idx].preview { self.image_tab(ui, idx); return; }
        if self.docs[idx].md && self.docs[idx].preview { self.md_view(ui, idx); } else { self.editor_ui(ui); }
    }

    fn huge_tab(&mut self, ui: &mut egui::Ui, idx: usize) {
        let keys = self.focus == Focus::Editor && self.modal.is_none() && !self.search.open;
        let look = crate::big::view::Look { theme: self.theme, hl: &self.hl, size: self.font_size, keys };
        let d = &mut self.docs[idx];
        let Some(v) = &mut d.huge else { return };
        if let Some((l, c)) = d.goto.take() { v.goto(l, c); }
        let act = v.show(ui, &look);
        d.cursor = v.cursor();
        let path = d.path.clone();
        if act.clicked { self.focus = Focus::Editor; }
        if let Some(s) = act.status { self.status(s); }
        if act.edit { let (size, at) = (std::fs::metadata(&path).map_or(0, |m| m.len()), self.docs[idx].cursor); self.ask_big(&path, size, Some(at)); }
    }

    fn image_tab(&mut self, ui: &mut egui::Ui, idx: usize) {
        let keys = self.focus == Focus::Editor && self.modal.is_none();
        let t = self.theme;
        let d = &mut self.docs[idx];
        let Some(v) = &mut d.image else { return };
        let Some(go) = v.show(ui, &d.path, &d.text, d.version, keys, t) else { return };
        // passar as imagens da pasta troca a aba em vez de abrir uma para cada
        if let Some(next) = crate::image_view::neighbour(&d.path, &go) {
            let old = d.path.clone();
            self.open_doc(&next);
            if let Some(i) = self.find_doc(&old) { self.close_doc(i, true); }
            if let Some(i) = self.find_doc(&next) { self.active = i; }
        }
    }

    fn md_view(&mut self, ui: &mut egui::Ui, idx: usize) {
        let t = self.theme;
        let key = self.docs[idx].text.rev();
        if self.docs[idx].md_cache.as_ref().map(|c| c.0) != Some(key) {
            let blocks = md::parse(&self.docs[idx].text);
            self.docs[idx].md_cache = Some((key, blocks));
        }
        let anchor = self.docs[idx].anchor.take();
        let mut action = None;
        if let Some((_, blocks)) = &self.docs[idx].md_cache {
            egui::ScrollArea::vertical().id_salt(("md", self.docs[idx].salt)).auto_shrink(false).show(ui, |ui| {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add_space(24.0);
                    ui.vertical(|ui| {
                        ui.set_max_width(ui.available_width().min(860.0));
                        action = md::show(ui, blocks, &md::View { theme: t, scroll_to: anchor.as_deref(), size: 15.0 });
                    });
                });
                ui.add_space(24.0);
            });
        }
        if let Some(md::Action::Link(url)) = action { self.follow_link(idx, &url); }
    }

    /// Âncora (#titulo), arquivo local (.md abre no editor) ou URL externa.
    fn follow_link(&mut self, idx: usize, url: &str) {
        if let Some(a) = url.strip_prefix('#') { self.docs[idx].anchor = Some(a.to_lowercase()); return; }
        let low = url.to_ascii_lowercase();
        if low.starts_with("http://") || low.starts_with("https://") || low.starts_with("mailto:") { crate::platform::open_external(url); return; }
        let (file, frag) = url.split_once('#').unwrap_or((url, ""));
        let base = crate::platform::dir_name(&self.docs[idx].path);
        let target = std::path::Path::new(&base).join(file);
        if target.is_file() {
            let ps = crate::settings::canonical(&target.to_string_lossy());
            if self.open_doc(&ps).is_some() && !frag.is_empty() { if let Some(d) = self.cur_doc() { d.anchor = Some(frag.to_lowercase()); } }
        } else { self.status(tr_args("File not found: {file}", &[("file", &file)])); }
    }

    // ---------------- terminais ----------------
    fn ui_terminal(&mut self, ctx: &egui::Context) {
        let t = self.theme;
        self.ensure_panes();
        let mut root = self.layout.root.clone();
        let mut acts = TermActs::default();
        let mut drag = self.drag_term;
        let mut any_focused = None;
        let n_panes = self.layout.count();
        let active = self.active_term;
        let pal = self.pal.clone();
        let fs = self.font_size - 1.0;
        let resp = egui::TopBottomPanel::bottom("term").resizable(true).default_height(self.term_height).height_range(110.0..=1000.0)
            .frame(egui::Frame::new().fill(pal.bg)).show(ctx, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                term_node_ui(ui, &mut root, &mut self.panes, &mut TermCtx { theme: t, pal: &pal, acts: &mut acts, drag: &mut drag, active, n_panes, any_focused: &mut any_focused, font_size: fs });
            });
        self.term_height = resp.response.rect.height();
        self.drag_term = drag;
        if ctx.input(|i| i.pointer.any_released()) { self.drag_term = None; }
        self.layout.root = root;
        if let Some(id) = any_focused { self.active_term = id; self.focus = Focus::Term; }
        else if self.focus == Focus::Term && !self.panes.values().any(|p| p.want_focus) { self.focus = Focus::Other; }
        if let Some(id) = acts.focus { self.active_term = id; }
        if let Some((id, d)) = acts.split { self.term_split(id, d); }
        if let Some((s, d, dir, before)) = acts.mv { self.layout.move_pane(s, d, dir, before); self.term_focus(s); }
        if let Some(id) = acts.close { self.term_close_request(id); }
    }
}

pub struct TermCtx<'a> {
    pub theme: &'a crate::theme::Theme,
    pub pal: &'a crate::terminal::Palette,
    pub acts: &'a mut TermActs,
    pub drag: &'a mut Option<i32>,
    pub active: i32,
    pub n_panes: usize,
    pub any_focused: &'a mut Option<i32>,
    pub font_size: f32,
}

fn term_node_ui(ui: &mut egui::Ui, node: &mut Node, panes: &mut HashMap<i32, crate::terminal::Pane>, cx: &mut TermCtx) {
    let rect = ui.available_rect_before_wrap();
    match node {
        Node::Leaf(id) => {
            let id = *id;
            let t = cx.theme;
            let header = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 22.0));
            let body = Rect::from_min_max(Pos2::new(rect.left(), header.bottom()), rect.max);
            let p = ui.painter_at(rect);
            p.rect_filled(header, 0.0, t.c_panel());
            if cx.active == id { p.hline(header.x_range(), header.top() + 0.5, Stroke::new(2.0_f32, t.c_accent())); }
            let cwd = panes.get(&id).and_then(|p| p.cwd()).map(|c| crate::platform::file_name(&c)).unwrap_or_default();
            let title = panes.get(&id).map(|p| if p.label.is_empty() { p.title.clone() } else { p.label.clone() }).filter(|s| !s.is_empty()).unwrap_or(cwd);
            p.text(Pos2::new(header.left() + 26.0, header.center().y), Align2::LEFT_CENTER, format!("TERM {id}  {title}"), FontId::proportional(11.0), if cx.active == id { t.c_fg() } else { t.c_dim() });
            // alça de arrasto
            let grip = Rect::from_min_size(header.min, Vec2::new(header.width() - 70.0, 22.0));
            let gr = ui.interact(grip, ui.make_persistent_id(("term-grip", id)), Sense::click_and_drag());
            for k in 0..3 { p.hline(header.left() + 7.0..=header.left() + 17.0, header.top() + 7.0 + k as f32 * 4.0, Stroke::new(1.0_f32, t.c_dim())); }
            if gr.drag_started() { *cx.drag = Some(id); }
            if gr.clicked() { cx.acts.focus = Some(id); }
            let bw = 20.0;
            let mut x = header.right() - 4.0 - bw;
            let btn = |x: f32| Rect::from_min_size(Pos2::new(x, header.top() + 1.0), Vec2::new(bw, 20.0));
            if svgicons::at(ui, btn(x), ui.make_persistent_id(("t-close", id)), Icon::X, tr("Close terminal"), t, Some(t.c_err()), 11.0) { cx.acts.close = Some(id); }
            x -= bw;
            if svgicons::at(ui, btn(x), ui.make_persistent_id(("t-down", id)), Icon::SplitV, tr("Split down"), t, None, 14.0) { cx.acts.split = Some((id, SplitDir::Down)); }
            x -= bw;
            if svgicons::at(ui, btn(x), ui.make_persistent_id(("t-right", id)), Icon::SplitH, tr("Split right"), t, None, 14.0) { cx.acts.split = Some((id, SplitDir::Right)); }
            let _ = cx.n_panes;
            // corpo
            let focus_before = ui.memory(|m| m.focused());
            let _ = focus_before;
            if let Some(pane) = panes.get_mut(&id) {
                let r = ui.allocate_new_ui(egui::UiBuilder::new().max_rect(body), |ui| pane.ui(ui, cx.pal, cx.font_size));
                if r.inner.focused { *cx.any_focused = Some(id); }
                if r.inner.clicked { cx.acts.focus = Some(id); }
            }
            // soltar um painel arrastado
            if let Some(src) = *cx.drag {
                if src != id {
                    if let Some(pp) = ui.input(|i| i.pointer.hover_pos()).filter(|p| rect.contains(*p)) {
                        let (rx, ry) = ((pp.x - rect.left()) / rect.width(), (pp.y - rect.top()) / rect.height());
                        let (l, r, tp, b) = (rx, 1.0 - rx, ry, 1.0 - ry);
                        let m = l.min(r).min(tp).min(b);
                        let (dir, before, zone) = if m == l { (SplitDir::Right, true, Rect::from_min_size(rect.min, Vec2::new(rect.width() / 2.0, rect.height()))) }
                            else if m == r { (SplitDir::Right, false, Rect::from_min_size(Pos2::new(rect.center().x, rect.top()), Vec2::new(rect.width() / 2.0, rect.height()))) }
                            else if m == tp { (SplitDir::Down, true, Rect::from_min_size(rect.min, Vec2::new(rect.width(), rect.height() / 2.0))) }
                            else { (SplitDir::Down, false, Rect::from_min_size(Pos2::new(rect.left(), rect.center().y), Vec2::new(rect.width(), rect.height() / 2.0))) };
                        ui.painter().rect_filled(zone, 4.0, with_alpha(t.c_accent(), 0.22));
                        ui.painter().rect_stroke(zone, 4.0, Stroke::new(2.0_f32, t.c_accent()), egui::epaint::StrokeKind::Inside);
                        if ui.input(|i| i.pointer.any_released()) { cx.acts.mv = Some((src, id, dir, before)); }
                    }
                }
            }
            ui.allocate_rect(rect, Sense::hover());
        }
        Node::Split { dir, ratio, a, b } => {
            let thick = 5.0;
            let t = cx.theme;
            let (ra, rs, rb);
            match dir {
                SplitDir::Right => {
                    let w1 = ((rect.width() - thick) * *ratio).max(40.0);
                    ra = Rect::from_min_size(rect.min, Vec2::new(w1, rect.height()));
                    rs = Rect::from_min_size(Pos2::new(rect.left() + w1, rect.top()), Vec2::new(thick, rect.height()));
                    rb = Rect::from_min_max(Pos2::new(rs.right(), rect.top()), rect.max);
                }
                SplitDir::Down => {
                    let h1 = ((rect.height() - thick) * *ratio).max(40.0);
                    ra = Rect::from_min_size(rect.min, Vec2::new(rect.width(), h1));
                    rs = Rect::from_min_size(Pos2::new(rect.left(), rect.top() + h1), Vec2::new(rect.width(), thick));
                    rb = Rect::from_min_max(Pos2::new(rect.left(), rs.bottom()), rect.max);
                }
            }
            let sid = ui.id().with(("split", rect.min.x as i32, rect.min.y as i32, matches!(dir, SplitDir::Right)));
            let sr = ui.interact(rs, sid, Sense::drag()).on_hover_cursor(if matches!(dir, SplitDir::Right) { egui::CursorIcon::ResizeHorizontal } else { egui::CursorIcon::ResizeVertical });
            if sr.dragged() {
                let d = sr.drag_delta();
                match dir { SplitDir::Right => *ratio += d.x / (rect.width() - thick).max(1.0), SplitDir::Down => *ratio += d.y / (rect.height() - thick).max(1.0) }
                *ratio = ratio.clamp(0.1, 0.9);
            }
            ui.painter().rect_filled(rs, 0.0, if sr.hovered() || sr.dragged() { t.c_accent() } else { t.c_line() });
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(ra), |ui| term_node_ui(ui, a, panes, cx));
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(rb), |ui| term_node_ui(ui, b, panes, cx));
            ui.allocate_rect(rect, Sense::hover());
        }
    }
}

#[allow(dead_code)]
fn _unused(_: Align) {}
