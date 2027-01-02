//! Desenha a árvore de interface (JSON) que uma extensão devolve. A extensão descreve; o Ced pinta
//! com as cores do tema ativo, então toda extensão acompanha o tema do usuário.

use super::badge;
use crate::theme::{col, mixc, with_alpha, Theme};
use eframe::egui::{self, Align2, Color32, FontId, RichText, Sense, Stroke, Ui, Vec2};
use serde_json::Value;
use std::collections::HashMap;

/// Algo que o usuário acionou numa extensão (clique, Enter…).
#[derive(Debug, Clone, PartialEq)]
pub struct UiEvent { pub action: String, pub payload: Value, pub confirm: Option<String> }

pub(super) fn s<'a>(v: &'a Value, k: &str) -> &'a str { v.get(k).and_then(Value::as_str).unwrap_or("") }
pub(super) fn b(v: &Value, k: &str, d: bool) -> bool { v.get(k).and_then(Value::as_bool).unwrap_or(d) }
pub(super) fn f(v: &Value, k: &str) -> Option<f32> { v.get(k).and_then(Value::as_f64).map(|x| x as f32) }
fn kids(v: &Value) -> &[Value] { v.get("children").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]) }
pub(super) fn arr<'a>(v: &'a Value, k: &str) -> &'a [Value] { v.get(k).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]) }

/// Nome de cor do tema ("ok", "warn", "err", "accent", "dim"…) ou "#rrggbb".
pub(super) fn color(name: &str, t: &Theme) -> Option<Color32> {
    Some(match name {
        "" => return None,
        "fg" => t.c_fg(), "dim" => t.c_dim(), "accent" => t.c_accent(), "accent2" => t.c_accent2(),
        "ok" | "green" => col("#3fb950"), "warn" | "yellow" => t.c_warn(), "err" | "red" => t.c_err(),
        "blue" => col(t.fn_), "purple" => col(t.kw), "orange" => col(t.num),
        h if h.starts_with('#') && crate::theme::hex_rgb(h).is_some() => col(h),
        _ => return None,
    })
}

fn hex(c: Color32) -> String { format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b()) }

fn payload_of(n: &Value) -> Value { n.get("payload").cloned().unwrap_or(Value::Null) }

// ---------------- ícones ----------------
pub fn paint_icon(ui: &Ui, center: egui::Pos2, name: &str, tint: Color32, size: f32) {
    if let Some(svg) = super::icons::svg(name) {
        crate::crisp::icon(ui, &format!("ced-ext-icon/{name}"), svg.as_bytes(), tint, center, size);
    }
}

/// Botão de ícone: usado em `ibtn`, nas ações de `item` e de `section`.
struct Spec { icon: String, action: String, payload: Value, tip: String, kind: String, confirm: Option<String>, enabled: bool, label: String }

fn spec(v: &Value) -> Spec {
    Spec {
        icon: s(v, "icon").to_string(), action: s(v, "action").to_string(), payload: payload_of(v),
        tip: s(v, "tip").to_string(), kind: s(v, "kind").to_string(), confirm: v.get("confirm").and_then(Value::as_str).map(str::to_string),
        enabled: b(v, "enabled", true), label: s(v, "label").to_string(),
    }
}

fn fire(sp: &Spec, out: &mut Vec<UiEvent>) {
    out.push(UiEvent { action: sp.action.clone(), payload: sp.payload.clone(), confirm: sp.confirm.clone() });
}

fn icon_btn_at(ui: &mut Ui, rect: egui::Rect, sp: &Spec, t: &Theme, id: egui::Id, out: &mut Vec<UiEvent>) {
    let resp = ui.interact(rect, id, if sp.enabled { Sense::click() } else { Sense::hover() });
    let resp = if sp.tip.is_empty() { resp } else { resp.on_hover_text(&sp.tip) };
    let danger = sp.kind == "danger";
    if resp.hovered() && sp.enabled {
        ui.painter().rect_filled(rect, 4.0, if danger { mixc(t.bg, t.err, 0.3) } else { t.c_hover() });
    }
    let base = if danger { t.c_err() } else { t.c_dim() };
    let tint = if !sp.enabled { with_alpha(t.c_dim(), 0.35) } else if resp.hovered() { if danger { t.c_err() } else { t.c_fg() } } else { base };
    paint_icon(ui, rect.center(), &sp.icon, tint, 14.0);
    if resp.clicked() && sp.enabled { fire(sp, out); }
}

