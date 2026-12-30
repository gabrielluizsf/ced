use crate::md::{parse, show, View};
use crate::md_table::widths;
use crate::theme::theme_find;
use eframe::egui::{self, epaint::Shape, Rect};

const STORY: &str = "| Capítulo | Resumo | Missão | Recompensa |\n|---|---|---|---|\n\
| 3.3 A ferramenta do Vô | Bento conta que forjou a enxada do Vô Severino. | Achar a enxada velha no baú da fazenda; levar a Bento. | Enxada restaurada (mais rápida). |\n\
| 3.4 Ferro | Ajudar na forja. | Entregar dez pedras de ferro e três toras de lenha para acender o forno antes do anoitecer. | ♥ Bento; **desconto** na loja. |\n\
| 3.5 O recado do Coronel | Um capanga do Coronel Abílio aparece na forja querendo saber da fazenda. | Ouvir a conversa; avisar `Dona Zefinha`. | Começa o mistério do Coronel. |\n";

/// Desenha com `width` de largura e devolve as formas do quadro número `frame`.
fn draw(md: &str, width: f32, frame: usize) -> Vec<Shape> {
    let (ctx, blocks) = (egui::Context::default(), parse(md));
    let mut out = Vec::new();
    for _ in 0..=frame {
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 1200.0))), ..Default::default() };
        out = ctx.run(input, |ctx| { egui::CentralPanel::default().show(ctx, |ui| {
            ui.vertical(|ui| { ui.set_max_width(width); show(ui, &blocks, &View { theme: theme_find("phosphor"), scroll_to: None, size: 15.0 }); });
        }); }).shapes.into_iter().map(|s| s.shape).collect();
    }
    out
}

/// (texto, onde está, alguma palavra foi partida)
fn texts(shapes: &[Shape]) -> Vec<(String, Rect, bool)> {
    shapes.iter().filter_map(|s| if let Shape::Text(t) = s { Some(t) } else { None }).map(|t| {
        let rows = &t.galley.rows;
        let cut = rows.iter().take(rows.len().saturating_sub(1)).any(|r| r.glyphs.last().is_some_and(|g| !g.chr.is_whitespace() && g.chr != '-'));
        (t.galley.text().to_string(), t.galley.rect.translate(t.pos.to_vec2()), cut)
    }).collect()
}

fn stripes(shapes: &[Shape]) -> Vec<Rect> { shapes.iter().filter_map(|s| if let Shape::Rect(r) = s { Some(r.rect) } else { None }).filter(|r| r.width() > 200.0 && r.height() < 400.0).collect() }

#[test]
fn a_table_uses_the_space_and_breaks_no_word() {
    for frame in [1, 5] {
        let t = texts(&draw(STORY, 860.0, frame));
        assert!(t.len() >= 16);
        for (text, _, cut) in &t { assert!(!cut, "palavra partida em {text:?}"); }
        let right = t.iter().map(|x| x.1.right()).fold(0.0, f32::max);
        assert!((700.0..=880.0).contains(&right), "vai até {right}");
    }
}

#[test]
fn the_stripes_follow_the_height_of_the_rows() {
    let shapes = draw(STORY, 420.0, 3);
    let bands = stripes(&shapes);
    assert!(!bands.is_empty());
    for (text, r, _) in texts(&shapes) {
        for b in &bands {
            let (inside, apart) = (r.top() >= b.top() - 1.0 && r.bottom() <= b.bottom() + 1.0, r.top() >= b.bottom() - 1.0 || r.bottom() <= b.top() + 1.0);
            assert!(inside || apart, "o fundo {b:?} corta {text:?} em {r:?}");
        }
    }
}

#[test]
fn widths_share_what_is_left_and_never_get_smaller_than_a_word() {
    assert_eq!(widths(&[10.0, 20.0], &[50.0, 60.0], 500.0), [50.0, 60.0], "cabe: cada coluna no seu tamanho");
    let w = widths(&[40.0, 60.0], &[100.0, 900.0], 400.0);
    assert!((w.iter().sum::<f32>() - 400.0).abs() < 0.1 && w[0] >= 40.0 && w[1] > w[0], "{w:?}");
    assert_eq!(widths(&[300.0, 300.0], &[400.0, 900.0], 200.0), [300.0, 300.0], "não cabe: rola para o lado");
    assert!(widths(&[], &[], 100.0).is_empty());
}

/// Altura do documento e posição da rolagem em cada quadro, girando a roda do mouse nos primeiros `wheel` quadros.
fn scrolled(md: &str, frames: usize, wheel: usize) -> Vec<(f32, f32)> {
    let (ctx, blocks) = (egui::Context::default(), parse(md));
    (0..frames).map(|i| {
        let mut events = vec![egui::Event::PointerMoved(egui::pos2(300.0, 300.0))];
        if i < wheel { events.push(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, -60.0), modifiers: Default::default() }); }
        let input = egui::RawInput { time: Some(i as f64 / 60.0), events, screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 600.0))), ..Default::default() };
        let mut at = (0.0, 0.0);
        let _ = ctx.run(input, |ctx| { egui::CentralPanel::default().show(ctx, |ui| {
            let r = egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| ui.horizontal(|ui| {
                ui.add_space(24.0);
                ui.vertical(|ui| { ui.set_max_width(ui.available_width().min(860.0)); show(ui, &blocks, &View { theme: theme_find("phosphor"), scroll_to: None, size: 15.0 }); });
            }));
            at = (r.content_size.y, r.state.offset.y);
        }); });
        at
    }).collect()
}

#[test]
fn the_page_scrolls_and_then_stays_still() {
    let doc = std::env::var("CED_MD").ok().map(|p| std::fs::read_to_string(p).unwrap()).unwrap_or_else(|| {
        // tabelas do mesmo formato com textos diferentes: uma não pode mexer na medida da outra
        let cell = |n: usize| "palavra comum ".repeat(n * n % 7 + 1);
        (1..12).map(|n| format!("## Episódio {n}\n\n| Capítulo | Resumo | Missão | Recompensa |\n|---|---|---|---|\n{}\n",
            (0..5).map(|r| format!("| {} | {} | {} | {} |\n", cell(n + r), cell(2 * n + r), cell(n + 3 * r), cell(5 * n + r))).collect::<String>())).collect()
    });
    let f = scrolled(&doc, 160, 40);
    let last = f.last().unwrap();
    // com CED_MD=arquivo.md, confere um documento de verdade
    let moved: Vec<_> = f[100..].iter().filter(|x| **x != *last).collect();
    assert!(moved.is_empty(), "não sossega: em 60 quadros parados, {} diferentes, ex.: {:?}", moved.len(), &f[150..156]);
    assert!(last.1 > 1000.0, "rolou só até {}", last.1);
}

/// O tremor vinha daqui: tabelas de mesmo formato trocavam as medidas entre si a cada quadro.
#[test]
fn a_table_does_not_change_because_of_the_one_below() {
    let small = "| Capítulo | Resumo | Missão | Recompensa |\n|---|---|---|---|\n| a | b | c | d |\n| a | b | c | d |\n| a | b | c | d |\n";
    for frame in [1, 2, 6] {
        let (alone, both) = (texts(&draw(STORY, 860.0, frame)), texts(&draw(&format!("{STORY}\n\nfim\n\n{small}"), 860.0, frame)));
        assert!(both.len() > alone.len());
        for (a, b) in alone.iter().zip(&both) { assert_eq!((&a.0, a.1), (&b.0, b.1), "quadro {frame}"); }
    }
}
