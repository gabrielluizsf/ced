//! Teclado, área de transferência e composição de caracteres.
use super::{buffer::Buffer, field::Field, indent, layout::{self, Layout}, moves, At, Sel};
use eframe::egui::{os::OperatingSystem, Event, ImeEvent, Key, Modifiers};

pub struct Env<'a> { pub os: OperatingSystem, pub now: f64, pub unit: &'a str, pub page: usize, pub layout: Layout<'a> }

/// Teclas que atrapalham enquanto o sistema compõe um caractere.
pub fn clashes_with_ime(e: &Event) -> bool {
    matches!(e, Event::Key { repeat: true, .. } | Event::Key { key: Key::Backspace | Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight, .. })
}

/// Sobe ou desce fileiras, procurando a mesma posição horizontal.
fn vertical(f: &mut Field, b: &Buffer, env: &Env, rows: isize) {
    env.layout.sync(&mut f.rows, b);
    let g = env.layout.galley(b.line(f.sel.head.0));
    let c = layout::cursor(&g, f.sel.head.1, f.hug);
    let (row, last) = (f.rows.top(f.sel.head.0) + c.rcursor.row, f.rows.total() - 1);
    if rows < 0 && row == 0 || rows > 0 && row == last { let to = if rows < 0 { (0, 0) } else { b.end() }; f.move_head(to); return; }
    let x = f.goal.unwrap_or_else(|| g.pos_from_cursor(&c).min.x);
    let (line, sub) = f.rows.find(row.saturating_add_signed(rows).min(last));
    let (col, hug) = layout::column(&env.layout.galley(b.line(line)), sub, x);
    (f.sel.head, f.hug, f.goal) = ((line, col), hug, Some(x));
}

/// Começo ou fim da fileira do cursor.
fn row_edge(f: &mut Field, b: &Buffer, env: &Env, end: bool) {
    let g = env.layout.galley(b.line(f.sel.head.0));
    let row = layout::cursor(&g, f.sel.head.1, f.hug).rcursor.row;
    let (col, hug) = layout::column(&g, row, if end { f32::INFINITY } else { f32::NEG_INFINITY });
    f.move_head((f.sel.head.0, col));
    f.hug = hug;
}

/// Teclas que só movem o cursor. `false` = não é uma delas.
fn travel(f: &mut Field, b: &Buffer, env: &Env, key: Key, m: &Modifiers) -> bool {
    let mac = env.os == OperatingSystem::Mac;
    if m.command && key == Key::A { f.place(Sel { tail: (0, 0), head: b.end() }); return true; }
    if m.is_none() && !f.sel.is_empty() && matches!(key, Key::ArrowLeft | Key::ArrowRight) {
        let (lo, hi) = f.sel.sorted();
        f.place(Sel::one(if key == Key::ArrowLeft { lo } else { hi }));
        return true;
    }
    // atalhos de terminal que o macOS aceita em qualquer campo
    let key = if mac && m.ctrl && !m.shift {
        match key { Key::A => Key::Home, Key::E => Key::End, Key::P => Key::ArrowUp, Key::N => Key::ArrowDown, Key::B => Key::ArrowLeft, Key::F => Key::ArrowRight, _ => return false }
    } else { key };
    let plain = mac && m.ctrl && !m.shift;
    let (word, ends, edge) = ((m.alt || m.ctrl) && !plain, m.mac_cmd && !plain, (m.command || m.ctrl) && !plain);
    let at = f.sel.head;
    let to: Option<At> = match key {
        Key::ArrowLeft if word => Some(moves::prev_word(b, at)),
        Key::ArrowRight if word => Some(moves::next_word(b, at)),
        Key::ArrowLeft if !ends => Some(moves::left(b, at)),
        Key::ArrowRight if !ends => Some(moves::right(b, at)),
        Key::ArrowUp | Key::Home if edge => Some((0, 0)),
        Key::ArrowDown | Key::End if edge => Some(b.end()),
        Key::Home | Key::ArrowLeft => { row_edge(f, b, env, false); None }
        Key::End | Key::ArrowRight => { row_edge(f, b, env, true); None }
        Key::ArrowUp => { vertical(f, b, env, -1); None }
        Key::ArrowDown => { vertical(f, b, env, 1); None }
        Key::PageUp => { vertical(f, b, env, -(env.page as isize)); None }
        Key::PageDown => { vertical(f, b, env, env.page as isize); None }
        _ => return false,
    };
    if let Some(p) = to { f.move_head(p); f.hug = key == Key::ArrowRight && word; }
    if !m.shift || plain { f.sel.tail = f.sel.head; }
    true
}

