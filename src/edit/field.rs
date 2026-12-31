//! Estado do campo: seleção, desfazer e o que cada edição faz com eles.
use super::{buffer::Buffer, history::History, At, Sel};
use std::ops::Range;

#[derive(Default)]
pub struct Field {
    pub sel: Sel,
    /// No ponto em que a linha quebra, o cursor fica no fim da fileira de cima em vez do começo da de baixo.
    pub(super) hug: bool,
    /// Posição horizontal que o cursor procura ao subir e descer.
    pub(super) goal: Option<f32>,
    pub(super) hist: History,
    /// O teclado do sistema está compondo um caractere.
    pub(super) ime_on: bool,
    /// O trecho provisório da composição.
    pub(super) composing: Option<Sel>,
    /// Hora da última ação, para o cursor não piscar enquanto se usa.
    pub(super) acted: f64,
    pub(super) cache: super::paint::Cache,
    pub(super) rows: super::wrap::Rows,
    /// Já apareceu na tela.
    pub shown: bool,
}

impl Field {
    pub fn put_cursor(&mut self, b: &Buffer, at: At) { self.place(Sel::one(b.clamp(at))); self.composing = None; }

    /// Muda a seleção e esquece de onde o cursor vinha.
    pub(super) fn place(&mut self, s: Sel) { self.sel = s; self.goal = None; self.hug = false; }

    /// Move só o cursor; a seleção continua presa onde começou.
    pub(super) fn move_head(&mut self, at: At) { self.place(Sel { tail: self.sel.tail, head: at }); }

    /// Troca um trecho. `after` recebe o texto novo e diz onde fica a seleção.
    pub(super) fn swap(&mut self, b: &mut Buffer, r: Range<usize>, with: &str, now: f64, joins: bool, after: impl FnOnce(&Buffer) -> Sel) -> bool {
        if r.is_empty() && with.is_empty() { return false; }
        let (before, at) = (self.sel, r.start);
        let old = b.replace(r, with);
        self.place(after(b));
        self.hist.record(at, old, with, before, self.sel, now, joins);
        true
    }

    /// Escreve no lugar da seleção e deixa o cursor depois do texto.
    pub fn insert(&mut self, b: &mut Buffer, with: &str, now: f64, joins: bool) -> bool {
        let (lo, hi) = self.sel.sorted();
        self.replace(b, lo, hi, with, now, joins)
    }

    pub fn replace(&mut self, b: &mut Buffer, lo: At, hi: At, with: &str, now: f64, joins: bool) -> bool {
        let r = b.byte(lo)..b.byte(hi);
        let end = r.start + with.len();
        self.swap(b, r, with, now, joins, |b| Sel::one(b.at(end)))
    }

    /// Texto novo vindo do disco: vira um passo que dá para desfazer.
    pub fn external(&mut self, b: &mut Buffer, new: &str) {
        let (r, with) = super::buffer::difference(b, new);
        let sel = self.sel;
        self.swap(b, r, with, f64::NEG_INFINITY, false, |b| Sel { tail: b.clamp(sel.tail), head: b.clamp(sel.head) });
        self.composing = None;
    }

    pub(crate) fn step(&mut self, b: &mut Buffer, redo: bool) -> bool {
        let Some(s) = (if redo { self.hist.redo(b) } else { self.hist.undo(b) }) else { return false };
        self.place(Sel { tail: b.clamp(s.tail), head: b.clamp(s.head) });
        true
    }
}