/// `ibtn`: botão de ícone solto (com ou sem rótulo; `primary` = preenchido com a cor de acento).
fn ibtn_widget(ui: &mut Ui, n: &Value, t: &Theme, out: &mut Vec<UiEvent>) {
    let sp = spec(n);
    if sp.label.is_empty() {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::hover());
        let id = ui.id().with(("ibtn", sp.action.as_str(), sp.icon.as_str()));
        if sp.kind == "primary" {
            let resp = ui.interact(rect, id, if sp.enabled { Sense::click() } else { Sense::hover() });
            ui.painter().rect_filled(rect, 4.0, if sp.enabled { t.c_accent() } else { with_alpha(t.c_dim(), 0.3) });
            paint_icon(ui, rect.center(), &sp.icon, t.c_bg(), 14.0);
            let resp = if sp.tip.is_empty() { resp } else { resp.on_hover_text(&sp.tip) };
            if resp.clicked() && sp.enabled { fire(&sp, out); }
        } else { icon_btn_at(ui, rect, &sp, t, id, out); }
        return;
    }
    let primary = sp.kind == "primary";
    let fg = if primary { t.c_bg() } else if sp.kind == "danger" { t.c_err() } else { t.c_fg() };
    let font = FontId::proportional(12.5);
    let w = ui.painter().layout_no_wrap(sp.label.clone(), font.clone(), fg).size().x;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w + 34.0, 26.0), if sp.enabled { Sense::click() } else { Sense::hover() });
    let fill = if !sp.enabled { with_alpha(t.c_dim(), 0.25) } else if primary { if resp.hovered() { mixc(t.accent, t.fg, 0.2) } else { t.c_accent() } }
               else if resp.hovered() { t.c_hover() } else { mixc(t.panel, t.fg, 0.07) };
    ui.painter().rect_filled(rect, 5.0, fill);
    let fg = if sp.enabled { fg } else { with_alpha(t.c_dim(), 0.6) };
    paint_icon(ui, egui::Pos2::new(rect.left() + 15.0, rect.center().y), &sp.icon, fg, 14.0);
    ui.painter().text(egui::Pos2::new(rect.left() + 27.0, rect.center().y), Align2::LEFT_CENTER, &sp.label, font, fg);
    let resp = if sp.tip.is_empty() { resp } else { resp.on_hover_text(&sp.tip) };
    if resp.clicked() && sp.enabled { fire(&sp, out); }
}

pub(super) fn chip_paint(ui: &Ui, rect: egui::Rect, n: &Value, t: &Theme) {
    let c = color(s(n, "color"), t).unwrap_or_else(|| t.c_dim());
    ui.painter().rect_filled(rect, 9.0, mixc(t.bg, &hex(c), 0.2));
    let mut x = rect.left() + 7.0;
    if !s(n, "icon").is_empty() { paint_icon(ui, egui::Pos2::new(x + 5.5, rect.center().y), s(n, "icon"), c, 11.0); x += 15.0; }
    ui.painter().text(egui::Pos2::new(x, rect.center().y), Align2::LEFT_CENTER, s(n, "text"), FontId::proportional(11.0), c);
}

pub(super) fn chip_width(ui: &Ui, n: &Value) -> f32 {
    let w = ui.painter().layout_no_wrap(s(n, "text").to_string(), FontId::proportional(11.0), Color32::WHITE).size().x;
    w + 14.0 + if s(n, "icon").is_empty() { 0.0 } else { 15.0 }
}

fn chip_widget(ui: &mut Ui, n: &Value, t: &Theme) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(chip_width(ui, n), 20.0), Sense::hover());
    chip_paint(ui, rect, n, t);
}

