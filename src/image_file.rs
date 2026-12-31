//! Lê imagens (PNG, JPEG, WebP, GIF, BMP, ICO e TGA) com limites: um arquivo malfeito não esgota a memória.

use crate::i18n::tr;
use image::{DynamicImage, ImageDecoder, ImageReader, Limits};
use std::io::Cursor;
use std::path::Path;

const MAX_FILE: u64 = 128 * 1024 * 1024;
const MAX_SIDE: u32 = 32_768;
const MAX_PIXELS: u64 = 40_000_000;
const RASTER: [&str; 9] = ["png", "jpg", "jpeg", "webp", "gif", "bmp", "ico", "tga", "jfif"];

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind { Raster, Svg }

#[derive(Clone)]
pub struct Pixels { pub w: usize, pub h: usize, pub rgba: Vec<u8> }

pub fn kind(path: &str) -> Option<Kind> {
    let ext = Path::new(path).extension()?.to_str()?.to_lowercase();
    if ext == "svg" { Some(Kind::Svg) } else { RASTER.contains(&ext.as_str()).then_some(Kind::Raster) }
}

/// Pontos da imagem e o nome do formato. O tamanho é conferido no cabeçalho, antes de reservar memória.
pub fn decode(data: &[u8], name: &str) -> Result<(Pixels, String), String> {
    let bad = |_| tr("this file is not a picture Ced can read").to_string();
    let mut r = ImageReader::new(Cursor::new(data));
    // o TGA não tem assinatura: só ele é reconhecido pelo nome
    if name.to_lowercase().ends_with(".tga") { r.set_format(image::ImageFormat::Tga); } else { r = r.with_guessed_format().map_err(|e| e.to_string())?; }
    let format = r.format().map(|f| format!("{f:?}").to_uppercase()).unwrap_or_default();
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(512 * 1024 * 1024);
    r.limits(limits);
    let mut d = r.into_decoder().map_err(bad)?;
    let (w, h) = d.dimensions();
    if w == 0 || h == 0 || w as u64 * h as u64 > MAX_PIXELS { return Err(tr("the picture is too large").into()); }
    // fotos de celular vêm deitadas, com a rotação anotada
    let turn = d.orientation().ok();
    let mut i = DynamicImage::from_decoder(d).map_err(bad)?;
    if let Some(t) = turn { i.apply_orientation(t); }
    let i = i.into_rgba8();
    Ok((Pixels { w: i.width() as usize, h: i.height() as usize, rgba: i.into_raw() }, format))
}

pub fn read(path: &Path) -> Result<Vec<u8>, String> {
    let m = std::fs::metadata(path).map_err(|_| tr("the picture was not found").to_string())?;
    if !m.is_file() { return Err(tr("the picture was not found").into()); }
    if m.len() > MAX_FILE { return Err(tr("the picture is too large").into()); }
    std::fs::read(path).map_err(|e| e.to_string())
}

/// Reduz para caber em `side`: cada ponto é a média da área que ele cobre (com a transparência pesando).
pub fn shrink(p: Pixels, side: usize) -> Pixels {
    let big = p.w.max(p.h);
    if big <= side { return p; }
    let (w, h) = ((p.w * side / big).max(1), (p.h * side / big).max(1));
    let mut rgba = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        let (y0, y1) = (y * p.h / h, ((y + 1) * p.h / h).max(y * p.h / h + 1));
        for x in 0..w {
            let (x0, x1) = (x * p.w / w, ((x + 1) * p.w / w).max(x * p.w / w + 1));
            let (mut sum, mut alpha) = ([0u64; 3], 0u64);
            for yy in y0..y1 { for c in p.rgba[(yy * p.w + x0) * 4..(yy * p.w + x1) * 4].chunks_exact(4) { let a = c[3] as u64; alpha += a; for k in 0..3 { sum[k] += c[k] as u64 * a; } } }
            let n = ((y1 - y0) * (x1 - x0)) as u64;
            rgba.extend(sum.map(|s| if alpha == 0 { 0 } else { (s / alpha) as u8 }));
            rgba.push((alpha / n) as u8);
        }
    }
    Pixels { w, h, rgba }
}

