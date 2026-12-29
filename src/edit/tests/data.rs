//! Texto com índice de linhas e contagem de fileiras, contra as contas feitas do zero.
use super::{old, rig::Dice};
use crate::edit::{buffer::{difference, Buffer}, layout::Layout, wrap::Rows};
use eframe::egui::{self, FontId};

const PIECES: &[&str] = &["a", "palavra ", "\n", "\n", "é", "😀", "\t", "foo.bar-baz/", "漢字かな、", "    ", "xxxxxxxxxxxxxxxxxxxxxxxx", "\u{A0}", "(a, b);"];

fn cut(b: &str, d: &mut Dice) -> usize { let mut i = d.roll(b.len() + 1); while !b.is_char_boundary(i) { i -= 1; } i }

#[test]
fn the_line_index_follows_every_edit() {
    let mut d = Dice(3);
    let mut b = Buffer::from("ação\n\nfim\r\nx");
    let (mut from, mut rev) = (b.to_string(), b.rev());
    for n in 0..1500 {
        let (x, y) = (cut(&b, &mut d), cut(&b, &mut d));
        let (x, y) = if d.roll(3) == 0 { (x.min(y), x.max(y).min(x.min(y) + 40)) } else { (x, x) };
        let y = (y..=b.len()).find(|i| b.is_char_boundary(*i)).unwrap();
        let mut want = b.to_string();
        let with = d.pick(PIECES);
        want.replace_range(x..y, with);
        let gone = b[x..y].to_string();
        assert_eq!(b.replace(x..y, with), gone);
        assert_eq!(&*b, want);
        let clean = Buffer::from(want.as_str());
        assert_eq!(b.line_count(), clean.line_count());
        for l in 0..b.line_count() { assert_eq!((b.span(l), b.line(l)), (clean.span(l), old::line_text(&want, l))); }
        let (pre, suf) = b.same_since(rev).unwrap();
        assert!(from[..pre.min(from.len())] == b[..pre.min(b.len())] && from[from.len() - suf.min(from.len())..] == b[b.len() - suf.min(b.len())..], "passo {n}");
        if d.roll(4) == 0 { from = b.to_string(); rev = b.rev(); }
    }
    for idx in 0..=b.chars().count() {
        let at = old::line_col(&b, idx);
        assert_eq!(b.byte(at), old::char_to_byte(&b, idx));
        assert_eq!(b.at(b.byte(at)), at);
    }
    assert_eq!(b.clamp((9999, 9999)), b.end());
    assert!(b.same_since(1).is_none(), "outro texto");
}

#[test]
fn the_difference_is_minimal_and_never_cuts_a_character() {
    for (a, b) in [("ação", "açéo"), ("aa", "aaa"), ("", "x"), ("é", "è"), ("igual", "igual"), ("abab", "ab")] {
        let (r, with) = difference(a, b);
        let mut s = a.to_string();
        s.replace_range(r, with);
        assert_eq!(s, b);
    }
}

fn with_ui(ppp: f32, mut f: impl FnMut(&egui::Ui)) {
    let ctx = egui::Context::default();
    let mut i = egui::RawInput::default();
    i.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(ppp);
    let _ = ctx.run(i, |ctx| { egui::CentralPanel::default().show(ctx, |ui| f(ui)); });
}

#[test]
fn rows_are_counted_like_egui_breaks_them() {
    for (ppp, size) in [(1.0, 13.0), (1.25, 13.0), (1.5, 14.0), (2.0, 11.5)] {
        with_ui(ppp, |ui| {
            let mut d = Dice(11);
            let font = FontId::monospace(size);
            for n in 0..250 {
                let line: String = (0..d.roll(60)).map(|_| d.pick(PIECES)).filter(|p| *p != "\n").collect();
                let l = Layout { ui, font: &font, wrap: 24.0 + d.roll(700) as f32 * 0.7 };
                let mut rows = Rows::default();
                l.sync(&mut rows, &Buffer::from(line.as_str()));
                assert_eq!(rows.total(), l.galley(&line).rows.len(), "{n}: largura {} escala {ppp} {line:?}", l.wrap);
            }
        });
    }
}

#[test]
fn counted_rows_follow_every_edit() {
    with_ui(1.0, |ui| {
        let mut d = Dice(5);
        let font = FontId::monospace(13.0);
        let l = Layout { ui, font: &font, wrap: 90.0 };
        let (mut b, mut rows) = (Buffer::from("a\n".repeat(5)), Rows::default());
        for _ in 0..400 {
            for _ in 0..1 + d.roll(3) {
                let x = cut(&b, &mut d);
                let y = (x + d.roll(12)..=b.len()).find(|i| b.is_char_boundary(*i)).unwrap_or(b.len());
                b.replace(x..if d.roll(2) == 0 { y } else { x }, d.pick(PIECES));
            }
            l.sync(&mut rows, &b);
            let mut clean = Rows::default();
            l.sync(&mut clean, &b);
            assert_eq!(rows.total(), clean.total());
            let mut row = 0;
            for line in 0..b.line_count() {
                assert_eq!((rows.top(line), clean.top(line)), (row, row));
                for sub in 0..l.galley(b.line(line)).rows.len() { assert_eq!(rows.find(row), (line, sub)); row += 1; }
            }
            assert_eq!(row, rows.total());
        }
    });
}