/// `item`: linha de lista compacta. Ações aparecem ao passar o mouse.
fn item_widget(ui: &mut Ui, n: &Value, t: &Theme, out: &mut Vec<UiEvent>) {
    let sub = s(n, "subtitle");
    let h = if sub.is_empty() { 26.0 } else { 40.0 };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::click());
    let hover = ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| rect.contains(p)) && ui.is_enabled();
    if b(n, "selected", false) { ui.painter().rect_filled(rect, 3.0, t.c_select()); } else if hover { ui.painter().rect_filled(rect, 3.0, t.c_hover()); }
    let indent = super::tree_rows::indent(n);
    let cx = rect.left() + 16.0 + indent;
    let cy = rect.center().y;
    super::tree_rows::paint(ui, rect, cx, n, t);
    // com a seta de pasta na coluna da frente, o ícone vai para junto do nome
    let folds = !s(n, "fold").is_empty();
    let mut text_x = rect.left() + indent + if folds { 54.0 } else { 34.0 };
    if let Some(lead) = n.get("lead") {
        let c = color(s(lead, "color"), t).unwrap_or_else(|| t.c_dim());
        match s(lead, "kind") {
            "letter" => { ui.painter().text(egui::Pos2::new(cx, cy), Align2::CENTER_CENTER, s(lead, "text"), FontId::monospace(12.5), c); }
            "icon" => paint_icon(ui, egui::Pos2::new(if folds { cx + 25.0 } else { cx }, cy), s(lead, "icon"), c, 14.0),
            "lanes" => { super::lanes::paint(ui, rect, lead, t); text_x = rect.left() + super::lanes::width(lead) + 6.0; }
            "avatar" => {
                let seed = s(lead, "text").bytes().fold(7u32, |a, x| a.wrapping_mul(31).wrapping_add(x as u32));
                let pal = [t.c_accent(), t.c_accent2(), col(t.kw), col(t.str_), col(t.num), col(t.type_)];
                let ac = pal[(seed as usize) % pal.len()];
                ui.painter().circle_filled(egui::Pos2::new(cx, cy), 9.0, mixc(t.bg, &hex(ac), 0.35));
                ui.painter().text(egui::Pos2::new(cx, cy), Align2::CENTER_CENTER, s(lead, "text"), FontId::proportional(9.5), ac);
            }
            "dot" => {
                let line = s(lead, "line");
                let lc = with_alpha(t.c_dim(), 0.5);
                if line == "top" || line == "both" { ui.painter().vline(cx, rect.top()..=cy, Stroke::new(1.5_f32, lc)); }
                if line == "bottom" || line == "both" { ui.painter().vline(cx, cy..=rect.bottom(), Stroke::new(1.5_f32, lc)); }
                ui.painter().circle_filled(egui::Pos2::new(cx, cy), 4.5, c);
                ui.painter().circle_stroke(egui::Pos2::new(cx, cy), 4.5, Stroke::new(1.5_f32, t.c_bg()));
            }
            _ => {}
        }
    }
    let acts = arr(n, "actions");
    let show = hover || b(n, "alwaysActions", false);
    let aw = if show { acts.len() as f32 * 24.0 + 4.0 } else { 0.0 };
    let (tl, tr) = (text_x, (rect.right() - aw - 6.0).max(text_x));
    let clip = egui::Rect::from_min_max(egui::Pos2::new(tl, rect.top()), egui::Pos2::new(tr, rect.bottom())).intersect(ui.clip_rect());
    let tp = ui.painter().with_clip_rect(clip);
    let y = if sub.is_empty() { cy } else { rect.top() + 14.0 };
    let tcol = if b(n, "dim", false) { t.c_dim() } else { t.c_fg() };
    let mut tfont = if b(n, "mono", false) { FontId::monospace(12.5) } else { FontId::proportional(13.0) };
    if b(n, "bold", false) { tfont = FontId::proportional(13.5); }
    let tr_rect = tp.text(egui::Pos2::new(tl, y), Align2::LEFT_CENTER, s(n, "title"), tfont, if b(n, "bold", false) { t.c_accent() } else { tcol });
    let mut x = tr_rect.right() + 8.0;
    if !s(n, "detail").is_empty() { x = tp.text(egui::Pos2::new(x, y), Align2::LEFT_CENTER, s(n, "detail"), FontId::proportional(11.5), t.c_dim()).right() + 8.0; }
    for bd in arr(n, "badges") {
        let w = chip_width(ui, bd);
        if x + w > tr { break; }
        chip_paint(ui, egui::Rect::from_min_size(egui::Pos2::new(x, y - 10.0), Vec2::new(w, 20.0)).intersect(clip), bd, t);
        x += w + 5.0;
    }
    if !sub.is_empty() { tp.text(egui::Pos2::new(tl, rect.top() + 29.0), Align2::LEFT_CENTER, sub, FontId::proportional(11.5), t.c_dim()); }
    let row_clicked = resp.clicked();
    let mut acted = false;
    if show {
        for (k, a) in acts.iter().rev().enumerate() {
            let r = egui::Rect::from_min_size(egui::Pos2::new(rect.right() - 4.0 - (k as f32 + 1.0) * 24.0, rect.center().y - 11.0), Vec2::splat(22.0));
            let before = out.len();
            icon_btn_at(ui, r, &spec(a), t, ui.id().with(("act", k, rect.min.y as i32)), out);
            if out.len() > before { acted = true; }
        }
    }
    if row_clicked && !acted && !s(n, "action").is_empty() {
        out.push(UiEvent { action: s(n, "action").to_string(), payload: payload_of(n), confirm: None });
    }
}

