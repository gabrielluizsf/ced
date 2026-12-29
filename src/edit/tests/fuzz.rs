//! Sequências sorteadas de teclas e cliques nos dois campos.
use super::rig::*;
use eframe::egui::{Event, Key, Modifiers, Pos2};

const NONE: Modifiers = Modifiers::NONE;
const BODY: &str = "fn main() {\n    let x = (1, 2);\n\n\tif x.0 == 1 {\n\t\tfoo_bar(x);\n    }\n}\n";

fn run(seed: u64, body: &str, words: &[&str], keys: &[(Key, Modifiers)], steps: usize) {
    let mut r = Rig::new(body);
    let mut d = Dice(seed);
    for n in 0..steps {
        let e = match d.roll(10) {
            0..=2 => text(d.pick(words)),
            3 => Event::Paste(d.pick(&["um\ndois\n", "x", "  a\n\n", "colado"]).into()),
            4 => if d.roll(2) == 0 { Event::Copy } else { Event::Cut },
            _ => { let (k, m) = d.pick(keys); key(k, m) }
        };
        let m = if let Event::Key { modifiers, .. } = &e { *modifiers } else { NONE };
        let before = (r.old.text.clone(), r.old_sel());
        r.frame_with(vec![e.clone()], m);
        assert_eq!(Rig::copied(&r.a.out), Rig::copied(&r.b.out));
        r.same(&format!("semente {seed}, passo {n}: {e:?} em {before:?}"));
    }
}

const PLAIN: &[(Key, Modifiers)] = &[
    (Key::Enter, NONE), (Key::Tab, NONE), (Key::Tab, SHIFT), (Key::Backspace, NONE), (Key::Backspace, NONE), (Key::Delete, NONE),
    (Key::ArrowLeft, NONE), (Key::ArrowRight, NONE), (Key::ArrowLeft, SHIFT), (Key::ArrowRight, SHIFT), (Key::Home, NONE), (Key::End, NONE), (Key::Home, SHIFT), (Key::End, SHIFT),
    (Key::Home, CTRL), (Key::End, CTRL), (Key::ArrowUp, CTRL), (Key::ArrowDown, CTRL), (Key::K, CTRL), (Key::U, CTRL), (Key::A, CTRL),
];
const WORDS: &[(Key, Modifiers)] = &[
    (Key::ArrowLeft, CTRL), (Key::ArrowRight, CTRL), (Key::Backspace, CTRL), (Key::Delete, CTRL), (Key::W, CTRL), (Key::ArrowLeft, Modifiers { shift: true, ..CTRL }), (Key::ArrowRight, Modifiers { shift: true, ..CTRL }),
    (Key::ArrowRight, NONE), (Key::ArrowLeft, NONE), (Key::Enter, NONE), (Key::End, NONE), (Key::Home, NONE),
];

#[test]
fn typing_and_keys_give_the_same_text_and_selection() {
    for seed in 1..=12 { run(seed, BODY, &["a", "(", " ", "é", "😀", "x_1"], PLAIN, 60); }
    run(99, "", &["a", " "], PLAIN, 60);
}

#[test]
fn word_keys_give_the_same_text_and_selection() {
    for seed in 1..=12 { run(seed, BODY, &["a", "(", " ", "x_1 "], WORDS, 60); }
}

#[test]
fn up_and_down_keep_the_column() {
    let body = "uma linha comprida aqui\ncurta\n\noutra linha comprida\nfim\n\n\n\n\n\n\n\n";
    for start in [(0, 0), (0, 3), (0, 23), (1, 5), (3, 11)] {
        let mut r = Rig::new(body);
        r.put(start, start);
        for (n, (k, m)) in [(Key::ArrowDown, NONE), (Key::ArrowDown, SHIFT), (Key::ArrowDown, NONE), (Key::ArrowUp, NONE), (Key::ArrowUp, SHIFT), (Key::ArrowUp, NONE), (Key::ArrowUp, NONE)].into_iter().enumerate() {
            r.press(k, m);
            r.same(&format!("de {start:?}, tecla {n}"));
        }
    }
}

#[test]
fn clicks_and_drags_land_on_the_same_place() {
    let body = format!("{BODY}{}\nçedilha é 😀 aqui\n", "palavra comprida ".repeat(20));
    let mut r = Rig::new(&body);
    let mut d = Dice(7);
    for n in 0..60 {
        let at = |d: &mut Dice| Pos2::new(d.roll(640) as f32, 9.0 + d.roll(300) as f32);
        let (p, q, m) = (at(&mut d), at(&mut d), d.pick(&[NONE, NONE, SHIFT]));
        r.time += 1.0;
        r.frame_with(vec![Event::PointerMoved(p)], m);
        r.frame_with(vec![button(p, true, m)], m);
        r.same(&format!("clique {n} em {p:?} {m:?}"));
        if d.roll(2) == 0 { r.frame_with(vec![Event::PointerMoved(q)], m); r.same(&format!("arrasto {n} de {p:?} a {q:?}")); }
        r.frame_with(vec![button(q, false, m)], m);
        r.same(&format!("soltar {n}"));
    }
}
