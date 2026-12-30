//! Letras da interface: as do egui, com a de largura fixa de reserva para os sinais que faltam na outra (→, ✓…).
use eframe::egui::{Context, FontDefinitions, FontFamily};

pub fn install(ctx: &Context) {
    let mut f = FontDefinitions::default();
    let spare: Vec<String> = f.families[&FontFamily::Monospace].clone();
    let main = f.families.entry(FontFamily::Proportional).or_default();
    for name in spare { if !main.contains(&name) { main.push(name); } }
    ctx.set_fonts(f);
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::FontId;

    #[test]
    fn arrows_are_drawn_and_the_letters_stay_the_same() {
        let (old, new) = (Context::default(), Context::default());
        install(&new);
        for c in [&old, &new] { let _ = c.run(Default::default(), |_| {}); }
        let id = FontId::proportional(15.0);
        let has = |c: &Context, x: char| c.fonts(|f| f.has_glyph(&id, x));
        assert!(!has(&old, '→') && ['→', '←', '♥', 'ã'].iter().all(|x| has(&new, *x)));
        for x in "abcXYZ019 ãç—".chars() { assert_eq!(old.fonts(|f| f.glyph_width(&id, x)), new.fonts(|f| f.glyph_width(&id, x)), "{x}"); }
    }
}