/// `section`: cabeçalho recolhível (chevron, título em caixa alta, contador e ações) + conteúdo.
fn section_widget(ui: &mut Ui, n: &Value, inputs: &mut HashMap<String, String>, t: &Theme, out: &mut Vec<UiEvent>) {
    let key = format!("__open:{}", s(n, "id"));
    let default_open = b(n, "open", true);
    let open = inputs.entry(key.clone()).or_insert_with(|| if default_open { "true".into() } else { "false".into() }).as_str() == "true";
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::click());
    if resp.hovered() { ui.painter().rect_filled(rect, 3.0, t.c_hover()); }
    paint_icon(ui, egui::Pos2::new(rect.left() + 10.0, rect.center().y), if open { "chevron-down" } else { "chevron-right" }, t.c_dim(), 12.0);
    let title = s(n, "title").to_uppercase();
    let tw = ui.painter().text(egui::Pos2::new(rect.left() + 22.0, rect.center().y), Align2::LEFT_CENTER, &title, FontId::proportional(11.0), t.c_fg()).right();
    if let Some(c) = n.get("count").and_then(Value::as_i64) {
        let cr = egui::Rect::from_min_size(egui::Pos2::new(tw + 6.0, rect.center().y - 8.0), Vec2::new(8.0 + 6.5 * c.to_string().len() as f32, 16.0));
        ui.painter().rect_filled(cr, 8.0, mixc(t.bg, t.fg, 0.14));
        ui.painter().text(cr.center(), Align2::CENTER_CENTER, c.to_string(), FontId::proportional(10.5), t.c_fg());
    }
    let mut acted = false;
    for (k, a) in arr(n, "actions").iter().rev().enumerate() {
        let r = egui::Rect::from_min_size(egui::Pos2::new(rect.right() - 4.0 - (k as f32 + 1.0) * 24.0, rect.center().y - 11.0), Vec2::splat(22.0));
        let before = out.len();
        icon_btn_at(ui, r, &spec(a), t, ui.id().with(("sec-act", k, s(n, "id"))), out);
        if out.len() > before { acted = true; }
    }
    if resp.clicked() && !acted { inputs.insert(key, if open { "false".into() } else { "true".into() }); }
    if open {
        ui.vertical(|ui| { for (i, c) in kids(n).iter().enumerate() { ui.push_id(i, |ui| render(ui, c, inputs, t, out)); } });
    }
    ui.add_space(4.0);
}

