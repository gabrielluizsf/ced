//! TypeScript -> JavaScript com o Oxc (Rust puro). Só remove tipos; o código roda no Boa.

use oxc::allocator::Allocator;
use oxc::codegen::Codegen;
use oxc::parser::Parser;
use oxc::semantic::SemanticBuilder;
use oxc::span::SourceType;
use oxc::transformer::{TransformOptions, Transformer};
use std::path::Path;

/// Converte `src` (TS ou JS) em JS. Erros de sintaxe voltam como texto legível.
pub fn transpile(src: &str, file_name: &str) -> Result<String, String> {
    let allocator = Allocator::default();
    let st = SourceType::from_path(file_name).unwrap_or_else(|_| SourceType::ts());
    let ret = Parser::new(&allocator, src, st).parse();
    if !ret.diagnostics.is_empty() {
        return Err(ret.diagnostics.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; "));
    }
    let mut program = ret.program;
    // `enum` exige a avaliação de enums ligada, senão o Oxc entra em pânico
    let sem = SemanticBuilder::new().with_enum_eval(true).build(&program);
    if !sem.diagnostics.is_empty() {
        return Err(sem.diagnostics.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; "));
    }
    let scoping = sem.semantic.into_scoping();
    let opts = TransformOptions::default();
    let t = Transformer::new(&allocator, Path::new(file_name), &opts).build_with_scoping(scoping, &mut program);
    if !t.diagnostics.is_empty() {
        return Err(t.diagnostics.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; "));
    }
    Ok(Codegen::new().build(&program).code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_types() {
        let js = transpile("interface A { x: number }\nconst f = (a: A): number => a.x;\nenum E { A, B }\n", "a.ts").unwrap();
        assert!(!js.contains("interface") && !js.contains(": number"), "{js}");
        assert!(js.contains("E"), "{js}");
    }

    #[test]
    fn syntax_error_is_reported() {
        assert!(transpile("const = ;", "a.ts").is_err());
    }
}
