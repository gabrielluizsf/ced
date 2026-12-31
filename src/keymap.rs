//! Atalhos configuráveis. Um atalho é texto: "Ctrl+Shift+Tab", "Alt+Left", "F5", "Ctrl+apostrophe".
//! Os nomes de tecla seguem a convenção do Ced original (apostrophe, period, space, Return…), então o
//! settings.ini antigo continua valendo. Só os atalhos alterados pelo usuário são gravados.
use crate::i18n::{tr, tr_mark};
use eframe::egui::{Key, Modifiers};
use std::collections::BTreeMap;

pub struct KeyCmd {
    pub id: &'static str,
    pub label: &'static str,
    pub desc: &'static str,
    /// Atalho padrão; nas linhas fixas é só o texto exibido.
    pub def: &'static str,
    /// Vale também com o foco dentro do terminal.
    pub global: bool,
    /// Informativo: não pode ser reconfigurado (mouse).
    pub fixed: bool,
}

const fn kc(id: &'static str, label: &'static str, desc: &'static str, def: &'static str, global: bool, fixed: bool) -> KeyCmd {
    KeyCmd { id, label, desc, def, global, fixed }
}

pub static CMDS: &[KeyCmd] = &[
    kc("term_toggle", tr_mark("Toggle terminal"), tr_mark("Opens or hides the terminal panel. If all were closed, creates a new one."), "Ctrl+apostrophe", true, false),
    kc("fullscreen", tr_mark("Full screen"), tr_mark("Enters or leaves full screen."), "F11", true, false),
    kc("term_next", tr_mark("Next terminal"), tr_mark("Moves the cursor to the next open terminal (wraps to the first at the end)."), "Ctrl+Tab", true, false),
    kc("term_prev", tr_mark("Previous terminal"), tr_mark("Moves the cursor to the previous terminal."), "Ctrl+Shift+Tab", true, false),
    kc("run", tr_mark("Run"), tr_mark("Runs the current file or project in the terminal."), "F5", true, false),
    kc("test", tr_mark("Test project"), tr_mark("Runs the project's test suites (one per language), without opening files."), "Shift+F5", true, false),
    kc("search", tr_mark("Search file"), tr_mark("Opens the quick search of project files."), "Ctrl+p", true, false),
    kc("open_file", tr_mark("Open file"), tr_mark("Chooses a file to open."), "Ctrl+o", false, false),
    kc("open_folder", tr_mark("Open folder"), tr_mark("Chooses a project folder."), "Ctrl+Shift+o", false, false),
    kc("save", tr_mark("Save"), tr_mark("Saves the current file (auto-save also saves by itself)."), "Ctrl+s", false, false),
    kc("close_tab", tr_mark("Close tab"), tr_mark("Closes the current file."), "Ctrl+w", false, false),
    kc("complete", tr_mark("Autocomplete"), tr_mark("Asks the language server (LSP) for code suggestions."), "Ctrl+space", false, false),
    kc("definition", tr_mark("Go to definition"), tr_mark("Jumps to where the symbol under the cursor was defined."), "Ctrl+period", false, false),
    kc("docs", tr_mark("Symbol documentation"), tr_mark("Shows the documentation and errors of the symbol under the cursor."), "Ctrl+k", false, false),
    kc("docs_alt", tr_mark("Documentation (alternative)"), tr_mark("Second shortcut for the symbol documentation."), "F1", false, false),
    kc("nav_back", tr_mark("Go back"), tr_mark("Returns to where you were before jumping to a definition."), "Alt+Left", false, false),
    kc("md_preview", tr_mark("Markdown preview"), tr_mark("Toggles a .md file between code and the rendered version (README opens rendered)."), "Ctrl+Shift+v", false, false),
    kc("mouse_def", tr_mark("Definition with the mouse"), tr_mark("Ctrl + click on a symbol jumps to its definition."), tr_mark("Ctrl + click"), false, true),
    kc("mouse_hover", tr_mark("Documentation with the mouse"), tr_mark("Resting the mouse on a symbol shows the documentation and errors."), tr_mark("Hover the mouse"), false, true),
    kc("mouse_back", tr_mark("Back with the mouse"), tr_mark("The mouse \"back\" button returns to the previous position."), tr_mark("Back button"), false, true),
];

