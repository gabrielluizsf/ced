//! Medições (não rodam por padrão): cargo test --release edit::tests::bench -- --ignored --nocapture
use super::rig::*;
use eframe::egui::{Key, Modifiers};
use std::time::Instant;

fn rss() -> usize { std::fs::read_to_string("/proc/self/statm").map_or(0, |s| s.split(' ').nth(1).unwrap().parse::<usize>().unwrap() * 4096 >> 20) }

/// CED_MB: tamanho do arquivo.
#[test]
#[ignore = "medição"]
fn editing_a_big_file() {
    let mb: usize = std::env::var("CED_MB").ok().and_then(|v| v.parse().ok()).unwrap_or(32);
    let line = "    let valor = funcao(a, b); // nota de exemplo\n";
    let start = rss();
    let mut s = Solo::new(&line.repeat((mb << 20) / line.len()));
    println!("{mb} MB, memória: {} MB com o texto aberto", rss() - start);
    let t0 = Instant::now();
    while s.busy() { s.frame(vec![]); std::thread::sleep(std::time::Duration::from_millis(5)); }
    println!("tela colorida em {:?}, memória: {} MB", t0.elapsed(), rss() - start);
    let t0 = Instant::now();
    s.frame(vec![key(Key::End, CTRL)]);
    s.frame(vec![]);
    while s.busy() { s.frame(vec![]); std::thread::sleep(std::time::Duration::from_millis(5)); }
    println!("salto ao fim, colorido em {:?}", t0.elapsed());
    s.frame(vec![key(Key::Home, CTRL)]);
    let mut time = |what: &str, k: &mut dyn FnMut(usize) -> eframe::egui::Event| {
        let mut worst = std::time::Duration::ZERO;
        let t0 = Instant::now();
        for i in 0..60 { let t = Instant::now(); s.frame(vec![k(i)]); worst = worst.max(t.elapsed()); }
        println!("{what}: {:?} por tecla, pior {worst:?}", t0.elapsed() / 60);
    };
    time("parado", &mut |_| eframe::egui::Event::PointerGone);
    time("escrever no começo", &mut |_| text("x"));
    time("página abaixo", &mut |_| key(Key::PageDown, Modifiers::NONE));
    time("escrever", &mut |_| text("y"));
    time("nova linha", &mut |_| key(Key::Enter, Modifiers::NONE));
    time("desfazer", &mut |_| key(Key::Z, CTRL));
    println!("memória no fim: {} MB", rss() - start);
}