fn tabs_widget(ui: &mut Ui, n: &Value, t: &Theme, out: &mut Vec<UiEvent>) {
    let active = s(n, "active");
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        for it in arr(n, "items") {
            let id = s(it, "id");
            let sel = id == active;
            let has_icon = !s(it, "icon").is_empty();
            let label = s(it, "label");
            let first = if has_icon { 36.0 } else { ui.painter().layout_no_wrap(label.to_string(), FontId::proportional(13.0), Color32::WHITE).size().x + 16.0 };
            let number = s(it, "badge");
            let count = (!number.is_empty()).then(|| {
                let g = ui.painter().layout_no_wrap(badge::short(number), FontId::proportional(9.5), if sel { t.c_bg() } else { t.c_fg() });
                let wide = badge::wide(g.size().x);
                (g, wide, badge::in_tab(first, has_icon, wide))
            });
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(count.as_ref().map_or(first, |c| c.2.1), 28.0), Sense::click());
            let middle = egui::Pos2::new(rect.left() + first / 2.0, rect.center().y);
            let mut tip = if s(it, "tip").is_empty() { label.to_string() } else { s(it, "tip").to_string() };
            if badge::short(number) != number { tip = format!("{tip} ({number})"); }
            let resp = if tip.is_empty() { resp } else { resp.on_hover_text(tip) };
            if resp.hovered() && !sel { ui.painter().rect_filled(rect, 4.0, t.c_hover()); }
            let tint = if sel { t.c_accent() } else if resp.hovered() { t.c_fg() } else { t.c_dim() };
            if has_icon { paint_icon(ui, middle, s(it, "icon"), tint, 16.0); }
            else { ui.painter().text(middle, Align2::CENTER_CENTER, label, FontId::proportional(13.0), tint); }
            if let Some((text, wide, (start, _))) = count {
                let br = egui::Rect::from_min_size(rect.left_top() + Vec2::new(start, 1.0), Vec2::new(wide, badge::HIGH));
                ui.painter().rect_filled(br, 7.0, if sel { t.c_accent() } else { mixc(t.bg, t.fg, 0.25) });
                ui.painter().galley(br.center() - text.size() / 2.0, text, t.c_fg());
            }
            if sel { ui.painter().hline(rect.x_range(), rect.bottom() - 1.0, Stroke::new(2.0_f32, t.c_accent())); }
            if resp.clicked() && !sel { out.push(UiEvent { action: s(n, "action").to_string(), payload: serde_json::json!({ "tab": id }), confirm: None }); }
        }
    });
    // numa linha com outras coisas o traço ficaria em pé
    if ui.layout().is_vertical() { ui.separator(); }
}

fn text_widget(ui: &mut Ui, n: &Value, t: &Theme) {
    let mut r = RichText::new(s(n, "text")).color(t.c_fg());
    match s(n, "style") {
        "title" => r = r.size(16.0).strong().color(t.c_accent()),
        "h2" => r = r.size(13.5).strong(),
        "dim" => r = r.size(12.0).color(t.c_dim()),
        "mono" => r = r.monospace().size(12.5),
        "small" => r = r.size(11.5).color(t.c_dim()),
        other => { if let Some(c) = color(other, t) { r = r.color(c); } }
    }
    if b(n, "strong", false) { r = r.strong(); }
    ui.add(egui::Label::new(r).wrap());
}

fn button_widget(ui: &mut Ui, n: &Value, t: &Theme, out: &mut Vec<UiEvent>) {
    let small = b(n, "small", false);
    let (fill, fg) = match s(n, "kind") {
        "primary" => (Some(t.c_accent()), t.c_bg()),
        "danger" => (Some(t.c_err()), Color32::WHITE),
        _ => (None, t.c_fg()),
    };
    let mut btn = egui::Button::new(RichText::new(s(n, "label")).size(if small { 12.0 } else { 13.0 }).color(fg));
    if let Some(c) = fill { btn = btn.fill(c); }
    if small { btn = btn.min_size(Vec2::new(0.0, 22.0)); }
    let mut resp = ui.add_enabled(b(n, "enabled", true), btn);
    if !s(n, "tip").is_empty() { resp = resp.on_hover_text(s(n, "tip")); }
    if resp.clicked() {
        out.push(UiEvent { action: s(n, "action").to_string(), payload: payload_of(n), confirm: n.get("confirm").and_then(Value::as_str).map(str::to_string) });
    }
}

