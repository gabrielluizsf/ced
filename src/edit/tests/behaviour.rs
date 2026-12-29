//! O que o campo novo faz além do antigo, e o que o antigo fazia errado.
use super::rig::*;
use crate::edit::Sel;
use eframe::egui::{Event, ImeEvent, Key, Modifiers, Pos2};

const NONE: Modifiers = Modifiers::NONE;

#[test]
fn undo_goes_back_step_by_step_and_redo_returns() {
    let mut r = Rig::new("um\ndois\n");
    r.put((0, 2), (0, 2));
    for c in ["a", "b", "c"] { r.frame(vec![text(c)]); }
    r.time += 2.0;
    r.frame(vec![text("d")]);
    r.frame(vec![Event::Paste("X\nY".into())]);
    r.press(Key::A, CTRL);
    r.press(Key::Tab, NONE);
    r.press(Key::Delete, NONE);
    let steps = ["    ", "    umabcdX\n    Y\n    dois\n", "umabcdX\nY\ndois\n", "umabcd\ndois\n", "umabc\ndois\n", "um\ndois\n"];
    assert_eq!(&*r.new.text, steps[0]);
    for s in &steps[1..] { r.press(Key::Z, CTRL); assert_eq!(&*r.new.text, *s); }
    assert_eq!(r.new.field.sel, Sel::one((0, 2)), "o cursor volta junto");
    r.press(Key::Z, CTRL);
    assert_eq!(&*r.new.text, "um\ndois\n", "nada mais a desfazer");
    for s in steps.iter().rev().skip(1) { r.press(Key::Y, CTRL); assert_eq!(&*r.new.text, *s); }
    r.press(Key::Z, CTRL);
    r.frame(vec![text("z")]);
    let now = r.new.text.to_string();
    r.press(Key::Z, Modifiers { shift: true, ..CTRL });
    assert_eq!(&*r.new.text, now, "escrever descarta o que havia a refazer");
}

#[test]
fn any_session_can_be_undone_to_the_start() {
    let body = "fn main() {\r\n    ação(1);\n}\n";
    for seed in 1..=8 {
        let (mut r, mut d) = (Rig::new(body), Dice(seed));
        for _ in 0..80 {
            r.time += d.roll(3) as f64 * 0.7;
            match d.roll(9) {
                0 => r.frame(vec![text("é")]), 1 => r.press(Key::Enter, NONE), 2 => r.press(Key::Backspace, NONE), 3 => r.press(Key::Tab, d.pick(&[NONE, SHIFT])),
                4 => r.press(Key::ArrowUp, d.pick(&[NONE, SHIFT])), 5 => r.press(Key::ArrowRight, CTRL), 6 => r.frame(vec![Event::Paste("a\r\nb".into())]), 7 => r.press(Key::Delete, CTRL), _ => r.press(Key::PageDown, SHIFT),
            }
        }
        let end = r.new.text.to_string();
        for _ in 0..100 { r.press(Key::Z, CTRL); }
        assert_eq!(&*r.new.text, body);
        for _ in 0..100 { r.press(Key::Y, CTRL); }
        assert_eq!(&*r.new.text, end);
    }
}

#[test]
fn windows_line_endings_are_kept() {
    let mut r = Rig::new("  um\r\ndois\r\n");
    r.new.field.place(Sel::one((0, 0)));
    r.press(Key::End, NONE);
    assert_eq!(r.new.field.sel, Sel::one((0, 4)), "o fim da linha fica antes do \\r");
    r.frame(vec![text("!")]);
    r.press(Key::Enter, NONE);
    assert_eq!(&*r.new.text, "  um!\r\n  \r\ndois\r\n");
    r.press(Key::Backspace, NONE);
    r.press(Key::Backspace, NONE);
    r.press(Key::Backspace, NONE);
    assert_eq!(&*r.new.text, "  um!\r\ndois\r\n", "a quebra sai inteira");
    r.press(Key::Delete, NONE);
    assert_eq!(&*r.new.text, "  um!dois\r\n");
}

#[test]
fn events_of_one_frame_happen_in_order() {
    // com o computador ocupado, várias teclas chegam no mesmo quadro
    let mut r = Rig::new("");
    r.frame(vec![text("a"), key(Key::Enter, NONE), text("b"), key(Key::Tab, NONE), text("c")]);
    assert_eq!(&*r.new.text, "a\nb    c");
}

