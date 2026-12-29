//! Realce de sintaxe (syntect, regex em Rust puro) com um tema gerado a partir da paleta do Ced.
use crate::theme::{col, Theme};
use eframe::egui::{text::LayoutJob, text::TextFormat, Color32, FontId, Stroke};
use std::str::FromStr;
use std::sync::Arc;
use syntect::highlighting::{Color, HighlightIterator, HighlightState, Highlighter as SynHighlighter, ScopeSelectors, StyleModifier, Theme as SynTheme, ThemeItem, ThemeSettings};
use syntect::parsing::{ParseState, ScopeStack, SyntaxReference, SyntaxSet};
use syntect::util::LinesWithEndings;

/// Acima disto o realce roda em segundo plano (`highlight_bg`), sem travar a digitação.
pub const SYNC_MAX_BYTES: usize = 128 * 1024;
/// Maior pedaço de linha entregue de uma vez à gramática.
const MAX_PIECE: usize = 16 * 1024;

#[derive(Clone)]
pub struct Highlighter {
    ps: Arc<SyntaxSet>,
}

fn syn_color(c: Color32) -> Color { Color { r: c.r(), g: c.g(), b: c.b(), a: 255 } }

fn item(scopes: &str, c: Color32) -> ThemeItem {
    ThemeItem {
        scope: ScopeSelectors::from_str(scopes).expect("valid scope selector"),
        style: StyleModifier { foreground: Some(syn_color(c)), background: None, font_style: None },
    }
}

/// Tema do syntect nas cores do tema do Ced (sem fundo: quem pinta é a UI).
pub fn syn_theme(t: &Theme) -> SynTheme {
    SynTheme {
        name: Some(t.id.to_string()),
        author: None,
        settings: ThemeSettings { foreground: Some(syn_color(col(t.fg))), ..Default::default() },
        scopes: vec![
            item("comment, punctuation.definition.comment", col(t.com)),
            item("string, constant.character, punctuation.definition.string", col(t.str_)),
            item("constant.numeric, constant.language, constant.other", col(t.num)),
            item("keyword, storage, storage.modifier, storage.type.function, storage.type.class, storage.type.struct, storage.type.enum, storage.type.trait, storage.type.impl, storage.type.js, storage.type.ts, storage.type.tsx, storage.type.interface, storage.type.type, storage.type.namespace", col(t.kw)),
            item("storage.type, entity.name.type, entity.name.class, entity.name.struct, entity.name.enum, entity.name.trait, entity.name.namespace, support.type, support.class, entity.other.inherited-class", col(t.type_)),
            item("entity.name.function, support.function, variable.function, meta.function-call", col(t.fn_)),
            item("entity.name.tag, entity.other.attribute-name", col(t.kw)),
            item("punctuation, keyword.operator", col(t.dim)),
        ],
    }
}

impl Default for Highlighter { fn default() -> Self { Highlighter::new() } }

/// Faixas de bytes contíguas (início, fim, cor).
pub type Runs = Vec<(usize, usize, Color32)>;

/// Acrescenta uma faixa, juntando com a anterior quando a cor é a mesma.
pub fn push_run(out: &mut Runs, start: usize, end: usize, c: Color32) {
    if start >= end { return; }
    match out.last_mut() {
        Some(l) if l.2 == c && l.1 == start => l.1 = end,
        _ => out.push((start, end, c)),
    }
}

/// O que é comum a todas as linhas de um realce.
pub struct HlContext<'a> { ps: &'a SyntaxSet, theme: SynTheme, fg: Color32 }

/// Estado do realce no início de uma linha.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineColorer { parse: ParseState, state: HighlightState }

impl LineColorer {
    /// Pinta uma linha (com o `\n`) que começa no byte `pos`. `false` = cancelado.
    pub fn line(&mut self, cx: &HlContext, line: &str, pos: usize, out: &mut Runs, stop: &dyn Fn() -> bool) -> bool {
        let hl = SynHighlighter::new(&cx.theme);
        let mut a = 0;
        while a < line.len() {
            if stop() { return false; }
            // linhas gigantes (arquivos minificados) vão em pedaços: o custo cresce em linha reta com o tamanho
            let mut b = (a + MAX_PIECE).min(line.len());
            while !line.is_char_boundary(b) { b -= 1; }
            let piece = &line[a..b];
            let mut at = pos + a;
            if let Ok(ops) = self.parse.parse_line(piece, cx.ps) {
                for (style, s) in HighlightIterator::new(&mut self.state, &ops, piece, &hl) {
                    push_run(out, at, at + s.len(), Color32::from_rgb(style.foreground.r, style.foreground.g, style.foreground.b));
                    at += s.len();
                }
            }
            push_run(out, at, pos + b, cx.fg);
            a = b;
        }
        true
    }
}

