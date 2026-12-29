//! Símbolos usados pela extensão Agents têm desenho nas fontes do Ced (sem quadradinhos).
use eframe::egui::{self, FontId};

#[test]
fn agents_only_uses_symbols_the_font_has() {
    let ctx = egui::Context::default();
    let _ = ctx.run(egui::RawInput::default(), |_| {});
    let mut missing = Vec::new();
    for b in super::bundled::EXTENSIONS.iter().filter(|b| b.id == "agents") {
        let code: String = b.code.lines().filter(|l| !l.trim_start().starts_with("//") && !l.trim_start().starts_with("/*")).collect();
        for c in code.chars().filter(|c| !c.is_ascii()) { if !ctx.fonts(|f| f.has_glyph(&FontId::proportional(13.0), c)) { missing.push((b.id, c)); } }
    }
    missing.sort();
    missing.dedup();
    assert!(missing.is_empty(), "{missing:?}");
}
