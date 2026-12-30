//! Desenhos que uma extensão dá aos arquivos: a lista `icons` do `extension.json` (final do nome -> arquivo .svg).
use super::{ExtHost, State};
use crate::i18n::{tr, tr_args};
use resvg::usvg::roxmltree::Document;
use serde_json::Value;
use std::collections::BTreeMap;

const MAX: usize = 200;
const MAX_SVG: usize = 64 * 1024;
/// Só formas e cores. Ficam de fora imagens (leriam arquivos do computador), textos, filtros e
/// `use` (uma repetição dentro da outra pode travar o editor).
const TAGS: [&str; 17] = ["svg", "g", "defs", "path", "rect", "circle", "ellipse", "line", "polyline", "polygon", "linearGradient", "radialGradient", "stop", "clipPath", "title", "desc", "metadata"];

pub fn parse(v: Option<&Value>) -> Result<BTreeMap<String, String>, String> {
    let Some(v) = v else { return Ok(BTreeMap::new()) };
    let o = v.as_object().filter(|o| o.len() <= MAX).ok_or_else(|| tr_args("extension.json: \"icons\" must be an object with up to {max} file name endings", &[("max", &MAX)]))?;
    o.iter().map(|(end, file)| {
        let file = file.as_str().unwrap_or("");
        let good = (1..=16).contains(&end.len()) && end.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
            && file.ends_with(".svg") && !file.contains(['/', '\\', ':', '\0']);
        if good { Ok((end.clone(), file.to_string())) } else { Err(tr_args("icon «{name}»: use a file name ending (a-z and 0-9, without the dot) and a .svg at the root", &[("name", end)])) }
    }).collect()
}

/// Um desenho simples, que pode ir para a tela?
pub fn safe(svg: &str) -> Result<(), String> {
    if svg.len() > MAX_SVG { return Err(tr("the drawing is larger than 64 KiB").into()); }
    let doc = Document::parse(svg).map_err(|e| e.to_string())?;
    match doc.descendants().filter(|n| n.is_element()).map(|n| n.tag_name().name()).find(|n| !TAGS.contains(n)) {
        Some(tag) => Err(tr_args("the drawing has <{tag}>: only shapes and colors are allowed", &[("tag", &tag)])),
        None => Ok(()),
    }
}

impl ExtHost {
    /// Final do nome -> desenho, das extensões ativas. As instaladas vêm depois das embutidas e valem mais.
    pub fn file_icons(&self) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        for e in self.exts.iter().filter(|e| e.info.state == State::Active) {
            for (end, file) in &e.info.manifest.icons {
                if let Some(svg) = e.assets.get(file).filter(|s| safe(s).is_ok()) { out.insert(end.clone(), svg.clone()); }
            }
        }
        out
    }
}