impl Highlighter {
    pub fn new() -> Highlighter { Highlighter { ps: Arc::new(two_face::syntax::extra_newlines()) } }

    /// Sintaxe pela extensão ou pelo nome do arquivo (Makefile, Dockerfile...). Sem gramática -> None.
    pub fn syntax_for(&self, path: &str) -> Option<&SyntaxReference> {
        let name = crate::platform::file_name(path);
        let name = name.as_str();
        let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
        // a gramática de TSX é a única do conjunto que entende JSX
        let ext = match ext.as_str() { "mts" | "cts" => "ts", "jsx" => "tsx", "mjs" | "cjs" => "js", "htm" => "html", "hpp" | "hh" | "hxx" | "cxx" => "cpp", e => e };
        self.ps.find_syntax_by_extension(name).or_else(|| self.ps.find_syntax_by_extension(ext)).filter(|s| s.name != "Plain Text")
    }

    pub fn context(&self, t: &Theme) -> HlContext<'_> { HlContext { ps: &self.ps, theme: syn_theme(t), fg: col(t.fg) } }

    /// Estado inicial para um arquivo. Sem gramática -> None.
    pub fn colorer(&self, path: &str, t: &Theme) -> Option<LineColorer> {
        let syn = self.syntax_for(path)?;
        let theme = syn_theme(t);
        Some(LineColorer { parse: ParseState::new(syn), state: HighlightState::new(&SynHighlighter::new(&theme), ScopeStack::new()) })
    }

    /// Faixas de bytes contíguas com a cor de cada trecho, cobrindo todo o texto.
    #[cfg(test)]
    pub fn colors(&self, text: &str, path: &str, t: &Theme) -> Runs {
        let Some(mut st) = self.colorer(path, t).filter(|_| !text.is_empty()) else { return vec![(0, text.len(), col(t.fg))] };
        let cx = self.context(t);
        let mut out = Runs::new();
        let mut pos = 0;
        for line in LinesWithEndings::from(text) {
            st.line(&cx, line, pos, &mut out, &|| false);
            pos += line.len();
        }
        out
    }
}

/// Sublinhado ondulado/linha sob um trecho (diagnóstico do LSP).
#[derive(Debug, Clone, Copy)]
pub struct Underline { pub start: usize, pub end: usize, pub color: Color32 }

