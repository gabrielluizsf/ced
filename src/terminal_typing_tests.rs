//! Digitar em programas interativos (Claude Code): o cursor tem de ficar onde o texto aparece e as teclas têm de chegar.
use crate::terminal::{Palette, Pane};
use crate::theme::theme_find;
use eframe::egui::{self, epaint::Shape, Event, Key, Modifiers, Rect};
use std::sync::mpsc::Receiver;

const SIZE: f32 = 13.0;

struct Bench { ctx: egui::Context, pane: Pane, pal: Palette, got: Receiver<Vec<u8>> }

impl Bench {
    /// Um terminal com o teclado em que um programa já escreveu `bytes`.
    fn run(bytes: &str) -> Bench {
        let (pane, got) = Pane::paper(bytes.as_bytes());
        let mut b = Bench { ctx: egui::Context::default(), pane, pal: Palette::from_theme(theme_find("phosphor")), got };
        b.pane.want_focus = true;
        for _ in 0..3 { b.frame(vec![]); }
        b.got.try_iter().count();
        b
    }

    fn frame(&mut self, events: Vec<Event>) -> Vec<Shape> {
        self.pane.poll(&self.pal);
        let input = egui::RawInput { events, screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 400.0))), ..Default::default() };
        let (pane, pal) = (&mut self.pane, &self.pal);
        self.ctx.run(input, |ctx| { egui::CentralPanel::default().show(ctx, |ui| { pane.ui(ui, pal, SIZE); }); }).shapes.into_iter().map(|s| s.shape).collect()
    }

    fn cell(&self) -> f32 { self.ctx.fonts(|f| f.glyph_width(&egui::FontId::monospace(SIZE), 'M')) }
}

fn texts(shapes: &[Shape]) -> Vec<(f32, String)> {
    shapes.iter().filter_map(|s| if let Shape::Text(t) = s { Some((t.pos.x, t.galley.text().to_string())) } else { None }).collect()
}

/// Posição horizontal na tela da letra `c` (a última desenhada).
fn glyph_x(shapes: &[Shape], c: char) -> f32 {
    shapes.iter().filter_map(|s| if let Shape::Text(t) = s {
        t.galley.rows.iter().flat_map(|r| r.glyphs.iter()).find(|g| g.chr == c).map(|g| t.pos.x + g.pos.x)
    } else { None }).last().unwrap_or_else(|| panic!("'{c}' não foi desenhado"))
}

fn cursor_rect(shapes: &[Shape], pal: &Palette) -> (usize, Rect) {
    let color = pal.cursor.gamma_multiply(0.85);
    shapes.iter().enumerate().filter_map(|(i, s)| if let Shape::Rect(r) = s { (r.fill == color).then_some((i, r.rect)) } else { None }).last().expect("cursor desenhado")
}

#[test]
fn text_after_symbols_stays_on_the_grid() {
    let mut b = Bench::run("❯\u{a0}⏵⏵✳─ãZ");
    let shapes = b.frame(vec![]);
    let (_, cur) = cursor_rect(&shapes, &b.pal);
    for c in ['❯', '⏵', '✳', '─', 'ã', '\u{a0}'] { println!("{c:?} {} / {}", b.ctx.fonts(|f| f.glyph_width(&egui::FontId::monospace(SIZE), c)), b.cell()); }
    let gap = cur.left() - glyph_x(&shapes, 'Z');
    assert!((gap - b.cell()).abs() < 1.0, "o cursor fica logo depois do Z: distância {gap}, célula {}", b.cell());
}

#[test]
fn long_line_does_not_drift_from_the_cursor() {
    let mut b = Bench::run(&format!("{}Z", "0".repeat(80)));
    let shapes = b.frame(vec![]);
    let gap = cursor_rect(&shapes, &b.pal).1.left() - glyph_x(&shapes, 'Z');
    assert!((gap - b.cell()).abs() < 1.0, "distância {gap}, célula {}", b.cell());
}

#[test]
fn letter_under_the_cursor_stays_readable() {
    let mut b = Bench::run("abQ\x1b[D");
    let shapes = b.frame(vec![]);
    let (at, cur) = cursor_rect(&shapes, &b.pal);
    let over = texts(&shapes[at..]);
    assert!(over.iter().any(|(x, s)| s == "Q" && (x - cur.left()).abs() < 1.0), "a letra é redesenhada sobre o cursor: {over:?}");
}

/// O que chega ao programa, byte a byte.
fn received(events: Vec<Event>, modifiers: Modifiers, want: &str) {
    let mut b = Bench::run("READY");
    let (pane, pal) = (&mut b.pane, &b.pal);
    let input = egui::RawInput { events, modifiers, ..Default::default() };
    let _ = b.ctx.run(input, |ctx| { egui::CentralPanel::default().show(ctx, |ui| { pane.ui(ui, pal, SIZE); }); });
    assert_eq!(b.got.try_iter().flatten().collect::<Vec<u8>>(), want.as_bytes());
}

fn key(key: Key, modifiers: Modifiers) -> Event { Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers } }

#[test]
fn shift_enter_and_alt_enter_break_the_line_instead_of_sending() {
    received(vec![key(Key::Enter, Modifiers::SHIFT)], Modifiers::SHIFT, "\x1b\r");
    received(vec![key(Key::Enter, Modifiers::ALT)], Modifiers::ALT, "\x1b\r");
}

#[test]
fn alt_letter_and_alt_backspace_reach_the_program() {
    received(vec![key(Key::B, Modifiers::ALT), Event::Text("b".into())], Modifiers::ALT, "\x1bb");
    received(vec![key(Key::Backspace, Modifiers::ALT)], Modifiers::ALT, "\x1b\x7f");
}

#[test]
fn composed_accents_reach_the_program() {
    received(vec![Event::Ime(egui::ImeEvent::Commit("ã".into()))], Modifiers::NONE, "ã");
}
