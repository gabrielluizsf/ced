//! Quanto custa um quadro do Ced desenhado só pelo processador, dividido por etapa.
use super::{damage, raster::Raster};
use eframe::{egui, App as _};

/// Tempo de processador só deste fio: outros programas não entram na conta.
fn cpu() -> f64 { std::fs::read_to_string("/proc/thread-self/schedstat").ok().and_then(|s| s.split(' ').next()?.parse::<f64>().ok()).unwrap_or(0.0) / 1e6 }

fn scene(name: &str, project: bool, typing: bool) {
    let (w, h) = (1366, 768);
    let d = std::env::temp_dir().join(format!("ced-soft-{}", std::process::id()));
    let ctx = egui::Context::default();
    egui_extras::install_image_loaders(&ctx);
    let mut app = crate::app::App::new(ctx.clone(), crate::settings::Settings::load(&d.join("settings.ini")));
    if project { 
        // uma cópia: o Ced salva sozinho o que é digitado
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("a.rs"), include_str!("../app.rs")).unwrap();
        app.set_root(&d.to_string_lossy());
        app.open_doc(&d.join("a.rs").to_string_lossy());
    }
    let (mut r, mut last, mut px) = (Raster::default(), Vec::new(), vec![0; w * h]);
    // interface, malhas, tela inteira, só o que mudou
    let mut t: [Vec<f64>; 4] = Default::default();
    for i in 0..90 {
        let mut events = Vec::new();
        if typing && i > 40 && i % 2 == 0 { events.push(egui::Event::Text("x".into())); }
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w as f32, h as f32))), time: Some(i as f64 / 30.0), max_texture_side: Some(8192), events, ..Default::default() };
        let mut lap = cpu();
        let mut took = |k: usize| { let now = cpu(); if i >= 50 { t[k].push(now - lap); } lap = now; };
        let out = ctx.run(input, |c| app.update(c, &mut eframe::Frame::_new_kittest()));
        took(0);
        let touched: Vec<_> = out.textures_delta.set.iter().filter(|(id, t)| *id != egui::TextureId::default() || t.is_whole()).map(|x| x.0).collect();
        r.update(&out.textures_delta);
        let prims = ctx.tessellate(out.shapes, 1.0);
        took(1);
        r.paint(&mut px, w, h, 1.0, egui::Color32::BLACK, &prims, 1, &[[0, 0, w, h]]);
        took(2);
        r.paint(&mut px, w, h, 1.0, egui::Color32::BLACK, &prims, 1, &damage::changed(&last, &prims, &touched, w, h, 1.0));
        took(3);
        last = prims;
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    for v in &mut t { v.sort_by(f64::total_cmp); }
    println!("{name}: interface {:.2} ms, malhas {:.2} ms, tela inteira {:.2} ms, só o que mudou {:.2} ms", t[0][20], t[1][20], t[2][20], t[3][20]);
    if let Ok(f) = std::env::var("CED_SOFT_PNG") {
        let bytes: Vec<u8> = px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
        image::save_buffer(format!("{f}-{name}.png"), &bytes, w as u32, h as u32, image::ColorType::Rgb8).unwrap();
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
#[ignore = "medida: rode com --release --ignored --nocapture"]
fn one_frame() { scene("inicio", false, false); scene("codigo", true, false); scene("digitando", true, true); }
