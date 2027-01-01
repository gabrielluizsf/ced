//! A busca rápida (Ctrl+P): um cartão no meio da janela, com a lupa, o campo e os resultados.
use crate::app::App;
use crate::i18n::{tr, tr_args};
use crate::search::Hit;
use crate::svgicons::{self, Icon};
use crate::theme::Theme;
use crate::ui::take_key;
use eframe::egui::{self, text::LayoutJob, text::TextFormat, Align, Align2, Color32, FontId, Id, Key, Pos2, Rect, Sense, Stroke, Ui, Vec2};

const WIDTH: f32 = 680.0;
const FIELD: f32 = 56.0;
const ROW: f32 = 36.0;
const FOOT: f32 = 30.0;
/// Altura com resultados: a mesma para qualquer quantidade, para o campo não pular enquanto se digita.
const FULL: f32 = 460.0;
const PAD: f32 = 8.0;

/// Onde o cartão fica: sempre no meio. `open` vai de 0 (só o campo) a 1 (com os resultados).
fn card(screen: Rect, open: f32) -> Rect {
    let full = FULL.min(screen.height() - 48.0).max(FIELD);
    Rect::from_center_size(screen.center(), Vec2::new(WIDTH.min(screen.width() - 32.0), FIELD + (full - FIELD) * open))
}

/// Pasta e nome, para o nome aparecer primeiro.
fn split(rel: &str) -> (&str, &str) { rel.rfind(['/', '\\']).map_or(("", rel), |i| (&rel[..i], &rel[i + 1..])) }

/// O trecho de `name` igual ao que foi digitado, sem diferenciar maiúsculas, em caracteres.
fn found(name: &str, query: &str) -> (usize, usize) {
    let low = |s: &str| s.chars().map(|c| c.to_lowercase().next().unwrap_or(c)).collect::<Vec<_>>();
    let (n, q) = (low(name), low(query.trim()));
    if q.is_empty() { return (0, 0); }
    n.windows(q.len()).position(|w| w == q).map_or((0, 0), |i| (i, i + q.len()))
}

/// `text` com o trecho `hit` na cor de destaque.
fn lit(job: &mut LayoutJob, text: &str, hit: (usize, usize), font: FontId, color: Color32, t: &Theme) {
    let at = |n: usize| text.char_indices().nth(n).map_or(text.len(), |c| c.0);
    let (a, b) = (at(hit.0), at(hit.1.max(hit.0)));
    let plain = TextFormat { font_id: font.clone(), color, valign: Align::Center, ..Default::default() };
    job.append(&text[..a], 0.0, plain.clone());
    job.append(&text[a..b], 0.0, TextFormat { font_id: font, color: t.c_accent(), valign: Align::Center, ..Default::default() });
    job.append(&text[b..], 0.0, plain);
}

fn row(ui: &mut Ui, h: &Hit, query: &str, selected: bool, t: &Theme) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if selected { ui.painter().rect_filled(rect, 8.0, t.c_select()); } else if resp.hovered() { ui.painter().rect_filled(rect, 8.0, t.c_hover()); }
    let kind = crate::icons::kind_for(&h.path, false, false);
    crate::file_icons::paint(ui, Rect::from_center_size(Pos2::new(rect.left() + 20.0, rect.center().y), Vec2::splat(18.0)), &h.path, kind, t, 0.0);
    let (dir, name) = split(&h.rel);
    let small = TextFormat { font_id: FontId::proportional(12.0), color: t.c_dim(), valign: Align::Center, ..Default::default() };
    let mut job = LayoutJob::default();
    if h.by_name {
        lit(&mut job, name, found(name, query), FontId::proportional(14.5), t.c_fg(), t);
        job.append(dir, 10.0, small);
    } else {
        job.append(&format!("{name}:{}", h.line), 0.0, TextFormat { font_id: FontId::proportional(13.0), ..small });
        job.append("   ", 0.0, TextFormat::default());
        lit(&mut job, &h.snippet, h.snip_match, FontId::monospace(13.0), t.c_fg(), t);
    }
    job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - 50.0);
    let g = ui.fonts(|f| f.layout_job(job));
    ui.painter().galley(Pos2::new(rect.left() + 38.0, rect.center().y - g.size().y / 2.0), g, t.c_fg());
    if h.by_name { resp } else { resp.on_hover_text(&h.rel) }
}