/// Monta o LayoutJob do TextEdit: cores de sintaxe + sublinhado dos diagnósticos (faixas em bytes).
pub fn build_job(text: &str, colors: &[(usize, usize, Color32)], marks: &[Underline], font: &FontId, wrap_width: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap_width;
    let mut cuts: Vec<usize> = vec![0, text.len()];
    for (a, b, _) in colors { cuts.push(*a); cuts.push(*b); }
    for m in marks { cuts.push(m.start.min(text.len())); cuts.push(m.end.min(text.len())); }
    cuts.retain(|&c| c <= text.len() && text.is_char_boundary(c));
    cuts.sort_unstable();
    cuts.dedup();
    let mut ci = 0usize;
    for w in cuts.windows(2) {
        let (a, b) = (w[0], w[1]);
        if a == b { continue; }
        while ci + 1 < colors.len() && colors[ci].1 <= a { ci += 1; }
        let color = colors.get(ci).filter(|c| c.0 <= a && a < c.1).map(|c| c.2).unwrap_or(Color32::GRAY);
        let mut fmt = TextFormat { font_id: font.clone(), color, ..Default::default() };
        if let Some(m) = marks.iter().find(|m| m.start <= a && b <= m.end.max(m.start + 1)) {
            fmt.underline = Stroke::new(1.5_f32, m.color);
        }
        job.append(&text[a..b], 0.0, fmt);
    }
    job
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::theme_find;

    #[test]
    fn colors_cover_whole_text_without_gaps() {
        let h = Highlighter::new();
        let t = theme_find("phosphor");
        let src = "fn main() {\n    let x = \"oi\"; // nota\n}\n";
        let c = h.colors(src, "a.rs", t);
        assert_eq!(c.first().unwrap().0, 0);
        assert_eq!(c.last().unwrap().1, src.len());
        for w in c.windows(2) { assert_eq!(w[0].1, w[1].0); }
        let at = |needle: &str| { let i = src.find(needle).unwrap(); c.iter().find(|r| r.0 <= i && i < r.1).unwrap().2 };
        assert_eq!(at("fn"), col(t.kw), "palavra-chave");
        assert_eq!(at("\"oi\""), col(t.str_), "string");
        assert_eq!(at("// nota"), col(t.com), "comentário");
        assert_ne!(at("fn"), at("// nota"));
    }

    #[test]
    fn several_languages_have_grammars() {
        let h = Highlighter::new();
        for f in ["a.c", "a.cpp", "a.rs", "a.py", "a.java", "a.go", "a.js", "a.ts", "a.tsx", "a.jsx", "a.html", "a.css", "a.md", "Makefile"] {
            assert!(h.syntax_for(f).is_some(), "sem gramática para {f}");
        }
        for (f, name) in [("a.zig", "Zig"), ("a.ts", "TypeScript"), ("a.tsx", "TypeScriptReact"), ("a.jsx", "TypeScriptReact")] {
            assert_eq!(h.syntax_for(f).unwrap().name, name, "{f}");
        }
        assert!(h.syntax_for("LICENSE").is_none());
        assert_eq!(h.colors("const x = 1", "LICENSE", theme_find("ice")).len(), 1, "sem gramática: cor única");
    }

    #[test]
    fn zig_typescript_and_jsx_are_colored() {
        let (h, t) = (Highlighter::new(), theme_find("ice"));
        let at = |src: &str, f: &str, needle: &str| { let i = src.find(needle).unwrap(); h.colors(src, f, t).iter().find(|r| r.0 <= i && i < r.1).unwrap().2 };
        let zig = "const std = @import(\"std\"); // nota\n";
        assert_eq!(at(zig, "a.zig", "const"), col(t.kw));
        assert_eq!(at(zig, "a.zig", "std\")"), col(t.str_));
        assert_eq!(at(zig, "a.zig", "nota"), col(t.com));
        let ts = "interface A { x: number }\nconst s: string = 'oi'; // nota\n";
        for k in ["interface", "const"] { assert_eq!(at(ts, "a.ts", k), col(t.kw), "{k}"); }
        assert_eq!(at(ts, "a.ts", "oi'"), col(t.str_));
        assert_eq!(at(ts, "a.ts", "nota"), col(t.com));
        for f in ["a.jsx", "a.tsx"] {
            let jsx = "const a = <div id=\"x\">don't</div>; // nota\n";
            assert_eq!(at(jsx, f, "div"), col(t.kw), "{f}");
            assert_ne!(at(jsx, f, "t</div>"), col(t.str_), "{f}: o apóstrofo do texto não abre uma string");
            assert_eq!(at(jsx, f, "nota"), col(t.com), "{f}");
        }
    }

    #[test]
    fn empty_text_is_plain_and_huge_text_is_colored() {
        let h = Highlighter::new();
        let t = theme_find("ice");
        assert_eq!(h.colors("", "a.rs", t).len(), 1);
        let line = "let x = \"ação\"; ".repeat(4000); // uma só linha, maior que MAX_PIECE
        let c = h.colors(&line, "a.rs", t);
        assert!(c.len() > 4000);
        assert_eq!((c[0].0, c.last().unwrap().1), (0, line.len()));
    }

    #[test]
    fn job_has_underline_on_diagnostics_and_keeps_text() {
        let text = "let x = 1;\nlet y = 2;\n";
        let colors = vec![(0, text.len(), Color32::WHITE)];
        let marks = [Underline { start: 4, end: 5, color: Color32::RED }];
        let job = build_job(text, &colors, &marks, &FontId::monospace(13.0), f32::INFINITY);
        assert_eq!(job.text, text);
        let under: Vec<_> = job.sections.iter().filter(|s| s.format.underline.width > 0.0).collect();
        assert_eq!(under.len(), 1);
        assert_eq!(&text[under[0].byte_range.clone()], "x");
    }

    #[test]
    fn job_splits_on_multibyte_boundaries() {
        let text = "é = 'ção';\n";
        let colors = vec![(0, 2, Color32::RED), (2, text.len(), Color32::BLUE)];
        let job = build_job(text, &colors, &[], &FontId::monospace(13.0), f32::INFINITY);
        assert_eq!(job.text, text);
        assert_eq!(job.sections.len(), 2);
    }
}
