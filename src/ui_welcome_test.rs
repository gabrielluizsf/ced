//! A lista de pastas recentes da tela inicial.
use crate::app::App;
use eframe::egui;

fn texts(shape: &egui::Shape, out: &mut Vec<String>) {
    match shape {
        egui::Shape::Text(t) => out.push(t.galley.text().to_string()),
        egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, out)),
        _ => {}
    }
}

#[test]
fn recent_folders_show_only_the_name() {
    let base = std::env::temp_dir().join(format!("ced-welcome-{}", std::process::id()));
    let project = base.join("meu-projeto").to_string_lossy().into_owned();
    let ctx = egui::Context::default();
    let mut settings = crate::settings::Settings::load(&base.join("settings.ini"));
    settings.recent = vec![project.clone()];
    let mut app = App::new(ctx.clone(), settings);
    let mut seen = Vec::new();
    for _ in 0..2 {
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1000.0, 800.0))), ..Default::default() };
        let out = ctx.run(input, |ctx| { egui::CentralPanel::default().show(ctx, |ui| app.ui_welcome(ui)); });
        seen.clear();
        out.shapes.iter().for_each(|s| texts(&s.shape, &mut seen));
    }
    assert!(seen.iter().any(|t| t == "meu-projeto"), "{seen:?}");
    assert!(!seen.iter().any(|t| t.contains(&project)), "o caminho não aparece: {seen:?}");
}