fn badge_widget(ui: &mut Ui, n: &Value, t: &Theme) {
    let c = color(s(n, "color"), t).unwrap_or_else(|| t.c_dim());
    egui::Frame::new().fill(mixc(t.bg, &hex(c), 0.22)).corner_radius(8.0).inner_margin(egui::Margin::symmetric(7, 2)).show(ui, |ui| {
        ui.label(RichText::new(s(n, "text")).size(11.5).color(c));
    });
}

/// `split`: área principal + painel lateral redimensionável (embaixo quando falta largura).
fn split_widget(ui: &mut Ui, n: &Value, inputs: &mut HashMap<String, String>, t: &Theme, out: &mut Vec<UiEvent>) {
    let [main, side] = kids(n) else { return };
    let (w, h) = (ui.available_width(), ui.available_height());
    let frame = egui::Frame::new().fill(t.c_panel()).inner_margin(10.0);
    let id = ui.id().with("split");
    let mut body = |ui: &mut Ui| { ui.set_min_size(ui.available_size()); ui.push_id("side", |ui| render(ui, side, inputs, t, out)); };
    if w >= 720.0 {
        let panel = if s(n, "side") == "left" { egui::SidePanel::left(id.with("l")) } else { egui::SidePanel::right(id.with("r")) };
        panel.frame(frame).resizable(true).default_width(f(n, "width").unwrap_or(380.0)).width_range(280.0..=w * 0.65).show_inside(ui, &mut body);
    } else {
        egui::TopBottomPanel::bottom(id.with("b")).frame(frame).resizable(true).default_height(h * 0.5).height_range(80.0..=(h * 0.75).max(81.0)).show_inside(ui, &mut body);
    }
    // com o painel à esquerda, o conteúdo não encosta na divisória
    let gap = if w >= 720.0 && s(n, "side") == "left" { 8 } else { 0 };
    egui::CentralPanel::default().frame(egui::Frame::new().inner_margin(egui::Margin { left: gap, ..Default::default() })).show_inside(ui, |ui| { ui.push_id("main", |ui| render(ui, main, inputs, t, out)); });
}

/// Desenha `node` em `ui`. `inputs` guarda o texto dos campos (e o estado aberto/fechado das seções) entre quadros.
pub fn render(ui: &mut Ui, node: &Value, inputs: &mut HashMap<String, String>, t: &Theme, out: &mut Vec<UiEvent>) {
    match node.get("partial").and_then(Value::as_str) {
        // tradução incompleta: o original fica na tela e a parcial vai para a dica
        Some(p) => { ui.scope(|ui| render_node(ui, node, inputs, t, out)).response.on_hover_text(p); }
        None => render_node(ui, node, inputs, t, out),
    }
}

