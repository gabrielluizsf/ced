//! Os temas à escolha: os do Ced e os que as extensões trazem.
use crate::ext::themes::ThemeSpec;
use crate::theme::{Theme, THEMES};
use std::cell::RefCell;

thread_local! {
    // só a thread da interface escolhe temas
    static EXTRA: RefCell<Vec<&'static Theme>> = const { RefCell::new(Vec::new()) };
    /// Todos os já criados: recarregar as extensões não gasta memória de novo.
    static MADE: RefCell<Vec<&'static Theme>> = const { RefCell::new(Vec::new()) };
}

pub fn all() -> Vec<&'static Theme> { THEMES.iter().chain(EXTRA.with_borrow(|e| e.clone())).collect() }

/// Nunca falha: id desconhecido cai no primeiro tema.
pub fn theme_find(id: &str) -> &'static Theme { known(id).unwrap_or(&THEMES[0]) }

pub fn known(id: &str) -> Option<&'static Theme> { all().into_iter().find(|t| t.id == id) }

/// Troca os temas das extensões: (id completo, tema).
pub fn set_extra(list: &[(String, ThemeSpec)]) {
    let list = list.iter().map(|(id, s)| keep(id, s)).collect();
    EXTRA.with_borrow_mut(|e| *e = list);
}

fn keep(id: &str, s: &ThemeSpec) -> &'static Theme {
    MADE.with_borrow_mut(|made| {
        if let Some(t) = made.iter().find(|t| t.id == id && t.name == s.name && t.colors().iter().eq(s.colors.iter())) { return *t; }
        let fixed = |x: &str| -> &'static str { Box::leak(x.to_string().into_boxed_str()) };
        let t: &'static Theme = Box::leak(Box::new(Theme::new(fixed(id), fixed(&s.name), s.colors.each_ref().map(|c| fixed(c)))));
        made.push(t);
        t
    })
}
