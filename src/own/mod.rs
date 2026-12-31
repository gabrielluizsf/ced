//! Partes pequenas escritas para o Ced no lugar de bibliotecas: menos código de terceiros dentro do editor.
pub mod download;
pub mod sha256;
pub mod untar;
pub mod zip;
#[cfg(test)]
pub mod zip_make;
#[cfg(test)]
mod zip_tests;
