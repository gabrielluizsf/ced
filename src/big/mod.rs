//! Arquivos enormes, só para leitura: do disco sai apenas o que aparece na tela.
//!
//! O arquivo é visto como fileiras. Uma fileira é uma linha, ou um pedaço dela quando a linha passa de `MAX_ROW`.
//! O índice guarda onde começa cada bloco de `STEP` fileiras; uma página é um desses blocos, já com as cores.
mod index;
mod page;
mod rows;
mod scrollbar;
mod select;
#[cfg(test)]
mod tests;
pub mod view;

/// Fileiras por página.
const STEP: usize = 1024;
/// Maior fileira, em bytes.
const MAX_ROW: usize = 8192;
