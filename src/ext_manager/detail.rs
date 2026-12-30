//! O que uma extensão faz, o que pode fazer, de onde veio, e o botão de remover.
use super::{key_of, switch, tool, Act};
use crate::app::App;
use crate::ext::bundled::always_on;
use crate::ext::manifest::Risk;
use crate::ext::translator::both;
use crate::ext::{ExtInfo, State};
use crate::i18n::{tr, tr_args};
use crate::theme::{mixc, with_alpha, Theme};
use eframe::egui::{self, Color32, CursorIcon, Frame, Id, Margin, RichText, Sense, Stroke, Ui, Vec2};

fn risk_color(r: Risk, t: &Theme) -> Color32 { match r { Risk::Danger => t.c_err(), Risk::Warn => t.c_warn(), Risk::Info => t.c_dim() } }

fn title(ui: &mut Ui, text: &str, t: &Theme) {
    ui.add_space(14.0);
    ui.label(RichText::new(text).size(12.0).strong().color(t.c_dim()));
    ui.add_space(4.0);
}

/// Uma linha com um ponto colorido na frente.
fn dotted(ui: &mut Ui, text: &str, dot: Color32, color: Color32) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let (r, _) = ui.allocate_exact_size(Vec2::new(8.0, 17.0), Sense::hover());
        ui.painter().circle_filled(r.center(), 3.0, dot);
        ui.add(egui::Label::new(RichText::new(text).size(13.0).color(color)).wrap());
    });
}

impl App {
    /// `back`: a tela é estreita e a lista está escondida atrás destes detalhes.
    pub(super) fn ext_detail(&self, ui: &mut Ui, i: &ExtInfo, back: bool, act: &mut Option<Act>) {
        let (t, m) = (self.theme, &i.manifest);
        if back {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::hover());
            if tool(ui, r, Id::new("ext-back"), "arrow-left", tr("Back"), t.c_dim(), t.c_fg(), t) { *act = Some(Act::Pick(None)); }
        }
        Frame::new().fill(mixc(t.bg, t.fg, 0.03)).corner_radius(12.0).inner_margin(Margin::same(20)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.horizontal(|ui| {
                let (tile, _) = ui.allocate_exact_size(Vec2::splat(52.0), Sense::hover());
                self.ext_tile(ui, i, tile, if i.state == State::Off { t.c_dim() } else { t.c_accent() });
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.add_space(5.0);
                    ui.add(egui::Label::new(RichText::new(self.ext_text(i, &m.name)).size(18.0).strong().color(t.c_fg())).truncate());
                    let kind = if i.bundled { tr("built-in").to_string() } else { format!("v{}", m.version) };
                    let by = if i.bundled || m.author.is_empty() { kind } else { format!("{kind}  ·  {}", m.author) };
                    ui.add(egui::Label::new(RichText::new(by).size(12.0).color(t.c_dim())).truncate());
                });
            });
            if !m.description.is_empty() {
                ui.add_space(10.0);
                ui.label(RichText::new(self.ext_text(i, &m.description)).size(14.0).color(mixc(t.dim, t.fg, 0.7)));
            }
            let problem = match &i.state {
                State::Failed(e) => Some((tr_args("error: {e}", &[("e", e)]), t.c_err())),
                State::Blocked(e) => Some((tr_args("blocked: {e}", &[("e", &tr(e))]), t.c_warn())),
                State::Active | State::Off => None,
            };
            if let Some((text, c)) = problem {
                ui.add_space(10.0);
                Frame::new().fill(with_alpha(c, 0.1)).corner_radius(7.0).inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| ui.label(RichText::new(text).size(13.0).color(c)));
            }
            if !m.modifies.is_empty() {
                title(ui, tr("What it changes"), t);
                for l in &m.modifies { dotted(ui, &self.ext_text(i, l), with_alpha(t.c_accent(), 0.7), t.c_fg()); }
            }
            let lines = m.permissions.lines();
            if !lines.is_empty() {
                title(ui, tr("Permissions"), t);
                for l in lines { dotted(ui, &both(&l.text, &l.original), risk_color(l.risk, t), t.c_fg()); }
            }
            if let Some(g) = self.ext.reg.get(&m.id).filter(|_| !i.bundled) {
                title(ui, tr("Source"), t);
                ui.add(egui::Label::new(RichText::new(&g.source).size(13.0).color(t.c_dim())).wrap());
            }
            if !always_on(&m.id) || !i.bundled { self.ext_detail_foot(ui, i, act); }
        });
    }

    fn ext_detail_foot(&self, ui: &mut Ui, i: &ExtInfo, act: &mut Option<Act>) {
        let t = self.theme;
        ui.add_space(16.0);
        let (line, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
        ui.painter().rect_filled(line, 0.0, t.c_line());
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.set_min_height(28.0);
            if matches!(i.state, State::Active | State::Off) {
                let on = i.state == State::Active;
                let (r, _) = ui.allocate_exact_size(switch::SIZE, Sense::hover());
                if switch::show(ui, r, Id::new(("ext-switch-big", key_of(i))), on, t) { *act = Some(Act::Turn(i.manifest.id.clone(), !on)); }
                ui.label(RichText::new(if on { tr("On") } else { tr("Off") }).size(13.0).color(t.c_dim()));
            }
            if i.bundled { return; }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // o segundo clique é que remove
                let sure_id = Id::new(("ext-sure", &i.manifest.id));
                let sure = ui.data(|d| d.get_temp::<bool>(sure_id)).unwrap_or(false);
                let text = if sure { tr("Remove for good") } else { tr("Remove") };
                let b = egui::Button::new(RichText::new(text).size(13.0).color(t.c_err())).fill(with_alpha(t.c_err(), if sure { 0.2 } else { 0.06 })).stroke(Stroke::new(1.0_f32, with_alpha(t.c_err(), if sure { 1.0 } else { 0.35 }))).corner_radius(7.0).min_size(Vec2::new(84.0, 28.0));
                let r = ui.add(b).on_hover_cursor(CursorIcon::PointingHand);
                if r.clicked() && sure { *act = Some(Act::Remove(i.manifest.id.clone())); }
                if r.clicked() || r.clicked_elsewhere() { ui.data_mut(|d| d.insert_temp(sure_id, r.clicked() && !sure)); }
            });
        });
    }
}
