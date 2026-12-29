//! Temas de uma extensão: a lista `themes` do `extension.json`, conferida antes de valer.
use crate::i18n::{tr, tr_args};
use crate::theme::{contrast, hex_rgb};
use serde_json::Value;

const MAX: usize = 20;
/// Nome da cor, o contraste mínimo com o fundo e os painéis, e de qual cor ela vem se faltar.
/// Texto e avisos precisam ser legíveis: é com eles que o Ced mostra o que uma extensão pede.
pub const COLORS: [(&str, f64, Option<usize>); 14] = [
    ("background", 0.0, None), ("panel", 0.0, None), ("text", 4.5, None), ("dim", 2.0, None), ("accent", 3.0, None), ("accent2", 2.0, None),
    ("error", 3.0, None), ("warning", 3.0, None), ("keyword", 1.5, Some(4)), ("string", 1.5, Some(7)), ("number", 1.5, Some(6)),
    ("comment", 1.5, Some(3)), ("type", 1.5, Some(5)), ("function", 1.5, Some(2)),
];

#[derive(Debug, Clone, PartialEq)]
pub struct ThemeSpec { pub id: String, pub name: String, /** Na ordem de `COLORS`. */ pub colors: [String; 14] }

pub fn parse(v: Option<&Value>) -> Result<Vec<ThemeSpec>, String> {
    let Some(v) = v else { return Ok(Vec::new()) };
    let list = v.as_array().ok_or_else(|| tr("extension.json: \"themes\" must be a list"))?;
    if list.len() > MAX { return Err(tr_args("extension.json: too many themes (up to {max})", &[("max", &MAX)])); }
    let mut out: Vec<ThemeSpec> = Vec::new();
    for t in list {
        let text = |k: &str| t.get(k).and_then(Value::as_str).unwrap_or("").trim();
        let id = text("id");
        if !super::manifest::valid_id(id) || out.iter().any(|o| o.id == id) { return Err(tr_args("theme «{id}»: the id is invalid or repeated (use a-z, 0-9 and hyphen)", &[("id", &id)])); }
        let name = crate::agents::clean::one_line(text("name"), 24);
        if name.is_empty() { return Err(tr_args("theme «{id}»: \"name\" is missing", &[("id", &id)])); }
        out.push(ThemeSpec { id: id.into(), name, colors: colors(id, t.get("colors").unwrap_or(&Value::Null))? });
    }
    Ok(out)
}

fn colors(id: &str, v: &Value) -> Result<[String; 14], String> {
    if let Some(k) = v.as_object().and_then(|o| o.keys().find(|k| !COLORS.iter().any(|c| c.0 == *k))) {
        return Err(tr_args("theme «{id}»: unknown color «{color}»", &[("id", &id), ("color", k)]));
    }
    let mut out: [String; 14] = Default::default();
    for (i, (key, _, from)) in COLORS.iter().enumerate() {
        out[i] = match (v.get(key), from) {
            (Some(c), _) => c.as_str().filter(|c| hex_rgb(c).is_some()).map(str::to_ascii_lowercase)
                .ok_or_else(|| tr_args("theme «{id}»: the color «{color}» must look like \"#1a2b3c\"", &[("id", &id), ("color", key)]))?,
            (None, Some(f)) => out[*f].clone(),
            (None, None) => return Err(tr_args("theme «{id}»: the color «{color}» is missing", &[("id", &id), ("color", key)])),
        };
    }
    if let Some(key) = unreadable(&out.each_ref().map(String::as_str)) {
        return Err(tr_args("theme «{id}»: the color «{color}» cannot be read over the background or the panel (too little contrast)", &[("id", &id), ("color", &key)]));
    }
    Ok(out)
}

/// A primeira cor sem contraste suficiente.
pub fn unreadable(c: &[&str; 14]) -> Option<&'static str> {
    COLORS.iter().enumerate().find(|(i, (_, min, _))| contrast(c[*i], c[0]).min(contrast(c[*i], c[1])) < *min).map(|(_, k)| k.0)
}
