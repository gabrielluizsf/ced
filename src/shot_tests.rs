//! Imagem da interface sem abrir janela, para conferir o visual:
//! `CED_SHOT=/tmp/ced.png XDG_CONFIG_HOME=/tmp/vazio cargo test shot -- --ignored`.

use crate::app::App;
use crate::settings::Settings;
use eframe::egui::{self, epaint, Color32, Pos2, Rect, TextureId};
use eframe::App as _;
use std::collections::HashMap;

struct Tex { w: usize, h: usize, px: Vec<Color32> }

fn apply(texs: &mut HashMap<TextureId, Tex>, delta: &egui::TexturesDelta) {
    for (id, d) in &delta.set {
        let [w, h] = d.image.size();
        let px: Vec<Color32> = match &d.image { epaint::ImageData::Color(c) => c.pixels.clone(), epaint::ImageData::Font(f) => f.srgba_pixels(None).collect() };
        match d.pos {
            None => { texs.insert(*id, Tex { w, h, px }); }
            Some([x, y]) => { let t = texs.get_mut(id).unwrap(); for r in 0..h { let at = (y + r) * t.w + x; t.px[at..at + w].copy_from_slice(&px[r * w..(r + 1) * w]); } }
        }
    }
}

fn raster(prims: &[egui::ClippedPrimitive], texs: &HashMap<TextureId, Tex>, w: usize, h: usize) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    for p in prims {
        let epaint::Primitive::Mesh(m) = &p.primitive else { continue };
        let Some(t) = texs.get(&m.texture_id) else { continue };
        let c = p.clip_rect;
        for tri in m.indices.chunks(3) {
            let v = [m.vertices[tri[0] as usize], m.vertices[tri[1] as usize], m.vertices[tri[2] as usize]];
            let side = |a: Pos2, b: Pos2, p: Pos2| (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
            let area = side(v[0].pos, v[1].pos, v[2].pos);
            if area == 0.0 { continue; }
            // a mesma conta para os dois triângulos que dividem a aresta; o zero fica com um deles só
            let above = |a: Pos2, b: Pos2, p: Pos2| if (a.x, a.y) < (b.x, b.y) { side(a, b, p) >= 0.0 } else { side(b, a, p) >= 0.0 };
            let edges = [(1, 2, 0), (2, 0, 1), (0, 1, 2)].map(|(a, b, o)| (v[a].pos, v[b].pos, above(v[a].pos, v[b].pos, v[o].pos)));
            let (x0, x1) = (v.iter().map(|q| q.pos.x).fold(f32::MAX, f32::min).max(c.left()).max(0.0) as usize, v.iter().map(|q| q.pos.x).fold(0.0, f32::max).min(c.right()).min(w as f32).ceil() as usize);
            let (y0, y1) = (v.iter().map(|q| q.pos.y).fold(f32::MAX, f32::min).max(c.top()).max(0.0) as usize, v.iter().map(|q| q.pos.y).fold(0.0, f32::max).min(c.bottom()).min(h as f32).ceil() as usize);
            for y in y0..y1 { for x in x0..x1 {
                let q = Pos2::new(x as f32 + 0.5, y as f32 + 0.5);
                let k = [side(v[1].pos, v[2].pos, q) / area, side(v[2].pos, v[0].pos, q) / area, side(v[0].pos, v[1].pos, q) / area];
                // regra da borda: cada pixel pertence a um triângulo só
                if edges.iter().any(|(a, b, inside)| above(*a, *b, q) != *inside) { continue; }
                let mix = |f: &dyn Fn(usize) -> f32| k[0] * f(0) + k[1] * f(1) + k[2] * f(2);
                let (u, vv) = (mix(&|i| v[i].uv.x) * t.w as f32, mix(&|i| v[i].uv.y) * t.h as f32);
                let s = t.px[(vv as usize).min(t.h - 1) * t.w + (u as usize).min(t.w - 1)].to_array();
                let a = s[3] as f32 / 255.0 * mix(&|i| v[i].color.a() as f32) / 255.0;
                let at = (y * w + x) * 4;
                for n in 0..3 { out[at + n] = (s[n] as f32 / 255.0 * mix(&|i| v[i].color.to_array()[n] as f32) + out[at + n] as f32 * (1.0 - a)).min(255.0) as u8; }
                out[at + 3] = 255;
            } }
        }
    }
    out
}