/// As imagens da mesma pasta, em ordem de nome.
pub fn siblings(path: &str) -> Vec<String> {
    let dir = Path::new(path).parent().unwrap_or(Path::new("."));
    let mut v: Vec<String> = std::fs::read_dir(dir).into_iter().flatten().flatten().filter(|e| e.file_type().is_ok_and(|t| !t.is_dir()))
        .map(|e| e.path().to_string_lossy().into_owned()).filter(|p| kind(p).is_some()).collect();
    v.sort_by_key(|p| p.to_lowercase());
    v
}

/// Posição de `path` entre as vizinhas. Compara como caminho: no Windows, `C:/a/b.png` e `C:\a\b.png` são o mesmo arquivo.
pub fn place(all: &[String], path: &str) -> Option<usize> { all.iter().position(|p| Path::new(p) == Path::new(path)) }

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32, body: bool) -> Vec<u8> {
        let mut out = Vec::new();
        let mut e = png::Encoder::new(&mut out, w, h);
        e.set_color(png::ColorType::Rgba);
        let mut e = e.write_header().unwrap();
        if body { e.write_image_data(&[200, 100, 0, 255].repeat((w * h) as usize)).unwrap(); }
        let _ = e.finish();
        out
    }

    #[test]
    fn reads_the_common_formats_and_refuses_the_rest() {
        let src = image::RgbaImage::from_pixel(6, 4, image::Rgba([250, 0, 0, 255]));
        for (f, ext) in [(image::ImageFormat::Png, "png"), (image::ImageFormat::Jpeg, "jpg"), (image::ImageFormat::WebP, "webp"), (image::ImageFormat::Gif, "gif"), (image::ImageFormat::Bmp, "bmp"), (image::ImageFormat::Ico, "ico"), (image::ImageFormat::Tga, "tga")] {
            let mut out = Cursor::new(Vec::new());
            let i = DynamicImage::ImageRgba8(src.clone());
            if ext == "jpg" { DynamicImage::ImageRgb8(i.to_rgb8()).write_to(&mut out, f).unwrap(); } else { i.write_to(&mut out, f).unwrap(); }
            let (p, _) = decode(out.get_ref(), &format!("a.{ext}")).unwrap_or_else(|e| panic!("{ext}: {e}"));
            assert_eq!((p.w, p.h), (6, 4), "{ext}");
            assert!(p.rgba[0] > 230 && p.rgba[1] < 25, "{ext}");
            assert_eq!(kind(&format!("/x/A.{}", ext.to_uppercase())), Some(Kind::Raster));
            // cortado no meio: erro ou parte da imagem, nunca queda
            let _ = decode(&out.get_ref()[..out.get_ref().len() / 2], &format!("a.{ext}"));
        }
        assert!(decode(b"texto", "a.png").is_err() && decode(b"", "a.tga").is_err());
        assert!(decode(&png(30_000, 30_000, false), "a.png").is_err(), "o cabeçalho promete imagem gigante");
        assert_eq!((kind("a.svg"), kind("a.rs"), kind("png")), (Some(Kind::Svg), None, None));
    }

    #[test]
    fn shrinking_keeps_the_shape_and_the_colour_of_the_edges() {
        let p = shrink(decode(&png(2000, 500, true), "a.png").unwrap().0, 960);
        assert_eq!((p.w, p.h, &p.rgba[..4]), (960, 240, &[200, 100, 0, 255][..]));
        let half = shrink(Pixels { w: 2, h: 1, rgba: vec![255, 0, 0, 255, 0, 0, 0, 0] }, 1);
        assert_eq!(half.rgba, [255, 0, 0, 127], "o transparente não escurece a borda");
    }
}
