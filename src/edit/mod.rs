//! Campo de edição do Ced: monta só as linhas visíveis e guarda só o que muda.
//!
//! Uma posição é sempre (linha, coluna em caracteres), base 0. Bytes aparecem só dentro de `Buffer`.
pub mod buffer;
pub mod field;
mod history;
mod indent;
mod input;
mod layout;
mod moves;
mod paint;
#[cfg(test)]
mod tests;
pub mod view;
mod wrap;

/// (linha, coluna em caracteres).
pub type At = (usize, usize);

/// Seleção: `head` é onde está o cursor e `tail` onde ela começou.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Sel { pub tail: At, pub head: At }

impl Sel {
    pub fn one(at: At) -> Sel { Sel { tail: at, head: at } }
    pub fn is_empty(&self) -> bool { self.tail == self.head }
    pub fn sorted(&self) -> (At, At) { (self.tail.min(self.head), self.tail.max(self.head)) }
}