#[test]
#[ignore = "gera imagens da interface em CED_SHOT; usa os agentes reais ou os de mentira (CED_SHOT_FAKE=1)"]
fn shot() {
    let path = std::env::var("CED_SHOT").expect("CED_SHOT");
    assert!(!crate::platform::config_dir().starts_with(crate::platform::home_dir()), "use um XDG_CONFIG_HOME fora da pasta do usuário");
    let num = |k: &str, d: usize| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    let (w, h) = (num("CED_SHOT_W", 1366), num("CED_SHOT_H", 768));
    let ctx = egui::Context::default();
    egui_extras::install_image_loaders(&ctx);
    let mut s = Settings::load(&crate::settings::default_file());
    s.theme = std::env::var("CED_SHOT_THEME").unwrap_or_else(|_| "phosphor".into());
    let mut app = App::new(ctx.clone(), s);
    app.load_extensions();
    let root = std::env::var("CED_SHOT_ROOT").unwrap_or_else(|_| env!("CARGO_MANIFEST_DIR").into());
    app.set_root(&root);
    app.open_doc(&format!("{root}/README.md"));
    app.ext_open("agents/main");
    let mut frame = eframe::Frame::_new_kittest();
    let mut texs = HashMap::new();
    let actions: Vec<(String, serde_json::Value)> = std::env::var("CED_SHOT_ACT").map(|v| serde_json::from_str::<Vec<(String, serde_json::Value)>>(&v).unwrap()).unwrap_or_default();
    let start = std::time::Instant::now();
    while app.ext.host.agents.version() == 0 { assert!(start.elapsed().as_secs() < 40); std::thread::sleep(std::time::Duration::from_millis(50)); }
    let mut last = None;
    let mut spent = std::time::Duration::ZERO;
    for i in 0..40 {
        // o uso da CPU precisa de duas leituras
        if i == 30 { std::thread::sleep(crate::machine::FIRST); }
        if i == 4 { if let Ok(p) = std::env::var("CED_SHOT_DOC") { app.open_doc(&p); if std::env::var_os("CED_SHOT_PREVIEW").is_some() { if let Some(d) = app.cur_doc() { d.preview = true; } } } }
        // CED_SHOT_CMD: um comando dos atalhos, como `open_file`
        if i == 4 { if let Ok(c) = std::env::var("CED_SHOT_CMD") { app.run_command(&c); } }
        // CED_SHOT_ASK: pedidos de um agente, [["edit", {…}], …]
        if i == 5 { if let Ok(v) = std::env::var("CED_SHOT_ASK") { for (op, a) in serde_json::from_str::<Vec<(String, serde_json::Value)>>(&v).unwrap() { app.asked(&op, &a).unwrap(); } } }
        // CED_SHOT_WELCOME: a tela inicial, sem projeto
        if i == 4 && std::env::var_os("CED_SHOT_WELCOME").is_some() { app.root = None; }
        // CED_SHOT_UPDATE: `found` mostra o botão de atualizar; `ready`, a pergunta de reiniciar
        if i == 4 { if let Ok(k) = std::env::var("CED_SHOT_UPDATE") {
            use crate::update::{Event, Release};
            let r = Release { tag: "v0.2.0".into(), notes: String::new() };
            app.on_update(if k == "ready" { Event::Done(r, Ok(())) } else { Event::Found(r) });
        } }
        // CED_SHOT_INSTALLER: a pergunta de instalar o servidor desta extensão de arquivo, com o código aberto
        if i == 4 { if let Ok(x) = std::env::var("CED_SHOT_INSTALLER") { let l = crate::lang::detect(&x).unwrap(); app.modal = Some(crate::app::Modal::Confirm { msg: format!("The {} language server is not installed.", l.name), ok: "Install".into(), danger: false, action: crate::app::ConfirmAction::InstallLsp(l) }); if std::env::var_os("CED_SHOT_CODE").is_some() { app.show_lsp_script(l); } } }
        // CED_SHOT_FIND: a busca rápida com este texto; vazio mostra só o campo
        if i == 4 { if let Ok(q) = std::env::var("CED_SHOT_FIND") { app.search_show(); app.search.query = q; app.start_search(); } }
        if i == 30 { while app.search.running { app.tick(); std::thread::sleep(std::time::Duration::from_millis(20)); } }
        if i == 4 { if let Ok(l) = std::env::var("CED_SHOT_SETTINGS") { app.modal = Some(crate::app::Modal::Settings); app.ext.link = l; } }
        // CED_SHOT_EXT: abre o painel; CED_SHOT_PICK: extensão escolhida na tela delas
        if i == 4 { if let Ok(k) = std::env::var("CED_SHOT_EXT") { app.ext_open(&k); app.ext.view.picked = std::env::var("CED_SHOT_PICK").ok().map(|id| (id.clone(), crate::ext::bundled::EXTENSIONS.iter().any(|b| b.id == id))); } }
        // CED_SHOT_TERM: roda o comando no terminal embutido e espera a saída aparecer
        if let Ok(c) = std::env::var("CED_SHOT_TERM") { if i == 6 { app.term_exec(&c); } else if i == 20 { std::thread::sleep(std::time::Duration::from_secs(1)); } else if i == 34 { app.modal = None; app.status.clear(); } }
        if i == 6 { if let Ok(n) = std::env::var("CED_SHOT_LICENSE") { app.licenses.open = true; app.licenses.chosen = n.parse().ok(); } }
        // imagens carregam fora da interface
        if (20..30).contains(&i) { std::thread::sleep(std::time::Duration::from_millis(num("CED_SHOT_WAIT", 40) as u64)); }
        // CED_SHOT_ACT_AT: em que quadro, para a extensão já ter lido o que precisa
        if i == num("CED_SHOT_ACT_AT", 4) { for (a, p) in &actions { app.ext.host.event(&std::env::var("CED_SHOT_EXT").unwrap_or_else(|_| "agents/main".into()), a, p, &HashMap::new()); } }
        // CED_SHOT_SCROLL: rola até o fim o que está no centro da tela
        let events = if (8..14).contains(&i) && std::env::var_os("CED_SHOT_SCROLL").is_some() {
            vec![egui::Event::PointerMoved(Pos2::new(w as f32 / 2.0, h as f32 / 2.0)), egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, -4000.0), modifiers: Default::default() }]
        } else { vec![] };
        let input = egui::RawInput { time: Some(i as f64 * 0.033), events, screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(w as f32, h as f32))), ..Default::default() };
        let t = std::time::Instant::now();
        let o = ctx.run(input, |ctx| app.update(ctx, &mut frame));
        let prims = ctx.tessellate(o.shapes, 1.0);
        if (10..20).contains(&i) { spent += t.elapsed(); }
        apply(&mut texs, &o.textures_delta);
        last = Some(prims);
    }
    println!("tempo por quadro: {:?}", spent / 10);
    // o que custa quando os dados mudam (no máximo uma vez por segundo)
    let t = std::time::Instant::now();
    for _ in 0..10 { app.ext.host.tick_now("agents/main"); app.ext.host.render("agents/main", &HashMap::new()); }
    println!("redesenho da extensão: {:?}", t.elapsed() / 10);
    save(&path, &raster(&last.unwrap(), &texs, w, h), w, h);
    // CED_SHOT_DRAG: leva um ícone da barra, "id x", um quadro por passo em CED_SHOT-01.png, -02.png…
    let Ok(drag) = std::env::var("CED_SHOT_DRAG") else { return };
    let (id, x) = drag.split_once(' ').unwrap();
    let (from, to) = (app.bar.at(id), Pos2::new(x.parse().unwrap(), 21.0));
    let button = |pressed| egui::Event::PointerButton { pos: if pressed { from } else { to }, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    const STEPS: usize = 14;
    for k in 0..=STEPS + 2 {
        let at = from + (to - from) * (k.saturating_sub(1).min(STEPS) as f32 / STEPS as f32);
        let mut events = vec![egui::Event::PointerMoved(at)];
        if k == 1 { events.push(button(true)); } else if k == STEPS + 2 { events.push(button(false)); }
        let input = egui::RawInput { time: Some(2.0 + k as f64 * 0.05), events, screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(w as f32, h as f32))), ..Default::default() };
        let o = ctx.run(input, |ctx| app.update(ctx, &mut frame));
        apply(&mut texs, &o.textures_delta);
        println!("mouse {k:02} {:.0} {:.0}", at.x, at.y);
        save(&path.replace(".png", &format!("-{k:02}.png")), &raster(&ctx.tessellate(o.shapes, 1.0), &texs, w, h), w, h);
    }
}

