//! Temas: paleta de UI + sintaxe. Os sete que vêm no Ced; a lista com os das extensões fica em `theme_list`.
use eframe::egui::{self, Color32};

#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub id: &'static str,
    pub name: &'static str,
    pub bg: &'static str,
    pub panel: &'static str,
    pub fg: &'static str,
    pub dim: &'static str,
    pub accent: &'static str,
    pub accent2: &'static str,
    pub err: &'static str,
    pub warn: &'static str,
    pub kw: &'static str,
    pub str_: &'static str,
    pub num: &'static str,
    pub com: &'static str,
    pub type_: &'static str,
    pub fn_: &'static str,
}

macro_rules! th { ($id:expr, $name:expr, $($c:expr),+ $(,)?) => { Theme::new($id, $name, [$($c),+]) }; }

pub static THEMES: [Theme; 7] = [
    th!("phosphor", "Phosphor", "#0a120d", "#0f1a13", "#d2f5dc", "#5f8a6c", "#3dff8f", "#19d3b0", "#ff5c6c", "#ffd166", "#4df0a0", "#e8d36a", "#ff9f6b", "#4f7a5c", "#19d3b0", "#a8ffcf"),
    th!("cyber", "Cyber", "#0d0b1a", "#151129", "#e8e4ff", "#7a73a8", "#ff3fd8", "#1fe5ff", "#ff4d6d", "#ffd23f", "#ff3fd8", "#ffd23f", "#ff8e3f", "#5b5589", "#1fe5ff", "#9ad8ff"),
    th!("amber", "Amber", "#130d04", "#1b1307", "#ffe6b8", "#8f7448", "#ffb000", "#ff7a1a", "#ff5a4d", "#ffe066", "#ffb000", "#c8e07a", "#ff7a1a", "#7a6338", "#ffd27a", "#ffcb6b"),
    th!("ice", "Ice", "#08111d", "#0d1a2b", "#d8ecff", "#5f80a3", "#38bdf8", "#818cf8", "#fb7185", "#fcd34d", "#38bdf8", "#a7f3d0", "#fda4af", "#4b6a8a", "#818cf8", "#7dd3fc"),
    th!("crimson", "Crimson", "#150a0d", "#1f1015", "#ffe3e6", "#9a6b73", "#ff3d57", "#ff9d5c", "#ff6b81", "#ffd166", "#ff3d57", "#ffd166", "#ff9d5c", "#7d4a53", "#ff9d5c", "#ffb3be"),
    th!("violet", "Violet", "#110c1b", "#19112a", "#ece4ff", "#8573a8", "#a78bfa", "#34d399", "#fb7185", "#fbbf24", "#a78bfa", "#86efac", "#fbbf24", "#5e4f80", "#34d399", "#c4b5fd"),
    th!("paper", "Paper", "#f5f2ea", "#ebe6d9", "#1d2733", "#7a8594", "#0a7a55", "#b45309", "#c62828", "#b45309", "#0a7a55", "#9a6700", "#b45309", "#8a95a3", "#0369a1", "#1d4ed8"),
];

#[allow(dead_code)]
#[cfg(test)]
pub fn theme_count() -> usize { THEMES.len() }
#[allow(dead_code)]
#[cfg(test)]
pub fn theme_at(i: usize) -> &'static Theme { &THEMES[i % THEMES.len()] }
pub use crate::theme_list::theme_find;

/// Contraste entre duas cores, de 1 (iguais) a 21 (preto e branco), pela fórmula da WCAG.
pub fn contrast(a: &str, b: &str) -> f64 {
    let light = |hex: &str| {
        let (r, g, b) = hex_rgb(hex).unwrap_or((0, 0, 0));
        let f = |x: u8| { let x = x as f64 / 255.0; if x <= 0.03928 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) } };
        0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b) + 0.05
    };
    let (a, b) = (light(a), light(b));
    a.max(b) / a.min(b)
}

