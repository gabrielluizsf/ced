//! Nó `machine`: uso e temperatura da CPU e memória livre. O Ced lê e desenha sozinho:
//! a extensão não recebe os números nem precisa rodar de novo para eles andarem.

use super::render::{chip_paint, chip_width};
use crate::i18n::tr_args;
use crate::machine::{self, Reading};
use crate::theme::Theme;
use eframe::egui::{Sense, Ui, Vec2};
use serde_json::{json, Value};

const GB: f64 = 1024.0 * 1024.0 * 1024.0;
const GAP: f32 = 6.0;

fn level(value: f32, warn: f32, err: f32) -> &'static str { if value >= err { "err" } else if value >= warn { "warn" } else { "accent2" } }

/// Cada etiqueta com o texto mais largo que ela pode ter: a largura não pula quando o número muda.
fn chips(r: Reading) -> Vec<(Value, Value)> {
    let chip = |text: String, icon: &str, color: &str| json!({ "text": text, "icon": icon, "color": color });
    let mut v = Vec::new();
    if let Some(c) = r.cpu { v.push((chip(format!("CPU {c:.0}%"), "cpu", level(c, 75.0, 92.0)), chip("CPU 100%".into(), "cpu", ""))); }
    if let Some(d) = r.temp { v.push((chip(format!("{d:.0}°C"), "thermometer", level(d, 75.0, 88.0)), chip("100°C".into(), "thermometer", ""))); }
    if let Some((free, total)) = r.memory {
        let text = |n: String| tr_args("RAM {n} GB free", &[("n", &n)]);
        let used = 100.0 - free as f32 * 100.0 / total.max(1) as f32;
        let n = |b: u64| format!("{:.1}", b as f64 / GB);
        v.push((chip(text(n(free)), "memory", level(used, 80.0, 90.0)), chip(text(n(total)), "memory", "")));
    }
    v
}

pub fn show(ui: &mut Ui, t: &Theme) {
    let r = machine::now();
    ui.ctx().request_repaint_after(if r.cpu.is_none() { machine::FIRST } else { machine::EVERY });
    let chips = chips(r);
    let widths: Vec<f32> = chips.iter().map(|(_, widest)| chip_width(ui, widest)).collect();
    let total = widths.iter().sum::<f32>() + GAP * chips.len().saturating_sub(1) as f32;
    // numa janela estreita cede o lugar ao resto
    if chips.is_empty() || total > ui.available_width() { return; }
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(total, 20.0), Sense::hover());
    let mut x = rect.left();
    for ((c, _), w) in chips.iter().zip(&widths) {
        chip_paint(ui, eframe::egui::Rect::from_min_size(eframe::egui::pos2(x, rect.top()), Vec2::new(*w, 20.0)), c, t);
        x += w + GAP;
    }
    if let Some((_, all)) = r.memory { resp.on_hover_text(tr_args("CPU usage, CPU temperature and free memory (out of {n} GB)", &[("n", &format!("{:.1}", all as f64 / GB))])); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_warn_and_missing_values_disappear() {
        let v = chips(Reading { cpu: Some(95.4), temp: Some(64.0), memory: Some((GB as u64 * 3 / 2, GB as u64 * 16)) });
        let seen: Vec<(&str, &str)> = v.iter().map(|(c, _)| (c["text"].as_str().unwrap(), c["color"].as_str().unwrap())).collect();
        assert_eq!(seen, [("CPU 95%", "err"), ("64°C", "accent2"), ("RAM 1.5 GB free", "err")]);
        assert!(chips(Reading::default()).is_empty());
    }
}
