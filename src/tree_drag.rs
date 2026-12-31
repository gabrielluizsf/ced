//! Arrastar um item da árvore para outra pasta: realce do destino, abrir pastas fechadas no caminho e mover.
use crate::app::{App, ConfirmAction, Modal, Msg};
use crate::i18n::{tr, tr_args};
use crate::platform::{dir_name, file_name};
use crate::theme::{with_alpha, Theme};
use eframe::egui::{self, Align2, CursorIcon, DragAndDrop, FontId, Id, PointerButton, Rect, Response, Ui, Vec2};
use std::path::Path;
use std::time::Duration;

/// Quanto tempo parado sobre uma pasta fechada até ela abrir.
const OPEN_AFTER: f64 = 0.6;
/// Perto das bordas a lista rola sozinha.
const EDGE: f32 = 24.0;

/// O caminho que está sendo arrastado.
struct Dragged(String);

pub struct Target { pub rect: Rect, pub path: String, pub is_dir: bool, pub expanded: bool }

#[derive(Debug, PartialEq)]
pub enum Act { Open(String), Move { from: String, dir: String } }

/// Uma pasta não entra nela mesma, e soltar onde o item já está não faz nada.
pub fn allowed(from: &str, dir: &str) -> bool {
    let (f, d) = (Path::new(from), Path::new(dir));
    !d.starts_with(f) && f.parent() != Some(d)
}

pub fn source(row: &Response, path: &str) {
    if row.drag_started_by(PointerButton::Primary) { DragAndDrop::set_payload(&row.ctx, Dragged(path.to_string())); }
}

/// Desenha o destino por cima das linhas e diz o que fazer. `rows`: as linhas já desenhadas neste quadro.
pub fn over(ui: &Ui, rows: &[Target], root: &str, t: &Theme) -> Option<Act> {
    let ctx = ui.ctx();
    let from = &DragAndDrop::payload::<Dragged>(ctx)?.0;
    let pos = ctx.pointer_latest_pos()?;
    let view = ui.clip_rect();
    label(ctx, pos, &file_name(from), t);
    let timer = Id::new("tree-drag-open");
    let hit = rows.iter().find(|r| r.rect.y_range().contains(pos.y));
    let dir = folder(hit, root);
    if !view.contains(pos) || !allowed(from, &dir) {
        ctx.data_mut(|d| d.remove::<(String, f64)>(timer));
        ctx.set_cursor_icon(CursorIcon::NotAllowed);
        scroll(ui, view, pos);
        return None;
    }
    ctx.set_cursor_icon(CursorIcon::Grabbing);
    let glow = with_alpha(t.c_accent(), 0.16);
    if dir == root { ui.painter().rect_filled(view, 0.0, glow); }
    else { for r in rows.iter().filter(|r| Path::new(&r.path).starts_with(&dir)) { ui.painter().rect_filled(r.rect, 0.0, glow); } }
    if ctx.input(|i| i.pointer.primary_released()) {
        DragAndDrop::clear_payload(ctx);
        ctx.data_mut(|d| d.remove::<(String, f64)>(timer));
        return Some(Act::Move { from: from.clone(), dir });
    }
    scroll(ui, view, pos);
    let Some(closed) = hit.filter(|r| r.is_dir && !r.expanded) else { ctx.data_mut(|d| d.remove::<(String, f64)>(timer)); return None };
    let now = ctx.input(|i| i.time);
    let since = ctx.data(|d| d.get_temp::<(String, f64)>(timer)).filter(|(p, _)| *p == closed.path).map_or(now, |x| x.1);
    if now - since >= OPEN_AFTER { ctx.data_mut(|d| d.remove::<(String, f64)>(timer)); return Some(Act::Open(closed.path.clone())); }
    ctx.data_mut(|d| d.insert_temp(timer, (closed.path.clone(), since)));
    ctx.request_repaint_after(Duration::from_secs_f64(OPEN_AFTER - (now - since)));
    None
}

/// A pasta que recebe o que for solto sobre a linha.
fn folder(hit: Option<&Target>, root: &str) -> String { hit.map_or(root.to_string(), |r| if r.is_dir { r.path.clone() } else { dir_name(&r.path) }) }