pub fn cmd(id: &str) -> Option<&'static KeyCmd> { CMDS.iter().find(|c| c.id == id) }

/// Nome de tecla (estilo GDK) <-> egui::Key.
const NAMES: &[(&str, Key)] = &[
    ("apostrophe", Key::Quote), ("period", Key::Period), ("comma", Key::Comma), ("space", Key::Space),
    ("Left", Key::ArrowLeft), ("Right", Key::ArrowRight), ("Up", Key::ArrowUp), ("Down", Key::ArrowDown),
    ("Tab", Key::Tab), ("Return", Key::Enter), ("Escape", Key::Escape), ("BackSpace", Key::Backspace),
    ("Delete", Key::Delete), ("Insert", Key::Insert), ("Home", Key::Home), ("End", Key::End),
    ("Page_Up", Key::PageUp), ("Page_Down", Key::PageDown),
    ("slash", Key::Slash), ("backslash", Key::Backslash), ("semicolon", Key::Semicolon), ("minus", Key::Minus),
    ("equal", Key::Equals), ("grave", Key::Backtick), ("bracketleft", Key::OpenBracket), ("bracketright", Key::CloseBracket),
    ("0", Key::Num0), ("1", Key::Num1), ("2", Key::Num2), ("3", Key::Num3), ("4", Key::Num4),
    ("5", Key::Num5), ("6", Key::Num6), ("7", Key::Num7), ("8", Key::Num8), ("9", Key::Num9),
    ("a", Key::A), ("b", Key::B), ("c", Key::C), ("d", Key::D), ("e", Key::E), ("f", Key::F), ("g", Key::G),
    ("h", Key::H), ("i", Key::I), ("j", Key::J), ("k", Key::K), ("l", Key::L), ("m", Key::M), ("n", Key::N),
    ("o", Key::O), ("p", Key::P), ("q", Key::Q), ("r", Key::R), ("s", Key::S), ("t", Key::T), ("u", Key::U),
    ("v", Key::V), ("w", Key::W), ("x", Key::X), ("y", Key::Y), ("z", Key::Z),
    ("F1", Key::F1), ("F2", Key::F2), ("F3", Key::F3), ("F4", Key::F4), ("F5", Key::F5), ("F6", Key::F6),
    ("F7", Key::F7), ("F8", Key::F8), ("F9", Key::F9), ("F10", Key::F10), ("F11", Key::F11), ("F12", Key::F12),
];

fn key_from_name(n: &str) -> Option<Key> {
    NAMES.iter().find(|(s, _)| s.eq_ignore_ascii_case(n)).map(|(_, k)| *k)
}
fn key_name(k: Key) -> Option<&'static str> { NAMES.iter().find(|(_, x)| *x == k).map(|(s, _)| *s) }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Accel { pub key: Key, pub ctrl: bool, pub shift: bool, pub alt: bool }

pub fn parse(s: &str) -> Option<Accel> {
    if s.is_empty() { return None; }
    let parts: Vec<&str> = s.split('+').collect();
    let (mut ctrl, mut shift, mut alt) = (false, false, false);
    for (i, p) in parts.iter().enumerate() {
        if i + 1 < parts.len() {
            let slot = match p.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => &mut ctrl,
                "shift" => &mut shift,
                "alt" => &mut alt,
                _ => return None,
            };
            if *slot { return None; }
            *slot = true;
        } else {
            return Some(Accel { key: key_from_name(p)?, ctrl, shift, alt });
        }
    }
    None
}

