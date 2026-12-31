use super::raster::Raster;
use eframe::egui::{self, epaint, Color32, Pos2, Rect, TextureId};

fn white() -> Raster { let mut r = Raster::default(); r.update(&set(1, 1, vec![Color32::WHITE])); r }
fn set(w: usize, h: usize, px: Vec<Color32>) -> egui::TexturesDelta {
    egui::TexturesDelta { set: vec![(TextureId::default(), epaint::ImageDelta::full(egui::ColorImage { size: [w, h], pixels: px }, egui::TextureOptions::LINEAR))], free: vec![] }
}
fn prim(m: epaint::Mesh, clip: Rect) -> egui::ClippedPrimitive { egui::ClippedPrimitive { clip_rect: clip, primitive: epaint::Primitive::Mesh(m) } }
fn all() -> Rect { Rect::from_min_size(Pos2::ZERO, egui::vec2(100.0, 100.0)) }
fn paint(r: &Raster, p: &[egui::ClippedPrimitive], scale: f32, threads: usize) -> Vec<u32> { let mut o = vec![7; 100 * 100]; r.paint(&mut o, 100, 100, scale, Color32::from_rgb(1, 2, 3), p, threads, &[[0, 0, 100, 100]]); o }

#[test]
fn a_box_fills_exactly_its_pixels() {
    let mut m = epaint::Mesh::default();
    m.add_colored_rect(Rect::from_min_max(Pos2::new(10.0, 20.0), Pos2::new(30.0, 25.0)), Color32::from_rgb(255, 0, 128));
    let o = paint(&white(), &[prim(m, all())], 1.0, 1);
    for (i, p) in o.iter().enumerate() { let (x, y) = (i % 100, i / 100); assert_eq!(*p, if (10..30).contains(&x) && (20..25).contains(&y) { 0xff0080 } else { 0x010203 }, "{x} {y}"); }
}

#[test]
fn see_through_shapes_have_no_seam_or_hole() {
    // um leque de triângulos com transparência: cada pixel de dentro é pintado uma vez só
    let mut m = epaint::Mesh::default();
    let c = Color32::from_rgba_premultiplied(100, 100, 100, 100);
    m.colored_vertex(Pos2::new(50.3, 49.7), c);
    for i in 0..23 { let a = i as f32 / 23.0 * std::f32::consts::TAU; m.colored_vertex(Pos2::new(50.3 + 40.0 * a.cos(), 49.7 + 40.0 * a.sin()), c); }
    for i in 0..23 { m.add_triangle(0, 1 + i, 1 + (i + 1) % 23); }
    let o = paint(&white(), &[prim(m, all())], 1.0, 1);
    let inside = o[50 * 100 + 50];
    assert_ne!(inside, 0x010203);
    for (i, p) in o.iter().enumerate() {
        let d = ((i % 100) as f32 + 0.5 - 50.3).hypot((i / 100) as f32 + 0.5 - 49.7);
        assert!(*p == inside || *p == 0x010203, "pintado duas vezes: {p:06x}");
        if d < 39.0 { assert_eq!(*p, inside, "buraco em {i}"); } else if d > 41.0 { assert_eq!(*p, 0x010203); }
    }
}

