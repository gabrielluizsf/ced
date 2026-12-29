//! Tradutor offline por dicionário de conceitos, atrás de uma interface de provedor.
//! Sem rede, sem programa externo e sem modelo: aqui só as regras de gramática de interface; as palavras
//! e os moldes vêm de extensões.

mod detect;
mod engine;
mod glossary;
mod inflect;
mod lex;
mod pattern;
mod phrase;
#[cfg(test)]
mod tests;

pub use engine::Dictionary;
pub use glossary::{parse_form, parse_pos, Entry, Words, LANGS};

use std::sync::Arc;

/// Textos de uma extensão a traduzir.
pub struct Batch {
    pub texts: Vec<String>,
    /// Todos os textos da extensão: é com eles que se descobre o idioma de origem.
    pub corpus: Arc<Vec<String>>,
    /// Idioma declarado no `extension.json` (vence a detecção).
    pub declared: Option<String>,
    pub target: String,
    /// Palavras e moldes registrados por extensões.
    pub words: Arc<Words>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Answer {
    /// Texto inteiro coberto: pode aparecer na tela.
    Full(String),
    /// Cobertura abaixo do limite: o original fica e isto vai para a dica.
    Partial(String),
}

pub trait Provider: Send + Sync {
    /// Uma resposta por texto; `None` = manter o original.
    fn translate(&self, batch: &Batch) -> Vec<Option<Answer>>;
    /// Muda quando o que o provedor sabe muda (invalida o cache em disco).
    fn stamp(&self) -> u64 { 0 }
}
