//! Diálogos: busca rápida, prompts, confirmações, seletor de pasta, ajustes e atalhos.
use crate::app::*;
use crate::i18n::{tr, tr_args};
use crate::keymap::{self, SetResult};
use crate::theme::{col, mixc, with_alpha};
use crate::ui::take_key;
use eframe::egui::{self, text::LayoutJob, text::TextFormat, Align2, Color32, FontId, Id, Key, Pos2, RichText, Sense, Vec2};
use std::path::{Path, PathBuf};

/// Pasta acima de `p`. No Windows, a raiz de um drive sobe para a lista de drives (caminho vazio).
pub fn picker_parent(p: &Path) -> Option<PathBuf> {
    if p.as_os_str().is_empty() { return None; }
    match p.parent() {
        Some(x) if !x.as_os_str().is_empty() => Some(x.to_path_buf()),
        _ => if cfg!(windows) { Some(PathBuf::new()) } else { None },
    }
}

/// Subpastas de `dir` (nome, caminho), ordenadas sem diferenciar maiúsculas. Caminho vazio = drives no Windows.
pub fn list_dirs(dir: &Path, hidden: bool) -> Vec<(String, PathBuf)> {
    let mut v: Vec<(String, PathBuf)> = Vec::new();
    if dir.as_os_str().is_empty() {
        if cfg!(windows) {
            for c in b'A'..=b'Z' { let p = PathBuf::from(format!("{}:\\", c as char)); if p.exists() { v.push((format!("{}:", c as char), p)); } }
        } else { return list_dirs(Path::new("/"), hidden); }
        return v;
    }
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if !hidden && name.starts_with('.') { continue; }
            let p = e.path();
            if p.is_dir() { v.push((name, p)); }
        }
    }
    v.sort_by_key(|a| a.0.to_lowercase());
    v
}

/// Cartão de tema: fundo do tema, quatro cores de destaque e o nome. Borda de acento quando selecionado.
pub fn theme_swatch(ui: &mut egui::Ui, th: &crate::theme::Theme, selected: bool) -> egui::Response {
    swatch(ui, th.name, &th.colors(), selected)
}

/// Amostra de um tema; `c` na ordem de `Theme::colors`.
pub fn swatch(ui: &mut egui::Ui, name: &str, c: &[&str; 14], selected: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(86.0, 54.0), Sense::click());
    let resp = resp.on_hover_text(name).on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 7.0, col(c[0]));
    let (w, line) = if selected { (2.5_f32, col(c[4])) } else if resp.hovered() { (1.5_f32, col(c[2])) } else { (1.0_f32, mixc(c[1], c[2], 0.16)) };
    p.rect_stroke(rect, 7.0, egui::Stroke::new(w, line), egui::epaint::StrokeKind::Inside);
    for (k, i) in [4, 5, 8, 9].into_iter().enumerate() {
        p.circle_filled(Pos2::new(rect.left() + 14.0 + k as f32 * 18.0, rect.top() + 16.0), 5.5, col(c[i]));
    }
    let mut job = egui::text::LayoutJob::simple_singleline(name.to_owned(), FontId::proportional(12.0), col(c[2]));
    job.wrap = egui::text::TextWrapping::truncate_at_width(if selected { 56.0 } else { 70.0 });
    let g = ui.fonts(|f| f.layout_job(job));
    p.galley(Pos2::new(rect.left() + 9.0, rect.bottom() - 12.0 - g.size().y / 2.0), g, col(c[2]));
    if selected { p.circle_filled(Pos2::new(rect.right() - 11.0, rect.bottom() - 12.0), 4.0, col(c[4])); }
    resp
}

