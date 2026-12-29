//! A mesma imagem, ponto a ponto, do campo antigo.
use super::rig::*;
use crate::lsp::Diag;
use eframe::egui::{Event, Key, Modifiers, MouseWheelUnit, Pos2, Vec2};

fn pixels(r: &mut Rig) -> [Vec<u8>; 2] {
    let (w, h) = ((r.size.x * r.ppp) as usize, (r.size.y * r.ppp) as usize);
    let ppp = r.ppp;
    [&mut r.a, &mut r.b].map(|s| {
        let prims = s.ctx.tessellate(std::mem::take(&mut s.out.shapes), ppp);
        crate::shot_tests::raster_fonts(&prims, s.ctx.fonts(|f| f.image()), ppp, w, h)
    })
}

fn same_image(r: &mut Rig, what: &str) {
    // o cursor pisca: compara na fase em que os dois aparecem
    r.frame(vec![]);
    r.same(what);
    let [a, b] = pixels(r);
    let diff: Vec<usize> = (0..a.len() / 4).filter(|i| a[i * 4..i * 4 + 4] != b[i * 4..i * 4 + 4]).collect();
    // em escala quebrada a última casa das contas muda: a beirada do fundo da linha atual (até 5 tons em 255) ou um ponto solto na borda de uma bolinha
    // o número da última linha espiando pela fresta, e a perna de uma letra que a seleção da linha de baixo cobria no antigo
    let whole = r.ppp == 1.0;
    let diff: Vec<usize> = diff.into_iter().filter(|i| (0..4).any(|c| a[i * 4 + c].abs_diff(b[i * 4 + c]) > if whole { 0 } else { 5 })).collect();
    let w = (r.size.x * r.ppp) as usize;
    // CED_DIFF=pasta guarda as duas imagens, para ver o que mudou
    if let (false, Ok(dir)) = (diff.is_empty(), std::env::var("CED_DIFF")) {
        for (name, v) in [("antigo", &a), ("novo", &b)] { image::save_buffer(format!("{dir}/{name}.png"), v, w as u32, (v.len() / 4 / w) as u32, image::ColorType::Rgba8).unwrap(); }
    }
    let area = |f: &dyn Fn(usize) -> usize| (diff.iter().map(|i| f(*i)).min(), diff.iter().map(|i| f(*i)).max());
    let px = |v: &[u8]| diff.first().map(|i| v[i * 4..i * 4 + 4].to_vec());
    assert!(diff.len() <= if whole { 0 } else { 30 }, "{what}: {} pontos diferentes, x {:?}, y {:?}, antigo {:?}, novo {:?}", diff.len(), area(&|i| i % w), area(&|i| i / w), px(&a), px(&b));
    assert!(a.chunks(4).collect::<std::collections::HashSet<_>>().len() > 20, "{what}: a imagem tem texto");
}

fn sample() -> String {
    format!("//! nota com ação e 😀\nfn main() {{\n    let s = \"{}\"; // fim\n\tlet tab = 1;\n    let 漢字 = 2;\n}}\n{}", "texto comprido ".repeat(12), (0..60).map(|i| format!("    linha({i}); // número\n")).collect::<String>())
}

#[test]
fn draws_exactly_what_the_old_field_drew() {
    for (ppp, font) in [(1.0, 13.0), (1.25, 13.0), (1.5, 15.0), (2.0, 11.0)] {
        let what = |s: &str| format!("escala {ppp}, letra {font}: {s}");
        let mut r = Rig::with(&sample(), "a.rs", ppp, font);
        same_image(&mut r, &what("começo"));
        let diag = |l1, c1, l2, c2, sev| Diag { l1, c1, l2, c2, sev, msg: String::new(), src: String::new(), code: String::new() };
        let marks = || vec![diag(1, 3, 1, 7, 1), diag(2, 8, 3, 6, 2), diag(4, 8, 4, 8, 1), diag(6, 4, 6, 999, 2)];
        (r.old.diags, r.new.diags) = (marks(), marks());
        same_image(&mut r, &what("diagnósticos"));
        (r.old.diags, r.new.diags) = (vec![], vec![]);
        r.put((0, 5), (4, 10));
        same_image(&mut r, &what("seleção de várias linhas"));
        r.put((2, 30), (2, 14));
        same_image(&mut r, &what("seleção numa linha quebrada"));
        r.put((2, 100), (2, 100));
        same_image(&mut r, &what("cursor numa linha quebrada"));
        r.press(Key::End, Modifiers::NONE);
        same_image(&mut r, &what("fim de uma fileira quebrada"));
        for y in [-37.0, -200.0, 90.0] {
            r.frame(vec![Event::PointerMoved(Pos2::new(300.0, 100.0)), Event::MouseWheel { unit: MouseWheelUnit::Point, delta: Vec2::new(0.0, y), modifiers: Modifiers::NONE }]);
            for _ in 0..30 { r.frame(vec![]); }
            same_image(&mut r, &what("rolagem"));
        }
        r.press(Key::End, CTRL);
        for _ in 0..30 { r.frame(vec![]); }
        same_image(&mut r, &what("fim do arquivo"));
        r.frame(vec![text("x")]);
        r.press(Key::Enter, Modifiers::NONE);
        // o antigo só rolava até a linha nova na letra seguinte
        r.frame(vec![text("y")]);
        for _ in 0..30 { r.frame(vec![]); }
        same_image(&mut r, &what("depois de escrever no fim"));
    }
}

/// `true` se `want` foi desenhado neste quadro.
fn drawn(r: &Rig, want: &str) -> bool {
    r.b.out.shapes.iter().any(|s| matches!(&s.shape, eframe::egui::Shape::Text(t) if t.galley.text() == want))
}

#[test]
fn every_letter_shows_up_as_soon_as_it_is_written() {
    let mut r = Rig::with("fn main() {}\n", "a.rs", 1.0, 13.0);
    r.press(Key::End, CTRL);
    let mut line = String::new();
    for i in 0..60 {
        let c = char::from(b'a' + (i % 26) as u8).to_string();
        line.push_str(&c);
        r.frame(vec![text(&c)]);
        assert!(drawn(&r, &line), "letra {i}: {line}");
    }
}
