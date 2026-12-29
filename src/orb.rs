//! O orb do Ced: desenhado no egui (animado) e rasterizado em PNG para o ícone do atalho.
//! Mesmas proporções do desenho original em cairo (medidas relativas ao raio; k = r/56).
use crate::theme::{col, hex_rgb, Theme};
use eframe::egui::{self, epaint::PathShape, Color32, Pos2, Stroke};
use std::f32::consts::{PI, TAU};

#[derive(Debug, Clone, Copy)]
pub enum OrbShape {
    Disc { r: f32, rgba: [f32; 4] },
    /// Anel com `width`; `sweep >= TAU` é anel completo; pontas arredondadas.
    Ring { r: f32, width: f32, a0: f32, sweep: f32, rgba: [f32; 4] },
}

fn rgba(hex: &str, a: f32) -> [f32; 4] {
    let (r, g, b) = hex_rgb(hex).unwrap_or((255, 0, 255));
    [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, a]
}

/// Camadas do orb, de baixo para cima. `r` é o raio externo.
pub fn shapes(r: f32, phase: f32, t: &Theme) -> Vec<OrbShape> {
    let a = phase % TAU;
    let k = r / 56.0;
    vec![
        OrbShape::Disc { r, rgba: rgba(t.accent, 0.07) },
        OrbShape::Ring { r, width: 1.5 * k, a0: 0.0, sweep: TAU, rgba: rgba(t.accent, 0.30) },
        OrbShape::Ring { r, width: 3.0 * k, a0: a, sweep: 1.25 * PI, rgba: rgba(t.accent, 0.95) },
        OrbShape::Ring { r: r - 11.0 * k, width: 2.0 * k, a0: -a * 0.7, sweep: 0.8 * PI, rgba: rgba(t.accent2, 0.70) },
        OrbShape::Ring { r: r - 21.0 * k, width: 1.0 * k, a0: 0.0, sweep: TAU, rgba: rgba(t.accent2, 0.22) },
        OrbShape::Disc { r: r - 32.0 * k, rgba: rgba(t.accent, 0.10) },
        OrbShape::Ring { r: r - 32.0 * k, width: 1.5 * k, a0: 0.0, sweep: TAU, rgba: rgba(t.fg, 0.85) },
    ]
}

fn to_color(c: [f32; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied((c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8, (c[3] * 255.0) as u8)
}

/// Desenha o orb centrado em `rect`. `inset` reduz o raio.
pub fn paint(painter: &egui::Painter, rect: egui::Rect, phase: f32, t: &Theme, inset: f32) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) / 2.0 - inset;
    if r < 4.0 { return; }
    for s in shapes(r, phase, t) {
        match s {
            OrbShape::Disc { r, rgba } => { painter.circle_filled(c, r, to_color(rgba)); }
            OrbShape::Ring { r, width, a0, sweep, rgba } => {
                let n = ((sweep.min(TAU) / TAU) * 96.0).ceil().max(4.0) as usize;
                let mut pts: Vec<Pos2> = (0..=n).map(|i| {
                    let a = a0 + sweep.min(TAU) * i as f32 / n as f32;
                    Pos2::new(c.x + r * a.cos(), c.y + r * a.sin())
                }).collect();
                let stroke = Stroke::new(width, to_color(rgba));
                if sweep >= TAU - 1e-3 { pts.pop(); painter.add(PathShape::closed_line(pts, stroke)); }
                else {
                    painter.add(PathShape::line(pts.clone(), stroke));
                    // pontas arredondadas
                    for p in [pts[0], pts[pts.len() - 1]] { painter.circle_filled(p, width / 2.0, stroke.color); }
                }
            }
        }
    }
}