/// Apaga a seleção ou, sem ela, até `to`.
fn erase(f: &mut Field, b: &mut Buffer, now: f64, to: impl FnOnce(&Buffer, At) -> At) -> bool {
    let (lo, hi) = if f.sel.is_empty() { let t = to(b, f.sel.head); (t.min(f.sel.head), t.max(f.sel.head)) } else { f.sel.sorted() };
    f.replace(b, lo, hi, "", now, true)
}

/// Até a beirada da linha ou, já nela, uma letra além.
fn to_edge(b: &Buffer, at: At, start: bool) -> At {
    let edge = (at.0, if start { 0 } else { b.len_of(at.0) });
    if edge != at { edge } else if start { moves::left(b, at) } else { moves::right(b, at) }
}

fn key(f: &mut Field, b: &mut Buffer, env: &Env, key: Key, m: &Modifiers) -> bool {
    let now = env.now;
    let word = m.alt || m.ctrl;
    match key {
        Key::Enter if !m.command && !m.ctrl && !m.alt => { let t = indent::newline(b, f.sel.sorted().0); f.insert(b, &t, now, true) }
        Key::Tab if !m.ctrl && !m.alt => {
            if !m.shift && f.sel.tail.0 == f.sel.head.0 { return f.insert(b, env.unit, now, true); }
            let (r, with, sel) = indent::lines(b, f.sel, env.unit, m.shift);
            if b[r.clone()] == with { return false; }
            f.swap(b, r, &with, now, false, |_| sel)
        }
        Key::Y if m.matches_logically(Modifiers::COMMAND) => f.step(b, true),
        Key::Z if m.matches_logically(Modifiers::SHIFT | Modifiers::COMMAND) => f.step(b, true),
        Key::Z if m.matches_logically(Modifiers::COMMAND) => f.step(b, false),
        Key::Backspace if m.mac_cmd => erase(f, b, now, |b, at| to_edge(b, at, true)),
        Key::Backspace if word => erase(f, b, now, moves::prev_word),
        Key::Backspace => erase(f, b, now, moves::left),
        Key::Delete if m.shift && env.os == OperatingSystem::Windows => false,
        Key::Delete if m.mac_cmd => erase(f, b, now, |b, at| to_edge(b, at, false)),
        Key::Delete if word => erase(f, b, now, moves::next_word),
        Key::Delete => erase(f, b, now, moves::right),
        Key::H if m.ctrl => erase(f, b, now, moves::left),
        Key::W if m.ctrl => erase(f, b, now, moves::prev_word),
        Key::K if m.ctrl => erase(f, b, now, |b, at| to_edge(b, at, false)),
        Key::U if m.ctrl => erase(f, b, now, |b, at| to_edge(b, at, true)),
        _ => false,
    }
}

fn ime(f: &mut Field, b: &mut Buffer, env: &Env, e: &ImeEvent) -> bool {
    match e {
        ImeEvent::Enabled => { f.ime_on = true; f.composing = None; false }
        ImeEvent::Disabled => { f.ime_on = false; false }
        ImeEvent::Preedit(t) | ImeEvent::Commit(t) if t == "\n" || t == "\r" => false,
        ImeEvent::Preedit(t) => {
            let start = f.sel.sorted().0;
            let changed = f.insert(b, t, env.now, true);
            f.sel = Sel { tail: start, head: f.sel.head };
            f.composing = Some(f.sel);
            changed
        }
        ImeEvent::Commit(t) => {
            f.ime_on = false;
            // clicar em outro lugar no meio da composição deixa o texto como está
            let moved = f.composing.take().is_some_and(|s| s != f.sel);
            if t.is_empty() || moved { f.sel = Sel::one(f.sel.head); return false; }
            f.insert(b, t, env.now, true)
        }
    }
}

/// O que o evento fez: mudou o texto, e o que copiar.
#[derive(Default)]
pub struct Did { pub changed: bool, pub copy: Option<String> }

pub fn event(f: &mut Field, b: &mut Buffer, env: &Env, e: &Event) -> Did {
    let mut did = Did::default();
    match e {
        Event::Copy | Event::Cut if !f.sel.is_empty() => {
            let (lo, hi) = f.sel.sorted();
            did.copy = Some(b.slice(lo, hi).to_string());
            if matches!(e, Event::Cut) { did.changed = f.insert(b, "", env.now, false); }
        }
        Event::Paste(t) if !t.is_empty() => did.changed = f.insert(b, t, env.now, false),
        // a quebra de linha chega pela tecla Enter
        Event::Text(t) if !t.is_empty() && t != "\n" && t != "\r" => did.changed = f.insert(b, t, env.now, true),
        Event::Key { key: k, pressed: true, modifiers: m, .. } => if !travel(f, b, env, *k, m) { did.changed = key(f, b, env, *k, m); },
        Event::Ime(i) => did.changed = ime(f, b, env, i),
        _ => {}
    }
    did
}