fn render_node(ui: &mut Ui, node: &Value, inputs: &mut HashMap<String, String>, t: &Theme, out: &mut Vec<UiEvent>) {
    match s(node, "t") {
        "col" => {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = f(node, "gap").unwrap_or(4.0);
                for (i, c) in kids(node).iter().enumerate() { ui.push_id(i, |ui| render(ui, c, inputs, t, out)); }
            });
        }
        "row" => {
            let body = |ui: &mut Ui, inputs: &mut HashMap<String, String>, out: &mut Vec<UiEvent>| {
                ui.spacing_mut().item_spacing.x = f(node, "gap").unwrap_or(6.0);
                for (i, c) in kids(node).iter().enumerate() {
                    if s(c, "t") == "right" {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            for (j, cc) in kids(c).iter().enumerate().rev() { ui.push_id((i, j), |ui| render(ui, cc, inputs, t, out)); }
                        });
                    } else { ui.push_id(i, |ui| render(ui, c, inputs, t, out)); }
                }
            };
            if b(node, "wrap", false) { ui.horizontal_wrapped(|ui| body(ui, inputs, out)); } else { ui.horizontal(|ui| body(ui, inputs, out)); }
        }
        "text" => text_widget(ui, node, t),
        "button" => button_widget(ui, node, t, out),
        "ibtn" => ibtn_widget(ui, node, t, out),
        "item" => item_widget(ui, node, t, out),
        "section" => section_widget(ui, node, inputs, t, out),
        "chip" => chip_widget(ui, node, t),
        "taskImage" => super::task_image::show(ui, node, t),
        "machine" => super::machine_view::show(ui, t),
        "badge" => badge_widget(ui, node, t),
        "sep" => { ui.separator(); }
        "spacer" => ui.add_space(f(node, "size").unwrap_or(8.0)),
        "spinner" => { ui.horizontal(|ui| { ui.spinner(); ui.label(RichText::new(s(node, "text")).color(t.c_dim())); }); }
        "input" => {
            let id = s(node, "id").to_string();
            let buf = inputs.entry(id).or_insert_with(|| s(node, "value").to_string());
            let r = ui.add(egui::TextEdit::singleline(buf).hint_text(s(node, "hint")).desired_width(f(node, "width").unwrap_or(f32::INFINITY)));
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && !s(node, "action").is_empty() {
                out.push(UiEvent { action: s(node, "action").to_string(), payload: payload_of(node), confirm: None });
            }
        }
        "textarea" => {
            let id = s(node, "id").to_string();
            let teid = ui.id().with(("ta", id.as_str()));
            // Ctrl+Enter dispara a ação (ex.: commitar) sem inserir quebra de linha
            if !s(node, "action").is_empty() && ui.memory(|m| m.has_focus(teid))
                && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter)) {
                out.push(UiEvent { action: s(node, "action").to_string(), payload: Value::Null, confirm: None });
            }
            let buf = inputs.entry(id).or_insert_with(|| s(node, "value").to_string());
            let rows = f(node, "rows").unwrap_or(3.0) as usize;
            ui.add(egui::TextEdit::multiline(buf).id(teid).hint_text(s(node, "hint")).desired_rows(rows).desired_width(f32::INFINITY));
        }
        "check" => {
            let id = s(node, "id").to_string();
            let buf = inputs.entry(id).or_insert_with(|| if b(node, "checked", false) { "true".into() } else { "false".into() });
            let mut on = buf == "true";
            if ui.checkbox(&mut on, s(node, "label")).changed() { *buf = if on { "true".into() } else { "false".into() }; }
        }
        "tabs" if b(node, "scroll", false) => { egui::ScrollArea::horizontal().auto_shrink([false, true]).show(ui, |ui| tabs_widget(ui, node, t, out)); }
        "tabs" => tabs_widget(ui, node, t, out),
        "graph" => super::graph::show(ui, node, t, out),
        "split" => split_widget(ui, node, inputs, t, out),
        "scroll" => {
            let fill = b(node, "fill", false);
            let mut area = egui::ScrollArea::vertical().auto_shrink([false, !fill]);
            if !fill { area = area.max_height(f(node, "height").unwrap_or(300.0)); }
            area.show(ui, |ui| {
                ui.vertical(|ui| { for (i, c) in kids(node).iter().enumerate() { ui.push_id(i, |ui| render(ui, c, inputs, t, out)); } });
            });
        }
        "table" => super::table::show(ui, node, t),
        "diff" => super::diff_view::show(ui, node, t),
        "code" if node.get("rail").is_some() => {
            let rail = &node["rail"];
            let r = ui.horizontal(|ui| { ui.add_space(super::lanes::width(rail)); code_widget(ui, node, t); }).response.rect;
            super::lanes::rail(ui, r, rail, t);
        }
        "code" => code_widget(ui, node, t),
        _ => {}
    }
}