#[test]
fn accented_words_are_whole_words() {
    let mut r = Rig::new("x ação y");
    r.new.field.place(Sel::one((0, 2)));
    r.press(Key::ArrowRight, CTRL);
    assert_eq!(r.new.field.sel, Sel::one((0, 6)));
    r.press(Key::Backspace, CTRL);
    assert_eq!(&*r.new.text, "x  y");
}

#[test]
fn double_click_takes_the_word_and_triple_the_line() {
    let mut r = Rig::new("let ação = 1;\noutra\n");
    // sobre o "ç": a sexta letra
    let w = r.b.ctx.fonts(|f| f.glyph_width(&eframe::egui::FontId::monospace(13.0), '0'));
    let p = Pos2::new(8.0 + w * 3.0 + 30.0 + w * 5.4, 20.0);
    let mut seen = vec![];
    for _ in 0..3 {
        r.frame(vec![Event::PointerMoved(p), button(p, true, NONE)]);
        r.frame(vec![button(p, false, NONE)]);
        seen.push(r.new.field.sel);
    }
    assert_eq!(seen, [Sel::one((0, 5)), Sel { tail: (0, 4), head: (0, 8) }, Sel { tail: (0, 0), head: (0, 13) }]);
}

#[test]
fn composed_characters_replace_the_draft() {
    let ime = |e| Event::Ime(e);
    let mut r = Rig::new("ab");
    r.put((0, 1), (0, 1));
    r.frame(vec![ime(ImeEvent::Enabled), ime(ImeEvent::Preedit("´".into()))]);
    r.same("rascunho");
    assert_eq!(&*r.new.text, "a´b");
    r.frame(vec![ime(ImeEvent::Preedit("".into())), ime(ImeEvent::Commit("é".into()))]);
    r.same("pronto");
    assert_eq!((&*r.new.text, r.new.field.sel), ("aéb", Sel::one((0, 2))));
    // sem rascunho nenhum
    r.frame(vec![ime(ImeEvent::Commit("漢".into()))]);
    assert_eq!(&*r.new.text, "aé漢b");
}

#[test]
fn paging_moves_one_screen_and_keeps_the_column() {
    let body: String = (0..200).map(|i| format!("linha {i} com texto\n")).collect();
    let mut r = Rig::new(&body);
    r.put((0, 9), (0, 9));
    r.press(Key::PageDown, NONE);
    let (page, col) = r.new.field.sel.head;
    assert!(page > 10 && page < 30 && col == 9, "{page}");
    r.press(Key::PageDown, SHIFT);
    assert_eq!(r.new.field.sel, Sel { tail: (page, 9), head: (page * 2, 9) });
    for _ in 0..3 { r.press(Key::PageUp, NONE); }
    assert_eq!(r.new.field.sel.head, (0, 0));
}

#[test]
fn a_reload_keeps_the_cursor_and_can_be_undone() {
    let mut r = Rig::new("um\ndois\ntrês\n");
    r.put((1, 2), (1, 2));
    r.new.cursor = (1, 2);
    r.new.apply_external("zero\num\ndois\n".into());
    assert_eq!((r.new.goto, r.new.dirty), (Some((1, 2)), false));
    r.press(Key::Z, CTRL);
    assert_eq!(&*r.new.text, "um\ndois\ntrês\n");
}

#[test]
fn nothing_to_erase_is_not_a_change() {
    let mut r = Rig::new("a");
    r.press(Key::Backspace, NONE);
    assert!(!r.shown.changed);
    r.press(Key::Tab, SHIFT);
    assert!(!r.shown.changed);
    r.frame(vec![text("b")]);
    assert!(r.shown.changed);
}

#[test]
fn a_huge_text_draws_only_what_fits() {
    let mut r = Solo::new(&"let a = 1; // nota\n".repeat(200_000));
    let t0 = std::time::Instant::now();
    for _ in 0..20 { r.frame(vec![text("x")]); r.frame(vec![key(Key::End, CTRL)]); r.frame(vec![key(Key::Home, CTRL)]); }
    assert!(t0.elapsed().as_secs() < 20, "{:?}", t0.elapsed());
}