/// Cobertura (0..1) de um ponto (dx,dy relativo ao centro) por uma camada.
fn hit(s: &OrbShape, dx: f32, dy: f32) -> bool {
    let d = (dx * dx + dy * dy).sqrt();
    match *s {
        OrbShape::Disc { r, .. } => d <= r,
        OrbShape::Ring { r, width, a0, sweep, .. } => {
            let h = width / 2.0;
            if sweep >= TAU - 1e-3 { return (d - r).abs() <= h; }
            if (d - r).abs() <= h {
                let mut a = dy.atan2(dx) - a0;
                a = a.rem_euclid(TAU);
                if a <= sweep { return true; }
            }
            // pontas arredondadas
            for e in [a0, a0 + sweep] {
                let (ex, ey) = (r * e.cos(), r * e.sin());
                if ((dx - ex).powi(2) + (dy - ey).powi(2)).sqrt() <= h { return true; }
            }
            false
        }
    }
}

fn color_of(s: &OrbShape) -> [f32; 4] { match *s { OrbShape::Disc { rgba, .. } | OrbShape::Ring { rgba, .. } => rgba } }

/// Rasteriza o orb em RGBA (não pré-multiplicado), com supersampling 4x4.
pub fn raster(size: usize, phase: f32, t: &Theme, inset: f32) -> Vec<u8> {
    let r = size as f32 / 2.0 - inset;
    let layers = shapes(r, phase, t);
    let c = size as f32 / 2.0;
    const SS: usize = 4;
    let mut out = vec![0u8; size * size * 4];
    for py in 0..size {
        for px in 0..size {
            let (mut pr, mut pg, mut pb, mut pa) = (0f32, 0f32, 0f32, 0f32); // soma pré-multiplicada
            for sy in 0..SS {
                for sx in 0..SS {
                    let x = px as f32 + (sx as f32 + 0.5) / SS as f32 - c;
                    let y = py as f32 + (sy as f32 + 0.5) / SS as f32 - c;
                    let (mut cr, mut cg, mut cb, mut ca) = (0f32, 0f32, 0f32, 0f32);
                    for l in &layers {
                        if hit(l, x, y) {
                            let [r, g, b, a] = color_of(l);
                            // "over" pré-multiplicado
                            cr = r * a + cr * (1.0 - a);
                            cg = g * a + cg * (1.0 - a);
                            cb = b * a + cb * (1.0 - a);
                            ca = a + ca * (1.0 - a);
                        }
                    }
                    pr += cr; pg += cg; pb += cb; pa += ca;
                }
            }
            let n = (SS * SS) as f32;
            let (pr, pg, pb, pa) = (pr / n, pg / n, pb / n, pa / n);
            let i = (py * size + px) * 4;
            if pa > 0.0 {
                out[i] = ((pr / pa).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                out[i + 1] = ((pg / pa).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                out[i + 2] = ((pb / pa).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                out[i + 3] = (pa.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            }
        }
    }
    out
}

/// PNG RGBA do orb (tema Phosphor) em `size` x `size`.
pub fn png_bytes(size: u32) -> Result<Vec<u8>, String> {
    let t = crate::theme::theme_find("phosphor");
    let data = raster(size as usize, 0.9, t, size as f32 * 0.0625);
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, size, size);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header().map_err(|e| e.to_string())?;
        w.write_image_data(&data).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

/// Grava o ícone do atalho: PNG 128x128 com o orb do Ced no tema Phosphor.
pub fn write_icon(path: &std::path::Path) -> Result<(), String> {
    std::fs::write(path, png_bytes(128)?).map_err(|e| e.to_string())
}

/// Arquivo .ico (Windows) com PNGs embutidos (aceito desde o Vista): 256, 64 e 32 px.
pub fn ico_bytes() -> Result<Vec<u8>, String> {
    let sizes = [256u32, 64, 32];
    let pngs: Vec<Vec<u8>> = sizes.iter().map(|s| png_bytes(*s)).collect::<Result<_, _>>()?;
    let mut out = Vec::new();
    out.extend_from_slice(&[0, 0, 1, 0]);
    out.extend_from_slice(&(sizes.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * sizes.len() as u32;
    for (s, png) in sizes.iter().zip(&pngs) {
        out.push(if *s >= 256 { 0 } else { *s as u8 }); // largura (0 = 256)
        out.push(if *s >= 256 { 0 } else { *s as u8 }); // altura
        out.extend_from_slice(&[0, 0]);                   // paleta, reservado
        out.extend_from_slice(&1u16.to_le_bytes());       // planos
        out.extend_from_slice(&32u16.to_le_bytes());      // bits por pixel
        out.extend_from_slice(&(png.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += png.len() as u32;
    }
    for png in &pngs { out.extend_from_slice(png); }
    Ok(out)
}

pub fn write_ico(path: &std::path::Path) -> Result<(), String> {
    std::fs::write(path, ico_bytes()?).map_err(|e| e.to_string())
}

#[allow(dead_code)]
pub fn accent(t: &Theme) -> Color32 { col(t.accent) }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::theme_find;

    #[test]
    fn layers_scale_with_radius() {
        let t = theme_find("phosphor");
        let big = shapes(56.0, 0.0, t);
        let small = shapes(28.0, 0.0, t);
        assert_eq!(big.len(), 7);
        if let (OrbShape::Ring { width: w1, .. }, OrbShape::Ring { width: w2, .. }) = (big[2], small[2]) {
            assert!((w1 - 3.0).abs() < 1e-4 && (w2 - 1.5).abs() < 1e-4, "no raio 56 as medidas são as originais");
        } else { panic!() }
    }

    #[test]
    fn raster_has_transparent_corners_and_colored_ring() {
        let t = theme_find("phosphor");
        let px = raster(128, 0.9, t, 8.0);
        assert_eq!(px.len(), 128 * 128 * 4);
        assert_eq!(px[3], 0, "canto transparente");
        // meio da borda esquerda do anel (raio 56): algum pixel opaco na linha central
        let row = 64 * 128 * 4;
        let opaque = (0..128).filter(|x| px[row + x * 4 + 3] > 200).count();
        assert!(opaque > 0, "o anel externo aparece");
        // centro do miolo: disco quase transparente (alfa baixo)
        let c = (64 * 128 + 64) * 4 + 3;
        assert!(px[c] < 60);
    }

    #[test]
    fn writes_valid_png() {
        let p = std::env::temp_dir().join(format!("ced-icon-{}.png", std::process::id()));
        write_icon(&p).unwrap();
        let dec = png::Decoder::new(std::fs::File::open(&p).unwrap());
        let mut r = dec.read_info().unwrap();
        let mut buf = vec![0; r.output_buffer_size()];
        let info = r.next_frame(&mut buf).unwrap();
        assert_eq!((info.width, info.height), (128, 128));
        assert_eq!(info.color_type, png::ColorType::Rgba);
        let _ = std::fs::remove_file(&p);
        assert!(write_icon(std::path::Path::new("/nao/existe/x.png")).is_err());
    }

    #[test]
    fn ico_has_valid_directory_and_decodable_pngs() {
        let ico = ico_bytes().unwrap();
        assert_eq!(&ico[..6], &[0, 0, 1, 0, 3, 0], "cabeçalho ICO com 3 imagens");
        let mut seen = Vec::new();
        for i in 0..3 {
            let e = &ico[6 + i * 16..6 + (i + 1) * 16];
            let size = u32::from_le_bytes(e[8..12].try_into().unwrap()) as usize;
            let off = u32::from_le_bytes(e[12..16].try_into().unwrap()) as usize;
            let dec = png::Decoder::new(&ico[off..off + size]);
            let mut r = dec.read_info().unwrap();
            let mut buf = vec![0; r.output_buffer_size()];
            let info = r.next_frame(&mut buf).unwrap();
            assert_eq!(info.width, info.height);
            let declared = if e[0] == 0 { 256 } else { e[0] as u32 };
            assert_eq!(info.width, declared, "a largura do diretório bate com o PNG");
            seen.push(info.width);
        }
        assert_eq!(seen, vec![256, 64, 32]);
    }

    #[test]
    fn arc_hit_testing() {
        let ring = OrbShape::Ring { r: 10.0, width: 2.0, a0: 0.0, sweep: PI, rgba: [1.0; 4] };
        assert!(hit(&ring, 10.0, 1.0), "dentro do arco (metade de baixo, y para baixo)");
        assert!(!hit(&ring, -10.0, -3.0), "fora do arco");
        assert!(!hit(&ring, 0.0, 0.0));
    }
}