/// Fundo escuro atrás das janelas. Fica uma camada abaixo delas (`Foreground`): na mesma camada, um clique
/// fora da janela traria o fundo para a frente, escurecendo a janela e bloqueando os botões.
fn backdrop(ctx: &egui::Context) {
    egui::Area::new(Id::new("modal-backdrop")).order(egui::Order::Middle).fixed_pos(Pos2::ZERO).show(ctx, |ui| {
        let r = ctx.screen_rect();
        ui.painter().rect_filled(r, 0.0, Color32::from_black_alpha(110));
        ui.allocate_rect(r, Sense::click_and_drag());
    });
}

pub enum After { None, Close, Run(Box<dyn FnOnce(&mut App)>) }

impl App {
    pub fn ui_search(&mut self, ctx: &egui::Context) {
        if !self.search.open { return; }
        let t = self.theme;
        if take_key(ctx, Key::Escape, false, false, false) { self.search_close(); return; }
        let n = self.search.hits.len();
        let mut moved = false;
        if take_key(ctx, Key::ArrowDown, false, false, false) && n > 0 { self.search.sel = (self.search.sel + 1) % n; moved = true; }
        if take_key(ctx, Key::ArrowUp, false, false, false) && n > 0 { self.search.sel = (self.search.sel + n - 1) % n; moved = true; }
        let enter = take_key(ctx, Key::Enter, false, false, false);
        let mut pick: Option<usize> = None;
        let root = self.root.clone().unwrap_or_default();
        egui::Window::new("search").order(egui::Order::Foreground).title_bar(false).collapsible(false).resizable(false)
            .anchor(Align2::CENTER_TOP, [0.0, 70.0]).fixed_size([660.0, 0.0]).show(ctx, |ui| {
                let r = ui.add(egui::TextEdit::singleline(&mut self.search.query).hint_text(tr("Search files and contents…")).desired_width(f32::INFINITY).font(FontId::proportional(16.0)));
                if self.search.focus { r.request_focus(); self.search.focus = false; }
                if r.changed() { self.search.changed_at = Some(std::time::Instant::now()); }
                ui.add_space(4.0);
                ui.label(RichText::new(if self.search.running { tr("searching…").to_string() } else { tr_args("{n} result(s)", &[("n", &n)]) }).size(11.0).color(t.c_dim()));
                ui.separator();
                egui::ScrollArea::vertical().max_height(380.0).auto_shrink([false, true]).show(ui, |ui| {
                    for (i, h) in self.search.hits.iter().enumerate() {
                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::click());
                        if i == self.search.sel { ui.painter().rect_filled(rect, 4.0, t.c_select()); }
                        else if resp.hovered() { ui.painter().rect_filled(rect, 4.0, t.c_hover()); }
                        let kind = crate::icons::kind_for(&h.path, false, false);
                        crate::file_icons::paint(ui, egui::Rect::from_center_size(Pos2::new(rect.left() + 14.0, rect.center().y), Vec2::splat(16.0)), &h.path, kind, t, 0.0);
                        let mut job = LayoutJob::default();
                        let f = |c: Color32| TextFormat { font_id: FontId::proportional(13.0), color: c, ..Default::default() };
                        if h.by_name { job.append(&h.rel, 0.0, f(t.c_fg())); }
                        else {
                            job.append(&format!("{}:{}   ", h.rel, h.line), 0.0, f(t.c_dim()));
                            let chars: Vec<char> = h.snippet.chars().collect();
                            let (a, b) = (h.snip_match.0.min(chars.len()), h.snip_match.1.min(chars.len()));
                            job.append(&chars[..a].iter().collect::<String>(), 0.0, TextFormat { font_id: FontId::monospace(12.5), color: t.c_fg(), ..Default::default() });
                            job.append(&chars[a..b].iter().collect::<String>(), 0.0, TextFormat { font_id: FontId::monospace(12.5), color: t.c_accent(), background: with_alpha(t.c_accent(), 0.2), ..Default::default() });
                            job.append(&chars[b..].iter().collect::<String>(), 0.0, TextFormat { font_id: FontId::monospace(12.5), color: t.c_fg(), ..Default::default() });
                        }
                        job.wrap.max_width = rect.width() - 36.0;
                        job.wrap.max_rows = 1;
                        let g = ui.fonts(|fo| fo.layout_job(job));
                        ui.painter().galley(Pos2::new(rect.left() + 28.0, rect.center().y - g.size().y / 2.0), g, t.c_fg());
                        if resp.clicked() { pick = Some(i); }
                        if i == self.search.sel && moved { resp.scroll_to_me(None); }
                    }
                });
            });
        if enter && n > 0 { pick = Some(self.search.sel.min(n - 1)); }
        if let Some(i) = pick {
            let h = self.search.hits[i].clone();
            self.search_close();
            let _ = &root;
            if h.by_name { self.open_doc(&h.path); } else { self.open_at(&h.path, h.line.saturating_sub(1), h.col); }
        }
    }

    pub fn ui_modal(&mut self, ctx: &egui::Context) {
        let Some(mut m) = self.modal.take() else { return };
        backdrop(ctx);
        let t = self.theme;
        let mut after = After::None;
        let esc = take_key(ctx, Key::Escape, false, false, false);
        match &mut m {
            Modal::Prompt { title, value, kind, first } => {
                let enter = take_key(ctx, Key::Enter, false, false, false);
                egui::Window::new(title.as_str()).order(egui::Order::Foreground).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).fixed_size([380.0, 0.0]).show(ctx, |ui| {
                    let r = ui.add(egui::TextEdit::singleline(value).desired_width(f32::INFINITY));
                    if *first { r.request_focus(); *first = false; }
                    let bad = matches!(kind, PromptKind::Rename(_)) && value.contains(['/', '\\']);
                    if bad { ui.label(RichText::new(tr("The name cannot contain / or \\")).color(t.c_err()).size(12.0)); }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let ok = ui.add_enabled(!bad && !value.trim().is_empty(), egui::Button::new("OK")).clicked() || (enter && !bad);
                        if ok { after = After::Run(Box::new({ let (k, v) = (std::mem::replace(kind, PromptKind::NewDir(String::new())), value.clone()); move |a: &mut App| a.finish_prompt(k, v) })); }
                        if ui.button(tr("Cancel")).clicked() || esc { after = After::Close; }
                    });
                });
            }
            Modal::Confirm { msg, ok, danger, action } => {
                egui::Window::new(tr("Confirm")).order(egui::Order::Foreground).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).fixed_size([440.0, 0.0]).show(ctx, |ui| {
                    ui.label(msg.as_str());
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        let b = if *danger { egui::Button::new(RichText::new(ok.as_str()).color(Color32::WHITE)).fill(t.c_err()) } else { egui::Button::new(RichText::new(ok.as_str()).color(t.c_bg()).strong()).fill(t.c_accent()) };
                        if ui.add(b).clicked() {
                            let a = std::mem::replace(action, ConfirmAction::QuitWithJobs);
                            after = After::Run(Box::new(move |app: &mut App| app.confirm_ok(a)));
                        }
                        if ui.button(tr("Cancel")).clicked() || esc { after = After::Close; }
                    });
                });
            }
            Modal::Error(msg) => {
                egui::Window::new(tr("Error")).order(egui::Order::Foreground).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).fixed_size([420.0, 0.0]).show(ctx, |ui| {
                    ui.label(RichText::new(msg.as_str()).color(t.c_err()));
                    ui.add_space(8.0);
                    if ui.button("OK").clicked() || esc { after = After::Close; }
                });
            }
            Modal::HtmlRun(path) => {
                let p = path.clone();
                egui::Window::new(tr("Run HTML")).order(egui::Order::Foreground).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).fixed_size([420.0, 0.0]).show(ctx, |ui| {
                    ui.label(tr_args("How should {name} be opened?", &[("name", &crate::platform::file_name(&p))]));
                    ui.add_space(8.0);
                    if ui.button(tr("Open in the browser")).clicked() {
                        let p2 = p.clone();
                        after = After::Run(Box::new(move |_| crate::platform::open_external(&p2)));
                    }
                    if ui.button(tr_args("Serve with live-server (port {port}, reloads on save)", &[("port", &SERVER_PORT)])).clicked() {
                        let p2 = p.clone();
                        after = After::Run(Box::new(move |a: &mut App| { let c = crate::lang::html_serve_command(&p2, a.root.as_deref(), SERVER_PORT); a.term_exec(&c); }));
                    }
                    if ui.button(tr("Cancel")).clicked() || esc { after = After::Close; }
                });
            }
            Modal::Targets(list) => {
                let from = self.docs.get(self.active).map(|d| d.path.clone()).unwrap_or_default();
                let list2 = list.clone();
                egui::Window::new(tr("Definitions")).order(egui::Order::Foreground).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).fixed_size([560.0, 0.0]).show(ctx, |ui| {
                    for tg in &list2 {
                        let root = self.root.clone().unwrap_or_default();
                        let label = format!("{}:{}", crate::platform::rel_to(&tg.path, &root), tg.line + 1);
                        if ui.button(label).clicked() { let (f, tg2) = (from.clone(), tg.clone()); after = After::Run(Box::new(move |a: &mut App| a.jump_to(&f, &tg2))); }
                    }
                    if ui.button(tr("Cancel")).clicked() || esc { after = After::Close; }
                });
            }
            Modal::Folder(st) => self.folder_picker(ctx, st, esc, &mut after),
            Modal::Settings => self.settings_window(ctx, esc, &mut after),
            Modal::Restart => self.restart_window(ctx, esc, &mut after),
            Modal::Ext(key) => { let k = key.clone(); self.ext_window(ctx, &k, esc, &mut after) }
        }
        match after {
            After::None => { if self.modal.is_none() { self.modal = Some(m); } }
            After::Close => {}
            After::Run(f) => f(self),
        }
    }

    fn folder_picker(&mut self, ctx: &egui::Context, st: &mut PickerState, esc: bool, after: &mut After) {
        let t = self.theme;
        egui::Window::new(tr("Open folder")).order(egui::Order::Foreground).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).fixed_size([580.0, 0.0]).show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button(tr("Up")).clicked() { if let Some(p) = picker_parent(&st.cwd) { st.input = p.to_string_lossy().into_owned(); st.cwd = p; } }
                if ui.button(tr("Home")).clicked() { st.cwd = crate::platform::home_dir(); st.input = st.cwd.to_string_lossy().into_owned(); }
                let r = ui.add(egui::TextEdit::singleline(&mut st.input).desired_width(f32::INFINITY));
                if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    let p = PathBuf::from(st.input.trim());
                    if p.is_dir() { st.cwd = p; } else { st.input = st.cwd.to_string_lossy().into_owned(); }
                }
            });
            ui.checkbox(&mut st.show_hidden, tr("Show hidden folders"));
            ui.separator();
            let dirs = list_dirs(&st.cwd, st.show_hidden);
            egui::ScrollArea::vertical().max_height(320.0).auto_shrink([false, true]).show(ui, |ui| {
                if dirs.is_empty() { ui.label(RichText::new(tr("(no subfolders)")).color(t.c_dim())); }
                for (name, p) in dirs {
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::click());
                    if resp.hovered() { ui.painter().rect_filled(rect, 4.0, t.c_hover()); }
                    crate::icons::paint(ui.painter(), egui::Rect::from_center_size(Pos2::new(rect.left() + 14.0, rect.center().y), Vec2::splat(16.0)), crate::icons::Kind::Folder, t, 0.0);
                    ui.painter().text(Pos2::new(rect.left() + 30.0, rect.center().y), Align2::LEFT_CENTER, &name, FontId::proportional(13.5), t.c_fg());
                    if resp.clicked() { st.input = p.to_string_lossy().into_owned(); st.cwd = p; }
                }
            });
            ui.separator();
            ui.horizontal(|ui| {
                let ok = !st.cwd.as_os_str().is_empty() && st.cwd.is_dir();
                if ui.add_enabled(ok, egui::Button::new(RichText::new(tr("Open this folder")).strong().color(t.c_bg())).fill(t.c_accent())).clicked() {
                    let p = st.cwd.to_string_lossy().into_owned();
                    *after = After::Run(Box::new(move |a: &mut App| a.set_root(&p)));
                }
                if ui.button(tr("Cancel")).clicked() || esc { *after = After::Close; }
            });
        });
    }

    fn settings_window(&mut self, ctx: &egui::Context, esc: bool, after: &mut After) {
        let t = self.theme;
        // captura de atalho
        if let Some(id) = self.capturing.clone() {
            let evs = ctx.input(|i| i.events.clone());
            for ev in evs {
                if let egui::Event::Key { key, pressed: true, modifiers, .. } = ev {
                    ctx.input_mut(|i| i.events.clear());
                    if key == Key::Escape { self.capturing = None; self.key_msg.clear(); break; }
                    if let Some(acc) = keymap::accel_from(key, &modifiers) {
                        match self.keys.set(&id, &acc) {
                            SetResult::Ok => { self.save_settings(); self.key_msg = tr_args("Shortcut set: {key}", &[("key", &keymap::label(self.keys.accel(&id)))]); self.capturing = None; }
                            SetResult::NeedsMod => self.key_msg = tr("Use Ctrl or Alt with the key (or an F1–F12 key).").into(),
                            SetResult::Conflict(o) => self.key_msg = tr_args("Already used by \"{name}\".", &[("name", &keymap::cmd(o).map(|c| tr(c.label)).unwrap_or(o))]),
                            SetResult::Bad | SetResult::Fixed => self.key_msg = tr("Invalid key.").into(),
                        }
                    }
                    break;
                }
            }
        }
        let mut open = true;
        egui::Window::new(tr("Settings")).order(egui::Order::Foreground).collapsible(false).resizable(true).default_size([760.0, 560.0]).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).open(&mut open).show(ctx, |ui| {
            ui.label(RichText::new(tr("THEME")).size(11.0).color(t.c_dim()));
            ui.horizontal_wrapped(|ui| {
                for th in crate::theme_list::all() {
                    if theme_swatch(ui, th, th.id == self.theme.id).clicked() { self.set_theme(th.id); }
                }
            });
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(tr("SHORTCUTS")).size(11.0).color(t.c_dim()));
                    if ui.small_button(tr("Restore all")).clicked() { self.keys.reset_all(); self.save_settings(); self.key_msg = tr("Shortcuts restored.").into(); }
                });
                if !self.key_msg.is_empty() { ui.label(RichText::new(&self.key_msg).size(12.0).color(t.c_accent2())); }
                egui::Grid::new("keys").num_columns(3).spacing([12.0, 8.0]).striped(true).show(ui, |ui| {
                    for c in keymap::CMDS.iter() {
                        ui.vertical(|ui| { ui.set_width(330.0); ui.label(RichText::new(tr(c.label)).strong()); ui.label(RichText::new(tr(c.desc)).size(11.0).color(t.c_dim())); });
                        let cap = self.capturing.as_deref() == Some(c.id);
                        if c.fixed { ui.label(RichText::new(tr(c.def)).monospace().color(t.c_dim())); }
                        else {
                            let txt = if cap { tr("press the keys…").to_string() } else { keymap::label(self.keys.accel(c.id)) };
                            if ui.add(egui::Button::new(RichText::new(txt).monospace()).fill(if cap { with_alpha(t.c_accent(), 0.25) } else { t.c_hover() }).min_size(Vec2::new(150.0, 24.0))).clicked() {
                                self.capturing = if cap { None } else { Some(c.id.to_string()) };
                                self.key_msg.clear();
                            }
                        }
                        if !c.fixed && self.keys.is_custom(c.id) { if ui.small_button(tr("Default")).clicked() { self.keys.reset(c.id); self.save_settings(); } } else { ui.label(""); }
                        ui.end_row();
                    }
                });
                self.updates_section(ui);
                self.licenses_section(ui);
            });
        });
        let esc = !self.license_popup(ctx, esc) && esc;
        if !open || (esc && self.capturing.is_none()) { self.capturing = None; *after = After::Close; }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parent_chain() {
        let base = std::env::temp_dir().join("ced-pick").join("a");
        assert_eq!(picker_parent(&base), Some(std::env::temp_dir().join("ced-pick")));
        assert_eq!(picker_parent(Path::new("")), None);
        if cfg!(windows) { assert_eq!(picker_parent(Path::new("C:\\")), Some(PathBuf::new())); } else { assert_eq!(picker_parent(Path::new("/")), None); }
    }

    #[test]
    fn lists_only_dirs_sorted_and_hides_dotdirs() {
        let d = std::env::temp_dir().join(format!("ced-pick-{}", std::process::id()));
        for s in ["Beta", "alfa", ".oculta", "Gama"] { std::fs::create_dir_all(d.join(s)).unwrap(); }
        std::fs::write(d.join("arquivo.txt"), "x").unwrap();
        let names = |h| list_dirs(&d, h).into_iter().map(|x| x.0).collect::<Vec<_>>();
        assert_eq!(names(false), vec!["alfa", "Beta", "Gama"]);
        assert_eq!(names(true), vec![".oculta", "alfa", "Beta", "Gama"]);
        std::fs::remove_dir_all(&d).unwrap();
        assert!(list_dirs(&d, false).is_empty());
    }

    #[test]
    fn empty_path_lists_roots() {
        let r = list_dirs(Path::new(""), false);
        assert!(!r.is_empty(), "drives (Windows) ou o conteúdo de / (Unix)");
    }

    fn text_center(shape: &egui::Shape, text: &str) -> Option<Pos2> {
        match shape {
            egui::Shape::Text(t) if t.galley.text() == text => Some(t.pos + t.galley.size() / 2.0),
            egui::Shape::Vec(v) => v.iter().find_map(|s| text_center(s, text)),
            _ => None,
        }
    }

    #[test]
    fn click_outside_does_not_cover_the_window() {
        let dir = std::env::temp_dir().join(format!("ced-modal-{}", std::process::id()));
        let ctx = egui::Context::default();
        let mut app = App::new(ctx.clone(), crate::settings::Settings::load(&dir.join("settings.ini")));
        app.modal = Some(Modal::Confirm { msg: "?".into(), ok: "OK".into(), danger: true, action: ConfirmAction::CloseTerm(99) });
        let mut time = 0.0;
        let mut frame = |app: &mut App, events: Vec<egui::Event>| {
            time += 0.1;
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 700.0))), time: Some(time), events, ..Default::default() };
            ctx.run(input, |ctx| app.ui_modal(ctx)).shapes
        };
        let click = |pos: Pos2, pressed: bool| vec![egui::Event::PointerMoved(pos), egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }];
        for _ in 0..3 { frame(&mut app, vec![]); }
        let outside = Pos2::new(20.0, 20.0);
        frame(&mut app, click(outside, true));
        frame(&mut app, click(outside, false));
        let shapes = frame(&mut app, vec![]);
        let cancel = shapes.iter().find_map(|s| text_center(&s.shape, tr("Cancel"))).expect("botão Cancel na tela");
        assert!(app.modal.is_some(), "clicar fora não fecha");
        frame(&mut app, vec![egui::Event::PointerMoved(cancel)]);
        frame(&mut app, click(cancel, true));
        frame(&mut app, click(cancel, false));
        assert!(app.modal.is_none(), "depois de um clique fora, o botão ainda responde");
    }
}
