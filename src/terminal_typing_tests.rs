//! Digitar em programas interativos (Claude Code): o cursor tem de ficar onde o texto aparece e as teclas têm de chegar.
use crate::terminal::{Palette, Pane};
use crate::theme::theme_find;
use eframe::egui::{self, epaint::Shape, Event, Key, Modifiers, Rect};
use std::sync::Arc;
use std::time::Duration;

const SIZE: f32 = 13.0;

struct Bench { ctx: egui::Context, pane: Pane, pal: Palette }

impl Bench {
    /// Abre um terminal rodando `cmd` e espera `marker` aparecer na tela.
    fn run(cmd: &str, marker: &str) -> Bench {
        let mut b = Bench { ctx: egui::Context::default(), pane: Pane::new(90), pal: Palette::from_theme(theme_find("phosphor")) };
        b.pane.exec(cmd, std::env::temp_dir().to_str().unwrap(), Arc::new(|| {})).unwrap();
        b.pane.want_focus = true;
        b.frame(vec![]);
        b.wait(marker);
        b
    }

    fn frame(&mut self, events: Vec<Event>) -> Vec<Shape> {
        self.pane.poll(&self.pal);
        let input = egui::RawInput { events, screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 400.0))), ..Default::default() };
        let (pane, pal) = (&mut self.pane, &self.pal);
        self.ctx.run(input, |ctx| { egui::CentralPanel::default().show(ctx, |ui| { pane.ui(ui, pal, SIZE); }); }).shapes.into_iter().map(|s| s.shape).collect()
    }

    fn wait(&mut self, marker: &str) -> Vec<Shape> {
        for _ in 0..100 {
            std::thread::sleep(Duration::from_millis(50));
            let shapes = self.frame(vec![]);
            if texts(&shapes).iter().any(|(_, s)| s.contains(marker)) { return shapes; }
        }
        panic!("'{marker}' não apareceu: {:?}", texts(&self.frame(vec![])));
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
#[ignore = "depende de um PTY interativo e varia entre runners Linux"]
fn text_after_symbols_stays_on_the_grid() {
    let mut b = Bench::run("clear; printf '\\342\\235\\257\\302\\240\\342\\217\\265\\342\\217\\265\\342\\234\\263\\342\\224\\200\\303\\243Z'; sleep 20", "Z");
    let shapes = b.frame(vec![]);
    let (_, cur) = cursor_rect(&shapes, &b.pal);
    for c in ['❯', '⏵', '✳', '─', 'ã', '\u{a0}'] { println!("{c:?} {} / {}", b.ctx.fonts(|f| f.glyph_width(&egui::FontId::monospace(SIZE), c)), b.cell()); }
    let gap = cur.left() - glyph_x(&shapes, 'Z');
    assert!((gap - b.cell()).abs() < 1.0, "o cursor fica logo depois do Z: distância {gap}, célula {}", b.cell());
}

#[test]
#[ignore = "depende de um PTY interativo e varia entre runners Linux"]
fn long_line_does_not_drift_from_the_cursor() {
    let mut b = Bench::run("clear; printf '%080dZ' 0; sleep 20", "Z");
    let shapes = b.frame(vec![]);
    let gap = cursor_rect(&shapes, &b.pal).1.left() - glyph_x(&shapes, 'Z');
    assert!((gap - b.cell()).abs() < 1.0, "distância {gap}, célula {}", b.cell());
}

#[test]
#[ignore = "depende de um PTY interativo e varia entre runners Linux"]
fn letter_under_the_cursor_stays_readable() {
    let mut b = Bench::run("clear; printf 'abQ\\033[D'; sleep 20", "Q");
    let shapes = b.frame(vec![]);
    let (at, cur) = cursor_rect(&shapes, &b.pal);
    let over = texts(&shapes[at..]);
    assert!(over.iter().any(|(x, s)| s == "Q" && (x - cur.left()).abs() < 1.0), "a letra é redesenhada sobre o cursor: {over:?}");
}

/// O que chega ao programa: `cat -v` mostra ESC como ^[ e CR como ^M.
fn received(events: Vec<Event>, modifiers: Modifiers, want: &str) {
    let mut b = Bench::run("clear; stty raw -echo; echo READY; cat -v", "READY");
    let (pane, pal) = (&mut b.pane, &b.pal);
    let input = egui::RawInput { events, modifiers, ..Default::default() };
    let _ = b.ctx.run(input, |ctx| { egui::CentralPanel::default().show(ctx, |ui| { pane.ui(ui, pal, SIZE); }); });
    b.wait(want);
}

fn key(key: Key, modifiers: Modifiers) -> Event { Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers } }

#[test]
#[ignore = "depende de um PTY interativo e varia entre runners Linux"]
fn shift_enter_and_alt_enter_break_the_line_instead_of_sending() {
    received(vec![key(Key::Enter, Modifiers::SHIFT)], Modifiers::SHIFT, "^[^M");
    received(vec![key(Key::Enter, Modifiers::ALT)], Modifiers::ALT, "^[^M");
}

#[test]
#[ignore = "depende de um PTY interativo e varia entre runners Linux"]
fn alt_letter_and_alt_backspace_reach_the_program() {
    received(vec![key(Key::B, Modifiers::ALT), Event::Text("b".into())], Modifiers::ALT, "^[b");
    received(vec![key(Key::Backspace, Modifiers::ALT)], Modifiers::ALT, "^[^?");
}

#[test]
fn composed_accents_reach_the_program() {
    received(vec![Event::Ime(egui::ImeEvent::Commit("ã".into()))], Modifiers::NONE, "M-CM-#");
}