/// Arquivos de fora: a árvore acende enquanto passam pela janela; soltos nela, devolve a pasta que os recebe.
pub fn outside(ui: &Ui, rows: &[Target], root: &str, dropped: bool, t: &Theme) -> Option<String> {
    let view = ui.clip_rect();
    if ui.input(|i| !i.raw.hovered_files.is_empty()) { ui.painter().rect_filled(view, 0.0, with_alpha(t.c_accent(), 0.16)); }
    let pos = ui.ctx().pointer_latest_pos().filter(|p| dropped && view.contains(*p))?;
    Some(folder(rows.iter().find(|r| r.rect.y_range().contains(pos.y)), root))
}

fn scroll(ui: &Ui, view: Rect, pos: egui::Pos2) {
    if !view.contains(pos) { return; }
    let y = if pos.y < view.top() + EDGE { 6.0 } else if pos.y > view.bottom() - EDGE { -6.0 } else { return };
    ui.scroll_with_delta(Vec2::new(0.0, y));
    ui.ctx().request_repaint();
}

/// O nome do item acompanha o mouse.
fn label(ctx: &egui::Context, pos: egui::Pos2, name: &str, t: &Theme) {
    let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::new("tree-drag-label")));
    let g = p.layout_no_wrap(name.to_string(), FontId::proportional(13.0), t.c_fg());
    let r = Align2::LEFT_TOP.anchor_size(pos + Vec2::new(14.0, 10.0), g.size() + Vec2::new(16.0, 8.0));
    p.rect(r, 5.0, t.c_panel(), egui::Stroke::new(1.0_f32, t.c_accent()), egui::StrokeKind::Inside);
    p.galley(r.min + Vec2::new(8.0, 4.0), g, t.c_fg());
}

impl App {
    /// Pergunta antes: um arrasto sem querer não muda nada de lugar. `outside`: vem de fora do projeto.
    pub fn ask_move(&mut self, mut from: Vec<String>, dir: String, outside: bool) {
        from.retain(|f| allowed(f, &dir));
        let Some(first) = from.first() else { return };
        let what = if from.len() == 1 { format!("'{}'", file_name(first)) } else { tr_args("{n} items", &[("n", &from.len())]) };
        let mut msg = tr_args("Move {what} to '{folder}'?", &[("what", &what), ("folder", &file_name(&dir))]);
        if outside { msg += &format!(" {}", tr_args("It will leave the folder '{folder}'.", &[("folder", &dir_name(first))])); }
        self.modal = Some(Modal::Confirm { msg, ok: tr("Move").into(), danger: false, action: ConfirmAction::Move { from, dir } });
    }

    /// Nunca substitui: se já existe um item com o mesmo nome no destino, avisa e não mexe nele.
    pub fn move_into(&mut self, from: &[String], dir: &str) {
        let mut errors = Vec::new();
        for f in from.iter().filter(|f| allowed(f, dir)) {
            let to = Path::new(dir).join(file_name(f));
            match crate::fsops::rename(Path::new(f), &to) {
                Ok(()) => { self.expanded.insert(dir.to_string()); self.path_moved(f, &to.to_string_lossy()); }
                Err(e) if e.kind() == std::io::ErrorKind::CrossesDevices => {
                    self.status(tr("Moving…"));
                    let (tx, wake, from) = (self.tx.clone(), self.wake.clone(), f.clone());
                    std::thread::spawn(move || {
                        let result = crate::move_far::move_across(Path::new(&from), &to).map_err(|e| e.to_string());
                        let _ = tx.send(Msg::Moved { from, to: to.to_string_lossy().into_owned(), result });
                        wake();
                    });
                }
                Err(e) => errors.push(e.to_string()),
            }
        }
        if !errors.is_empty() { self.error_box(errors.join("\n")); }
    }

    pub fn moved_far(&mut self, from: &str, to: &str, result: Result<(), String>) {
        match result {
            Ok(()) => { self.expanded.insert(dir_name(to)); self.path_moved(from, to); self.status(tr("Moved")); }
            Err(e) => { self.refresh_tree(); self.error_box(e); }
        }
    }

    /// Um item mudou de caminho: arquivos abertos, pastas expandidas e a seleção vão junto.
    pub fn path_moved(&mut self, from: &str, to: &str) {
        self.docs_path_changed(from, to);
        let moved: Vec<String> = self.expanded.iter().filter(|e| Path::new(e).starts_with(from)).cloned().collect();
        for e in moved { self.expanded.remove(&e); self.expanded.insert(format!("{to}{}", &e[from.len()..])); }
        self.tree_sel = Some(to.to_string());
        self.refresh_tree();
    }
}