fn code_widget(ui: &mut Ui, node: &Value, t: &Theme) {
    let h = f(node, "height").unwrap_or(200.0);
    egui::Frame::new().fill(mixc(t.bg, t.fg, 0.07)).corner_radius(6.0).inner_margin(8.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        egui::ScrollArea::both().max_height(h).auto_shrink([false, true]).show(ui, |ui| {
            ui.add(egui::Label::new(RichText::new(s(node, "text")).font(FontId::monospace(12.0)).color(t.c_fg())).wrap_mode(egui::TextWrapMode::Extend));
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Desenha a árvore sem janela (contexto egui "headless") e devolve os eventos.
    fn run(tree: &Value, inputs: &mut HashMap<String, String>) -> Vec<UiEvent> {
        let ctx = egui::Context::default();
        egui_extras::install_image_loaders(&ctx);
        let t = crate::theme::theme_at(0);
        let mut out = Vec::new();
        for _ in 0..2 {
            let _ = ctx.run(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(640.0, 700.0))), ..Default::default() }, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| render(ui, tree, inputs, t, &mut out));
            });
        }
        out
    }

    #[test]
    fn every_node_type_draws_without_panicking() {
        let tree = json!({"t":"col","children":[
            {"t":"tabs","items":[{"id":"a","label":"A"},{"id":"b","label":"B","badge":"3"},{"id":"c","icon":"history","tip":"histórico"}],"active":"a","action":"tab"},
            {"t":"text","text":"Título","style":"title"},{"t":"text","text":"x","style":"ok"},
            {"t":"row","children":[{"t":"text","text":"esq"},{"t":"right","children":[{"t":"ibtn","icon":"sync","action":"r"}]}]},
            {"t":"ibtn","icon":"plus","action":"x","tip":"adicionar"},{"t":"ibtn","icon":"check","action":"c","label":"Commit","kind":"primary"},
            {"t":"chip","text":"main","icon":"git-branch","color":"accent"},{"t":"badge","text":"1","color":"warn"},
            {"t":"item","lead":{"kind":"letter","text":"M","color":"warn"},"title":"main.rs","detail":"src","actions":[{"icon":"plus","action":"stage","tip":"stage"}]},
            {"t":"item","lead":{"kind":"dot","color":"ok","line":"both"},"title":"commit","subtitle":"abc · eu · agora","badges":[{"text":"HEAD","color":"ok"}]},
            {"t":"item","depth":1,"fold":"open","lead":{"kind":"icon","icon":"folder"},"title":"src"},{"t":"item","depth":2,"fold":"closed","title":"ext"},
            {"t":"item","lead":{"kind":"lanes","lane":0,"lanes":2,"ring":true,"hollow":true,"lines":[{"from":0,"to":0,"part":"in"},{"from":0,"to":1,"part":"out"},{"from":1,"to":1,"part":"pass"}]},"title":"merge","subtitle":"x"},
            {"t":"code","text":"a","rail":{"lanes":2,"lines":[{"to":1,"color":"ok"}]}},{"t":"item","lead":{"kind":"lanes","lines":"x"},"title":"ruim","depth":"y"},
            {"t":"item","lead":{"kind":"avatar","text":"JD"},"title":"autor"},{"t":"item","lead":{"kind":"icon","icon":"box"},"title":"c"},
            {"t":"section","id":"s1","title":"Alterações","count":2,"actions":[{"icon":"plus","action":"all"}],"children":[{"t":"text","text":"dentro"}]},
            {"t":"section","id":"s2","title":"Fechada","open":false,"children":[{"t":"text","text":"escondido"}]},
            {"t":"input","id":"q","hint":"buscar","action":"go"},{"t":"textarea","id":"msg","hint":"mensagem","action":"commit"},
            {"t":"check","id":"amend","label":"amend"},{"t":"sep"},{"t":"spacer","size":4},{"t":"spinner","text":"carregando"},
            {"t":"button","label":"Ok","action":"ok","kind":"primary"},{"t":"code","text":"let x = 1;","height":80},
            {"t":"scroll","fill":true,"children":[{"t":"text","text":"rola"}]},{"t":"desconhecido"}]});
        let mut inputs = HashMap::new();
        let ev = run(&tree, &mut inputs);
        assert!(ev.is_empty(), "sem cliques não há eventos");
        assert_eq!(inputs.get("amend").map(String::as_str), Some("false"));
        assert_eq!(inputs.get("__open:s1").map(String::as_str), Some("true"));
        assert_eq!(inputs.get("__open:s2").map(String::as_str), Some("false"));
    }

    #[test]
    fn colors_resolve_by_name_and_hex() {
        let t = crate::theme::theme_at(0);
        assert!(color("ok", t).is_some() && color("#ff0000", t).is_some());
        assert!(color("", t).is_none() && color("naoexiste", t).is_none() && color("#zzz", t).is_none());
    }

    #[test]
    fn spec_reads_defaults() {
        let sp = spec(&json!({"icon":"plus","action":"a"}));
        assert!(sp.enabled && sp.confirm.is_none() && sp.payload.is_null());
    }
}
