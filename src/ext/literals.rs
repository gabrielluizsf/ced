//! Textos fixos de uma extensão (da árvore do Oxc): só eles podem ser traduzidos. Todo o resto que
//! aparece na tela é dado (nomes de arquivo, mensagens de commit, saída de programa) e nunca é
//! traduzido nem entregue ao tradutor.

use oxc::allocator::Allocator;
use oxc::ast::ast::*;
use oxc::ast_visit::{walk, Visit};
use oxc::parser::Parser;
use oxc::span::SourceType;
use std::collections::BTreeSet;

const MAX_LITERALS: usize = 2000;
const MAX_LEN: usize = 300;

#[derive(Debug, Default, Clone)]
pub struct Literals {
    exact: BTreeSet<String>,
    /// Template literals: partes fixas; a chave é o texto com `{0}`, `{1}`… entre elas.
    templates: Vec<(Vec<String>, String)>,
}

/// Parece texto para gente, e não identificador, ícone, caminho, endereço ou argumento de programa.
pub fn human(s: &str) -> bool {
    let t = s.trim();
    if t.is_empty() || t.chars().count() > MAX_LEN || !t.chars().any(char::is_alphabetic) { return false; }
    if t.contains("://") || t.contains("{{") || t.starts_with(['-', '/', '#', '.', '~', '%', '$']) { return false; }
    if t.chars().any(|c| !c.is_ascii() && c.is_alphabetic()) { return true; }
    let one_word = !t.contains(char::is_whitespace);
    if one_word && (t.contains(['/', '_', '\\', '=', '<']) || t.trim_end_matches('.').contains('.')) { return false; }
    let title = t.starts_with(|c: char| c.is_uppercase()) && t.chars().any(char::is_lowercase);
    !one_word || title
}

fn template_key(parts: &[String]) -> String {
    let mut k = String::new();
    for (i, p) in parts.iter().enumerate() {
        if i > 0 { k.push_str(&format!("{{{}}}", i - 1)); }
        k.push_str(p);
    }
    k
}

/// Valores que ocupam as lacunas, se o texto tiver a forma do molde.
fn capture<'t>(parts: &[String], text: &'t str) -> Option<Vec<&'t str>> {
    let mut rest = text.strip_prefix(parts.first()?.as_str())?.strip_suffix(parts.last()?.as_str())?;
    let mut values = Vec::new();
    for middle in &parts[1..parts.len() - 1] {
        let at = rest.find(middle.as_str())?;
        values.push(&rest[..at]);
        rest = &rest[at + middle.len()..];
    }
    values.push(rest);
    values.iter().all(|v| !v.is_empty()).then_some(values)
}

impl Literals {
    /// Um texto do manifesto ou um literal do código.
    pub fn add(&mut self, s: &str) {
        if self.exact.len() < MAX_LITERALS && s.chars().count() <= MAX_LEN && !s.trim().is_empty() { self.exact.insert(s.to_string()); }
    }

    fn add_template(&mut self, parts: Vec<String>) {
        let fixed = parts.join(" ");
        let adjacent = parts.len() > 2 && parts[1..parts.len() - 1].iter().any(String::is_empty);
        if adjacent || parts.iter().any(|p| p.contains('{')) || !human(&fixed) || self.templates.len() >= MAX_LITERALS { return; }
        let key = template_key(&parts);
        if !self.templates.iter().any(|t| t.1 == key) { self.templates.push((parts, key)); }
    }

    pub fn merge(&mut self, other: Literals) {
        for s in other.exact { self.add(&s); }
        for (parts, _) in other.templates { self.add_template(parts); }
    }

    /// Todos os textos (para descobrir o idioma).
    pub fn corpus(&self) -> Vec<String> {
        self.exact.iter().cloned().chain(self.templates.iter().map(|t| t.0.join(" "))).collect()
    }

    /// Chave de tradução do texto na tela e os valores das lacunas; `None` = é dado, não traduzir.
    pub fn find<'a, 't>(&'a self, text: &'t str) -> Option<(&'a str, Vec<&'t str>)> {
        if let Some(k) = self.exact.get(text) { return Some((k, Vec::new())); }
        self.templates.iter().filter_map(|(parts, key)| capture(parts, text).map(|v| (parts.iter().map(String::len).sum::<usize>(), key.as_str(), v)))
            .max_by_key(|m| m.0).map(|m| (m.1, m.2))
    }
}

/// Propriedades cujo valor é identificador ou dado, nunca texto.
const CODE_KEYS: &[&str] = &["id", "action", "icon", "kind", "color", "payload", "value", "style", "main", "t"];

struct Collector { out: Literals }

impl<'a> Visit<'a> for Collector {
    fn visit_string_literal(&mut self, it: &StringLiteral<'a>) {
        if let Some(s) = it.value.as_str() { if human(s) { self.out.add(s); } }
    }

    fn visit_template_literal(&mut self, it: &TemplateLiteral<'a>) {
        let parts: Option<Vec<String>> = it.quasis.iter().map(|q| q.value.cooked.and_then(|c| c.as_str()).map(str::to_string)).collect();
        if let Some(parts) = parts {
            if parts.len() == 1 { if human(&parts[0]) { self.out.add(&parts[0]); } }
            else { self.out.add_template(parts); }
        }
        walk::walk_template_literal(self, it);
    }

    fn visit_call_expression(&mut self, it: &CallExpression<'a>) {
        // argumentos de programa não são texto de tela
        if matches!(&it.callee, Expression::StaticMemberExpression(m) if m.property.name.as_str() == "exec") { return; }
        walk::walk_call_expression(self, it);
    }

    fn visit_object_property(&mut self, it: &ObjectProperty<'a>) {
        if matches!(&it.key, PropertyKey::StaticIdentifier(i) if CODE_KEYS.contains(&i.name.as_str())) { return; }
        walk::walk_object_property(self, it);
    }

    // tipos do TypeScript ('a' | 'b') não aparecem na tela
    fn visit_ts_type(&mut self, _: &TSType<'a>) {}
}

pub fn collect(src: &str, file_name: &str) -> Literals {
    let allocator = Allocator::default();
    let st = SourceType::from_path(file_name).unwrap_or_else(|_| SourceType::ts());
    let parsed = Parser::new(&allocator, src, st).parse();
    let mut c = Collector { out: Literals::default() };
    c.visit_program(&parsed.program);
    c.out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_human_text_and_skips_code() {
        let l = collect(r#"
            type K = 'Tipo Nao';
            ced.exec('git', ['commit', 'Mensagem fixa de argumento']);
            const x = { id: 'Meu Id', action: 'Abrir', title: '打开', icon: 'git-branch', tip: 'Delete file' };
            f('git-branch', './a.txt', 'https://x.y/z', '--amend', 'main', `已提交 ${n} 个文件`);
        "#, "a.ts");
        assert_eq!(l.exact.iter().map(String::as_str).collect::<Vec<_>>(), ["Delete file", "打开"]);
        assert_eq!(l.find("已提交 12 个文件"), Some(("已提交 {0} 个文件", vec!["12"])));
        assert_eq!(l.find("fix: 修复"), None, "mensagem de commit é dado");
    }
}
