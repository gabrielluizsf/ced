//! Prévia da imagem que um agente mostra: conferida, reduzida e guardada como PNG.

use crate::agents::files::regular;
use crate::i18n::tr;
use crate::image_file::{decode, read, shrink, Pixels};
use std::path::Path;

/// Lado maior da prévia.
const SIDE: usize = 960;

fn encode(p: &Pixels) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, p.w as u32, p.h as u32);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().and_then(|mut w| w.write_image_data(&p.rgba)).map_err(|e| e.to_string())?;
    Ok(out)
}

/// Atalhos não são seguidos: o caminho veio de um agente.
pub fn preview(path: &Path) -> Result<Vec<u8>, String> {
    if regular(path).is_none() { return Err(tr("the picture was not found").into()); }
    encode(&shrink(decode(&read(path)?, &path.to_string_lossy())?.0, SIDE))
}