fn save(path: &str, px: &[u8], w: usize, h: usize) {
    let mut e = png::Encoder::new(std::fs::File::create(path).unwrap(), w as u32, h as u32);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(px).unwrap();
}

/// Quanto custa um quadro animado do painel Agents, por parte. Rodar com `--release`.
#[test]
#[ignore = "medição: CED_SHOT_ROOT e os registros de agentes vêm do ambiente"]
fn frame_cost() {
    assert!(!crate::platform::config_dir().starts_with(crate::platform::home_dir()), "use um XDG_CONFIG_HOME fora da pasta do usuário");
    let ctx = egui::Context::default();
    egui_extras::install_image_loaders(&ctx);
    let mut app = App::new(ctx.clone(), Settings::load(&crate::settings::default_file()));
    app.load_extensions();
    app.set_root(&std::env::var("CED_SHOT_ROOT").unwrap());
    app.ext_open("agents/main");
    while app.ext.host.agents.version() == 0 { std::thread::sleep(std::time::Duration::from_millis(50)); }
    let mut frame = eframe::Frame::_new_kittest();
    let (mut build, mut tess, mut cpu) = (0.0, 0.0, 0.0);
    let used = || { let s = std::fs::read_to_string("/proc/thread-self/schedstat").unwrap(); s.split(' ').next().unwrap().parse::<f64>().unwrap() / 1e6 };
    let (mut vertices, mut meshes) = (0, 0);
    for i in 0..330 {
        if i == 30 { (build, tess, cpu) = (0.0, 0.0, used()); }
        let input = egui::RawInput { time: Some(i as f64 * 0.033), screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(1366.0, 768.0))), ..Default::default() };
        let t = std::time::Instant::now();
        let o = ctx.run(input, |ctx| app.update(ctx, &mut frame));
        build += t.elapsed().as_secs_f64() * 1e3;
        let t = std::time::Instant::now();
        let prims = ctx.tessellate(o.shapes, 1.0);
        tess += t.elapsed().as_secs_f64() * 1e3;
        meshes = prims.len();
        vertices = prims.iter().map(|p| match &p.primitive { epaint::Primitive::Mesh(m) => m.vertices.len(), _ => 0 }).sum();
    }
    println!("por quadro: montar {:.2} ms, triangular {:.2} ms, CPU {:.2} ms; {vertices} vértices em {meshes} malhas", build / 300.0, tess / 300.0, (used() - cpu) / 300.0);
    let t = std::time::Instant::now();
    for _ in 0..1000 { app.ext.host.render("agents/main", &HashMap::new()); }
    println!("render guardado: {:.3} ms", t.elapsed().as_secs_f64());
    let t = std::time::Instant::now();
    for _ in 0..1000 { app.ext.host.panels(); }
    println!("panels: {:.3} ms", t.elapsed().as_secs_f64());
    let t = std::time::Instant::now();
    for _ in 0..20 { app.ext.host.tick_now("agents/main"); app.ext.host.render("agents/main", &HashMap::new()); }
    println!("redesenho da extensão: {:.2} ms", t.elapsed().as_secs_f64() * 50.0);
}

/// A tela pronta em pontos de imagem, com as letras de `font` e a escala `ppp`.
pub(crate) fn raster_fonts(prims: &[egui::ClippedPrimitive], font: epaint::FontImage, ppp: f32, w: usize, h: usize) -> Vec<u8> {
    let texs = HashMap::from([(TextureId::default(), Tex { w: font.size[0], h: font.size[1], px: font.srgba_pixels(None).collect() })]);
    let scaled: Vec<_> = prims.iter().cloned().map(|mut p| {
        p.clip_rect = Rect::from_min_max((p.clip_rect.min.to_vec2() * ppp).to_pos2(), (p.clip_rect.max.to_vec2() * ppp).to_pos2());
        if let epaint::Primitive::Mesh(m) = &mut p.primitive { for v in &mut m.vertices { v.pos = (v.pos.to_vec2() * ppp).to_pos2(); } }
        p
    }).collect();
    raster(&scaled, &texs, w, h)
}