pub fn hex_rgb(hex: &str) -> Option<(u8, u8, u8)> {
    let h = hex.strip_prefix('#')?;
    if h.len() != 6 || !h.is_ascii() { return None; }
    let v = u32::from_str_radix(h, 16).ok()?;
    Some(((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

pub fn col(hex: &str) -> Color32 {
    let (r, g, b) = hex_rgb(hex).unwrap_or((255, 0, 255));
    Color32::from_rgb(r, g, b)
}

/// "#rrggbb" entre duas cores, com t em 0..1.
pub fn mix(a: &str, b: &str, t: f64) -> String {
    let (ar, ag, ab) = hex_rgb(a).unwrap_or((0, 0, 0));
    let (br, bg, bb) = hex_rgb(b).unwrap_or((0, 0, 0));
    let f = |x: u8, y: u8| (x as f64 + (y as f64 - x as f64) * t + 0.5) as u8;
    format!("#{:02x}{:02x}{:02x}", f(ar, br), f(ag, bg), f(ab, bb))
}

pub fn mixc(a: &str, b: &str, t: f64) -> Color32 { col(&mix(a, b, t)) }

pub fn with_alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
}

impl Theme {
    /// Cores na ordem de `colors`.
    pub const fn new(id: &'static str, name: &'static str, c: [&'static str; 14]) -> Theme {
        Theme { id, name, bg: c[0], panel: c[1], fg: c[2], dim: c[3], accent: c[4], accent2: c[5],
                err: c[6], warn: c[7], kw: c[8], str_: c[9], num: c[10], com: c[11], type_: c[12], fn_: c[13] }
    }
    pub fn colors(&self) -> [&'static str; 14] {
        [self.bg, self.panel, self.fg, self.dim, self.accent, self.accent2, self.err, self.warn, self.kw, self.str_, self.num, self.com, self.type_, self.fn_]
    }
    /// Muda com qualquer cor: o id sozinho não basta, porque uma extensão atualizada pode trocar as cores.
    pub fn key(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (self.id, self.colors()).hash(&mut h);
        h.finish()
    }
    pub fn is_light(&self) -> bool {
        let (r, g, b) = hex_rgb(self.bg).unwrap_or((0, 0, 0));
        (r as u32 * 299 + g as u32 * 587 + b as u32 * 114) / 1000 > 128
    }
    pub fn c_bg(&self) -> Color32 { col(self.bg) }
    pub fn c_panel(&self) -> Color32 { col(self.panel) }
    pub fn c_fg(&self) -> Color32 { col(self.fg) }
    pub fn c_dim(&self) -> Color32 { col(self.dim) }
    pub fn c_accent(&self) -> Color32 { col(self.accent) }
    pub fn c_accent2(&self) -> Color32 { col(self.accent2) }
    pub fn c_err(&self) -> Color32 { col(self.err) }
    pub fn c_warn(&self) -> Color32 { col(self.warn) }
    /// Linha/borda sutil entre painéis.
    pub fn c_line(&self) -> Color32 { mixc(self.panel, self.fg, 0.16) }
    pub fn c_hover(&self) -> Color32 { mixc(self.panel, self.accent, 0.14) }
    pub fn c_select(&self) -> Color32 { mixc(self.bg, self.accent, 0.28) }

    /// Aplica a paleta ao egui (cores, cantos, espaçamentos).
    pub fn apply(&self, ctx: &egui::Context) {
        ctx.set_theme(if self.is_light() { egui::Theme::Light } else { egui::Theme::Dark });
        let mut v = if self.is_light() { egui::Visuals::light() } else { egui::Visuals::dark() };
        let (bg, panel, fg, dim, acc) = (self.c_bg(), self.c_panel(), self.c_fg(), self.c_dim(), self.c_accent());
        v.override_text_color = Some(fg);
        v.panel_fill = panel;
        v.window_fill = panel;
        v.extreme_bg_color = bg;
        v.faint_bg_color = mixc(self.panel, self.bg, 0.5);
        v.code_bg_color = mixc(self.bg, self.fg, 0.08);
        v.hyperlink_color = self.c_accent2();
        v.warn_fg_color = self.c_warn();
        v.error_fg_color = self.c_err();
        v.window_stroke = egui::Stroke::new(1.0_f32, self.c_line());
        v.window_corner_radius = 8.0.into();
        v.menu_corner_radius = 6.0.into();
        v.selection.bg_fill = self.c_select();
        v.selection.stroke = egui::Stroke::new(1.0_f32, acc);
        let line = self.c_line();
        let w = &mut v.widgets;
        w.noninteractive.bg_fill = panel;
        w.noninteractive.weak_bg_fill = panel;
        w.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, line);
        w.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, fg);
        w.inactive.bg_fill = mixc(self.panel, self.fg, 0.07);
        w.inactive.weak_bg_fill = mixc(self.panel, self.fg, 0.07);
        w.inactive.bg_stroke = egui::Stroke::new(1.0_f32, line);
        w.inactive.fg_stroke = egui::Stroke::new(1.0_f32, fg);
        w.hovered.bg_fill = self.c_hover();
        w.hovered.weak_bg_fill = self.c_hover();
        w.hovered.bg_stroke = egui::Stroke::new(1.0_f32, acc);
        w.hovered.fg_stroke = egui::Stroke::new(1.5_f32, fg);
        w.active.bg_fill = mixc(self.panel, self.accent, 0.28);
        w.active.weak_bg_fill = mixc(self.panel, self.accent, 0.28);
        w.active.bg_stroke = egui::Stroke::new(1.0_f32, acc);
        w.active.fg_stroke = egui::Stroke::new(2.0_f32, fg);
        w.open.bg_fill = self.c_hover();
        w.open.weak_bg_fill = self.c_hover();
        for x in [&mut w.noninteractive, &mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
            x.corner_radius = 5.0.into();
        }
        let _ = dim;
        ctx.set_visuals(v);
        ctx.style_mut(|s| {
            s.spacing.item_spacing = egui::vec2(8.0, 6.0);
            s.spacing.button_padding = egui::vec2(10.0, 4.0);
            s.interaction.tooltip_delay = 0.25;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_never_null() {
        assert_eq!(theme_find("ice").id, "ice");
        assert_eq!(theme_find("nao-existe").id, "phosphor");
        assert_eq!(theme_at(theme_count()).id, THEMES[0].id);
    }

    #[test]
    fn hex_parse() {
        assert_eq!(hex_rgb("#0a120d"), Some((10, 18, 13)));
        assert_eq!(hex_rgb("0a120d"), None);
        assert_eq!(hex_rgb("#12"), None);
        assert_eq!(hex_rgb("#zzzzzz"), None);
    }

    #[test]
    fn mix_ends_and_middle() {
        assert_eq!(mix("#000000", "#ffffff", 0.0), "#000000");
        assert_eq!(mix("#000000", "#ffffff", 1.0), "#ffffff");
        assert_eq!(mix("#000000", "#ffffff", 0.5), "#808080");
    }

    #[test]
    fn all_colors_valid() {
        for t in THEMES.iter() {
            for c in t.colors() {
                assert!(hex_rgb(c).is_some(), "{} tem cor inválida {}", t.id, c);
            }
        }
        assert!(theme_find("paper").is_light());
        assert!(!theme_find("phosphor").is_light());
    }

    #[test]
    fn applying_a_theme_keeps_egui_on_the_same_color_mode() {
        let ctx = egui::Context::default();
        let dark = theme_find("phosphor");
        dark.apply(&ctx);
        assert_eq!(ctx.theme(), egui::Theme::Dark);
        assert_eq!(ctx.style().visuals.window_fill, dark.c_panel());

        let light = theme_find("paper");
        light.apply(&ctx);
        assert_eq!(ctx.theme(), egui::Theme::Light);
        assert_eq!(ctx.style().visuals.window_fill, light.c_panel());
    }
}