/// Texto canônico a partir de uma tecla pressionada.
pub fn accel_from(key: Key, m: &Modifiers) -> Option<String> {
    let name = key_name(key)?;
    let mut s = String::new();
    if m.ctrl { s.push_str("Ctrl+"); }
    if m.shift { s.push_str("Shift+"); }
    if m.alt { s.push_str("Alt+"); }
    s.push_str(name);
    Some(s)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetResult { Ok, Bad, NeedsMod, Conflict(&'static str), Fixed }

/// Mapa de atalhos: padrões + o que o usuário trocou.
#[derive(Debug, Clone, Default)]
pub struct Keymap { pub overrides: BTreeMap<String, String> }

impl Keymap {
    /// Descarta o que ficou inválido (arquivo editado à mão, comando removido).
    pub fn new(mut overrides: BTreeMap<String, String>) -> Keymap {
        overrides.retain(|id, v| cmd(id).is_some_and(|c| !c.fixed) && parse(v).is_some());
        Keymap { overrides }
    }

    /// Atalho em uso (personalizado ou padrão).
    pub fn accel(&self, id: &str) -> &str {
        let Some(c) = cmd(id) else { return "" };
        if c.fixed { return c.def; }
        self.overrides.get(id).map(String::as_str).unwrap_or(c.def)
    }

    pub fn is_custom(&self, id: &str) -> bool { self.overrides.contains_key(id) }

    pub fn matches(&self, id: &str, key: Key, m: &Modifiers) -> bool {
        let Some(c) = cmd(id) else { return false };
        if c.fixed { return false; }
        parse(self.accel(id)).is_some_and(|a| a.key == key && a.ctrl == m.ctrl && a.shift == m.shift && a.alt == m.alt)
    }

    pub fn set(&mut self, id: &str, accel: &str) -> SetResult {
        let Some(c) = cmd(id) else { return SetResult::Bad };
        if c.fixed { return SetResult::Fixed; }
        let Some(a) = parse(accel) else { return SetResult::Bad };
        // tecla de caractere sozinha (ou só com Shift) atrapalharia a digitação
        let fkey = NAMES.iter().any(|(n, k)| *k == a.key && n.starts_with('F') && n.len() > 1 && n[1..].chars().all(|c| c.is_ascii_digit()));
        if !fkey && !(a.ctrl || a.alt) { return SetResult::NeedsMod; }
        for o in CMDS.iter().filter(|o| !o.fixed && o.id != id) {
            if parse(self.accel(o.id)) == Some(a) { return SetResult::Conflict(o.id); }
        }
        let mods = Modifiers { ctrl: a.ctrl, shift: a.shift, alt: a.alt, ..Default::default() };
        let canon = accel_from(a.key, &mods).unwrap_or_else(|| accel.to_string());
        if canon == c.def { self.overrides.remove(id); } else { self.overrides.insert(id.to_string(), canon); }
        SetResult::Ok
    }

    pub fn reset(&mut self, id: &str) { self.overrides.remove(id); }
    pub fn reset_all(&mut self) { self.overrides.clear(); }
}

/// Texto para exibir: "Ctrl+Shift+Tab" -> "Ctrl + Shift + Tab", "apostrophe" -> "'".
pub fn label(accel: &str) -> String {
    if CMDS.iter().any(|c| c.fixed && c.def == accel) { return tr(accel).to_string(); }
    let Some(a) = parse(accel) else { return accel.to_string() };
    let mut s = String::new();
    if a.ctrl { s.push_str("Ctrl + "); }
    if a.shift { s.push_str("Shift + "); }
    if a.alt { s.push_str("Alt + "); }
    let name = key_name(a.key).unwrap_or("?");
    let nice = match name {
        "apostrophe" => "'", "period" => ".", "comma" => ",", "space" => tr("Space"), "Left" => "←", "Right" => "→",
        "Up" => "↑", "Down" => "↓", "Return" => "Enter", "Escape" => "Esc", "BackSpace" => "Backspace",
        "slash" => "/", "backslash" => "\\", "semicolon" => ";", "minus" => "-", "equal" => "=", "grave" => "`",
        "bracketleft" => "[", "bracketright" => "]", "Page_Up" => "PgUp", "Page_Down" => "PgDn", n => n,
    };
    if nice.chars().count() == 1 { s.push_str(&nice.to_uppercase()); } else { s.push_str(nice); }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(ctrl: bool, shift: bool, alt: bool) -> Modifiers { Modifiers { ctrl, shift, alt, ..Default::default() } }

    #[test]
    fn defaults_are_valid_and_unique() {
        for c in CMDS.iter().filter(|c| !c.fixed) { assert!(parse(c.def).is_some(), "{} inválido", c.id); }
        let k = Keymap::default();
        for (i, a) in CMDS.iter().filter(|c| !c.fixed).enumerate() {
            for b in CMDS.iter().filter(|c| !c.fixed).skip(i + 1) {
                assert_ne!(parse(k.accel(a.id)), parse(k.accel(b.id)), "{} e {} colidem", a.id, b.id);
            }
        }
    }

    #[test]
    fn matching() {
        let k = Keymap::default();
        assert!(k.matches("save", Key::S, &m(true, false, false)));
        assert!(!k.matches("save", Key::S, &m(true, true, false)));
        assert!(k.matches("term_prev", Key::Tab, &m(true, true, false)));
        assert!(k.matches("term_toggle", Key::Quote, &m(true, false, false)));
        assert!(k.matches("run", Key::F5, &m(false, false, false)));
        assert!(k.matches("nav_back", Key::ArrowLeft, &m(false, false, true)));
        assert!(!k.matches("mouse_def", Key::A, &m(true, false, false)), "linha fixa nunca casa");
    }

    #[test]
    fn set_rules() {
        let mut k = Keymap::default();
        assert_eq!(k.set("run", "F6"), SetResult::Ok);
        assert_eq!(k.accel("run"), "F6");
        assert!(k.is_custom("run"));
        assert_eq!(k.set("run", "F5"), SetResult::Ok);
        assert!(!k.is_custom("run"), "igual ao padrão não é gravado");
        assert_eq!(k.set("run", "x"), SetResult::NeedsMod);
        assert_eq!(k.set("run", "Shift+x"), SetResult::NeedsMod);
        assert_eq!(k.set("run", "Ctrl+s"), SetResult::Conflict("save"));
        assert_eq!(k.set("run", "Ctrl+Shift+"), SetResult::Bad);
        assert_eq!(k.set("nada", "Ctrl+j"), SetResult::Bad);
        assert_eq!(k.set("mouse_def", "Ctrl+j"), SetResult::Fixed);
        k.reset_all();
        assert!(k.overrides.is_empty());
    }

    #[test]
    fn invalid_overrides_dropped() {
        let mut o = BTreeMap::new();
        o.insert("run".into(), "F6".into());
        o.insert("nao_existe".into(), "Ctrl+j".into());
        o.insert("save".into(), "lixo".into());
        o.insert("mouse_def".into(), "Ctrl+j".into());
        let k = Keymap::new(o);
        assert_eq!(k.overrides.len(), 1);
    }

    #[test]
    fn labels_and_accel_from() {
        assert_eq!(label("Ctrl+Shift+Tab"), "Ctrl + Shift + Tab");
        assert_eq!(label("Ctrl+apostrophe"), "Ctrl + '");
        assert_eq!(label("Ctrl+s"), "Ctrl + S");
        assert_eq!(label("Alt+Left"), "Alt + ←");
        assert_eq!(label("Ctrl + clique"), "Ctrl + clique");
        assert_eq!(accel_from(Key::Quote, &m(true, false, false)).as_deref(), Some("Ctrl+apostrophe"));
        assert_eq!(accel_from(Key::Tab, &m(true, true, false)).as_deref(), Some("Ctrl+Shift+Tab"));
    }
}