impl App {
    pub fn ui_search(&mut self, ctx: &egui::Context) {
        if !self.search.open { return; }
        let t = self.theme;
        if take_key(ctx, Key::Escape, false, false, false) { self.search_close(); return; }
        let n = self.search.hits.len();
        let mut moved = false;
        if take_key(ctx, Key::ArrowDown, false, false, false) && n > 0 { self.search.sel = (self.search.sel + 1) % n; moved = true; }
        if take_key(ctx, Key::ArrowUp, false, false, false) && n > 0 { self.search.sel = (self.search.sel + n - 1) % n; moved = true; }
        let mut pick = (take_key(ctx, Key::Enter, false, false, false) && n > 0).then(|| self.search.sel.min(n - 1));
        if crate::dialogs::backdrop(ctx).clicked() { self.search_close(); return; }

        let open = ctx.animate_bool_with_time(Id::new("search-open"), !self.search.query.trim().is_empty(), 0.12);
        let rect = card(ctx.screen_rect(), open);
        egui::Area::new(Id::new("search")).order(egui::Order::Foreground).fixed_pos(rect.min).show(ctx, |ui| {
            // o que não é botão também é do cartão: clicar ali não fecha a busca
            ui.allocate_rect(rect, Sense::click());
            let p = ui.painter().clone();
            p.add(egui::Shadow { offset: [0, 12], blur: 36, spread: 0, color: Color32::from_black_alpha(130) }.as_shape(rect, 14.0));
            p.rect(rect, 14.0, t.c_panel(), Stroke::new(1.0_f32, t.c_line()), egui::StrokeKind::Inside);
            let field = Rect::from_min_size(rect.min, Vec2::new(rect.width(), FIELD));
            svgicons::paint(ui, Rect::from_center_size(Pos2::new(field.left() + 30.0, field.center().y), Vec2::splat(24.0)), Icon::Search, t.c_accent(), 20.0);
            let text = Rect::from_min_max(Pos2::new(field.left() + 54.0, field.top() + 14.0), Pos2::new(field.right() - 52.0, field.bottom() - 14.0));
            let r = ui.put(text, egui::TextEdit::singleline(&mut self.search.query).id_salt("search-field").frame(false).vertical_align(Align::Center).font(FontId::proportional(18.0)));
            if std::mem::take(&mut self.search.focus) {
                r.request_focus();
                // o texto da última busca vem marcado: digitar troca, Enter repete
                let mut st = egui::TextEdit::load_state(ui.ctx(), r.id).unwrap_or_default();
                st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(self.search.query.chars().count()))));
                st.store(ui.ctx(), r.id);
            }
            if r.changed() { self.search.changed_at = Some(std::time::Instant::now()); }
            if self.search.running { ui.put(Rect::from_center_size(Pos2::new(field.right() - 28.0, field.center().y), Vec2::splat(18.0)), egui::Spinner::new().size(16.0).color(t.c_dim())); }

            if open < 1.0 { return; }
            p.hline(rect.x_range().shrink(1.0), field.bottom(), Stroke::new(1.0_f32, t.c_line()));
            let list = Rect::from_min_max(Pos2::new(rect.left() + PAD, field.bottom() + PAD), Pos2::new(rect.right() - PAD, rect.bottom() - FOOT));
            let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(list));
            ui.set_clip_rect(list.intersect(ui.clip_rect()));
            ui.spacing_mut().item_spacing.y = 2.0;
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(&mut ui, |ui| {
                for (i, h) in self.search.hits.iter().enumerate() {
                    let resp = row(ui, h, &self.search.last_query, i == self.search.sel, t);
                    if resp.clicked() { pick = Some(i); }
                    if i == self.search.sel && moved { resp.scroll_to_me(None); }
                }
            });
            let note = if self.search.running { tr("searching…").to_string() } else { tr_args("{n} result(s)", &[("n", &n)]) };
            p.text(Pos2::new(rect.left() + 18.0, rect.bottom() - FOOT / 2.0), Align2::LEFT_CENTER, note, FontId::proportional(12.0), t.c_dim());
        });
        if let Some(h) = pick.and_then(|i| self.search.hits.get(i).cloned()) {
            self.search_close();
            if h.by_name { self.open_doc(&h.path); } else { self.open_at(&h.path, h.line.saturating_sub(1), h.col); }
        }
    }
}

#[cfg(test)]
#[path = "search_ui_tests.rs"]
mod tests;