#[test]
fn pictures_keep_every_pixel_and_the_cut() {
    let px: Vec<Color32> = (0..64).map(|i| Color32::from_rgb(i * 4, 255 - i * 3, i)).collect();
    let mut r = Raster::default();
    r.update(&set(8, 8, px.clone()));
    let mut m = epaint::Mesh::default();
    m.add_rect_with_uv(Rect::from_min_size(Pos2::new(4.0, 6.0), egui::vec2(8.0, 8.0)), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
    let o = paint(&r, &[prim(m, Rect::from_min_max(Pos2::new(4.0, 6.0), Pos2::new(9.0, 14.0)))], 1.0, 1);
    for y in 0..8 { for x in 0..8 { let c = px[y * 8 + x]; let want = if x < 5 { (c.r() as u32) << 16 | (c.g() as u32) << 8 | c.b() as u32 } else { 0x010203 }; assert_eq!(o[(y + 6) * 100 + x + 4], want, "{x} {y}"); } }
}

#[test]
fn many_threads_draw_the_same_and_strange_shapes_do_not_break() {
    let mut m = epaint::Mesh::default();
    for (i, p) in [(5.2, 3.1), (90.7, 40.4), (33.3, 97.9), (-1e12, 50.0), (f32::NAN, 3.0), (50.0, 1e12)].iter().enumerate() { m.colored_vertex(Pos2::new(p.0, p.1), Color32::from_rgb(40 * i as u8, 200, 90)); }
    m.indices = vec![0, 1, 2, 3, 1, 2, 4, 1, 2, 0, 5, 2, 0, 0, 0, 0, 1, 99];
    let p = [prim(m, Rect::EVERYTHING)];
    for scale in [1.0, 1.25, 2.0] { let one = paint(&white(), &p, scale, 1); for n in [2, 3, 4, 200] { assert!(paint(&white(), &p, scale, n) == one, "{scale} {n}"); } }
    white().paint(&mut [], 0, 0, 1.0, Color32::BLACK, &p, 2, &[[0, 0, 9, 9]]);
}

#[test]
fn drawing_only_what_changed_gives_the_same_screen() {
    let d = std::env::temp_dir().join(format!("ced-damage-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("a.rs"), "fn main() {\n    let x = 1;\n}\n".repeat(30)).unwrap();
    let ctx = egui::Context::default();
    egui_extras::install_image_loaders(&ctx);
    let mut app = crate::app::App::new(ctx.clone(), crate::settings::Settings::load(&d.join("settings.ini")));
    let (w, h) = (900, 600);
    let (mut time, mut r) = (0.0, Raster::default());
    for scale in [1.0, 1.25] {
        let (mut last, mut kept) = (Vec::new(), vec![0; w * h]);
        ctx.set_pixels_per_point(scale);
        let mut small = 0;
        for i in 0..60 {
            use eframe::App as _;
            time += 1.0 / 30.0;
            // a tela de início, depois o projeto: digitar, passar o mouse, rolar
            if i == 15 { app.set_root(&d.to_string_lossy()); app.open_doc(&d.join("a.rs").to_string_lossy()); }
            let mut events = vec![egui::Event::PointerMoved(Pos2::new(20.0 + 13.0 * i as f32, 10.0 + 9.0 * i as f32))];
            if i > 20 && i % 3 == 0 { events.push(egui::Event::Text("ç".into())); }
            if i > 40 { events.push(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, -17.0), modifiers: Default::default() }); }
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(w as f32, h as f32) / scale)), time: Some(time), events, max_texture_side: Some(8192), ..Default::default() };
            let out = ctx.run(input, |c| app.update(c, &mut eframe::Frame::_new_kittest()));
            r.update(&out.textures_delta);
            let touched: Vec<_> = out.textures_delta.set.iter().filter(|(id, t)| *id != TextureId::default() || t.is_whole()).map(|x| x.0).collect();
            let prims = ctx.tessellate(out.shapes, out.pixels_per_point);
            let areas = if i == 0 { vec![[0, 0, w, h]] } else { super::damage::changed(&last, &prims, &touched, w, h, scale) };
            if areas.iter().map(|a| (a[2] - a[0]) * (a[3] - a[1])).sum::<usize>() * 2 < w * h { small += 1; }
            r.paint(&mut kept, w, h, scale, Color32::BLACK, &prims, 2, &areas);
            let mut full = vec![0; w * h];
            r.paint(&mut full, w, h, scale, Color32::BLACK, &prims, 1, &[[0, 0, w, h]]);
            assert!(kept == full, "quadro {i} em {scale}: {} pixels diferentes", kept.iter().zip(&full).filter(|(a, b)| a != b).count());
            r.free(&out.textures_delta);
            last = prims;
        }
        assert!(small > 30, "quase tudo foi redesenhado: {small}");
    }
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn a_row_of_one_color_equals_pixel_by_pixel() {
    // todas as transparências, sobre todos os tons
    let mut r = Raster::default();
    r.update(&set(1, 1, vec![Color32::WHITE]));
    for a in 0..=255u8 {
        let c = Color32::from_rgba_premultiplied(a, a / 2, a / 3, a);
        let mut m = epaint::Mesh::default();
        m.add_colored_rect(all(), c);
        for back in [0u8, 1, 77, 128, 254, 255] {
            let mut o = vec![0; 100 * 100];
            r.paint(&mut o, 100, 100, 1.0, Color32::from_gray(back), &[prim(m.clone(), all())], 1, &[[0, 0, 100, 100]]);
            let want = |s: u8| ((s as f64 + back as f64 * (255 - a) as f64 / 255.0).round() as u32).min(255);
            assert_eq!(o[5050], want(c.r()) << 16 | want(c.g()) << 8 | want(c.b()), "{a} {back}");
            assert!(o.iter().all(|p| *p == o[0]));
        }
    }
}

#[test]
fn slices_joined_or_apart_paint_the_same_pixels() {
    // círculos, ovais, cantos e formas com pontas para dentro (que não podem ser juntadas)
    for case in 0..60 {
        let k = case as f32;
        let n = 3 + case % 40;
        let c = Color32::from_rgba_premultiplied(90, 60, 30, 100);
        let mut m = epaint::Mesh::default();
        for i in 0..n {
            let a = i as f32 / n as f32 * std::f32::consts::TAU + k;
            let r = 10.0 + k * 0.7 + if case % 4 == 3 { 9.0 * (a * 5.0).sin() } else { 0.0 };
            m.colored_vertex(Pos2::new(48.3 + k * 0.13 + r * a.cos(), 51.9 + r * a.sin() * (0.3 + 0.02 * k)), c);
        }
        let mut apart = m.clone();
        for i in 2..n as u32 { m.add_triangle(i - 1, 0, i); apart.add_triangle(0, i, i - 1); }
        for area in [[0, 0, 100, 100], [32, 32, 64, 96]] {
            let go = |m: &epaint::Mesh| { let mut o = vec![0; 100 * 100]; white().paint(&mut o, 100, 100, 1.0, Color32::from_rgb(9, 99, 199), &[prim(m.clone(), all())], 1, &[area]); o };
            assert!(go(&m) == go(&apart), "caso {case}");
        }
    }
}
