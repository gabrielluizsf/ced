//! O ícone de cada arquivo na árvore, nas abas e na busca: o desenho de uma extensão ou, sem ele, o do Ced.
use crate::icons::{self, Kind};
use crate::theme::Theme;
use eframe::egui::{Color32, Rect, Ui};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

struct Logo { end: String, /** Muda com o desenho: o egui guarda a imagem pelo nome. */ name: String, svg: Arc<[u8]> }

// só a thread da interface desenha
thread_local! { static LOGOS: RefCell<Vec<Logo>> = const { RefCell::new(Vec::new()) }; }

/// Troca os desenhos das extensões: final do nome -> SVG.
pub fn set(list: BTreeMap<String, String>) {
    let list = list.into_iter().map(|(end, svg)| {
        let mut h = DefaultHasher::new();
        svg.hash(&mut h);
        Logo { end, name: format!("file-icon/{:x}", h.finish()), svg: svg.into_bytes().into() }
    }).collect();
    LOGOS.with_borrow_mut(|l| *l = list);
}

fn logo(path: &str) -> Option<(String, Arc<[u8]>)> {
    let name = crate::platform::file_name(path);
    let (_, end) = name.rsplit_once('.')?;
    LOGOS.with_borrow(|l| l.iter().find(|l| l.end.eq_ignore_ascii_case(end)).map(|l| (l.name.clone(), l.svg.clone())))
}

/// Desenha o ícone de 16x16 centrado em `rect`.
pub fn paint(ui: &Ui, rect: Rect, path: &str, kind: Kind, t: &Theme, phase: f32) {
    let logo = if matches!(kind, Kind::Folder | Kind::FolderOpen) { None } else { logo(path) };
    match logo {
        Some((name, svg)) => crate::crisp::icon(ui, &name, svg, Color32::WHITE, rect.center(), 16.0),
        None => icons::paint(ui.painter(), rect, kind, t, phase),
    }
}

#[cfg(test)]
#[path = "file_icons_tests.rs"]
mod tests;
