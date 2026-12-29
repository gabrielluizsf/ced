use super::index::Index;
use super::page::{read, sniff};
use super::select::{text, Spot};
use super::view::{BigView, Look};
use super::{scrollbar, MAX_ROW, STEP};
use crate::encoding::Kind;
use crate::highlight::Highlighter;
use crate::theme::theme_find;
use eframe::egui;
use std::time::{Duration, Instant};

struct Tmp(String);
impl Tmp {
    fn new(name: &str, data: &[u8]) -> Tmp {
        let p = std::env::temp_dir().join(format!("ced-big-{}-{name}", std::process::id()));
        std::fs::write(&p, data).unwrap();
        Tmp(p.to_string_lossy().into_owned())
    }
}
impl Drop for Tmp { fn drop(&mut self) { let _ = std::fs::remove_file(&self.0); } }

fn indexed(path: &str, before: Option<&Index>) -> Index {
    let i = Index::start(path, before, || {});
    let t0 = Instant::now();
    while !i.table().done { assert!(t0.elapsed() < Duration::from_secs(60)); std::thread::sleep(Duration::from_millis(1)); }
    assert_eq!(i.table().error, None);
    i
}

/// Todas as fileiras, página por página: (texto, linha).
fn all(path: &str, i: &Index) -> Vec<(String, Option<u64>)> {
    let n = i.table().points.len();
    (0..n).flat_map(|p| { let (a, b) = i.page(p).unwrap(); read(path, Kind::Utf8, a, b).unwrap() }).map(|r| (r.text, r.line)).collect()
}

fn check(name: &str, body: &str) {
    let f = Tmp::new(name, body.as_bytes());
    let i = indexed(&f.0, None);
    let rows = all(&f.0, &i);
    assert_eq!(rows.len() as u64, i.table().rows, "{name}: fileiras");
    // juntar os pedaços devolve as mesmas linhas que o editor mostraria
    let mut lines: Vec<String> = vec![];
    for (t, l) in rows {
        match l { Some(l) => { assert_eq!(l as usize, lines.len(), "{name}"); lines.push(t); } None => lines.last_mut().unwrap().push_str(&t) }
    }
    let want: Vec<&str> = body.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).collect();
    assert!(lines == want, "{name}: {} linhas, esperava {}", lines.len(), want.len());
    assert_eq!(i.table().lines as usize, want.len(), "{name}");
}

#[test]
fn pages_give_back_the_whole_file() {
    check("vazio", "");
    check("uma", "só isto");
    check("fim", "a\nb\n");
    check("crlf", "a\r\nb\r\n\r\nc");
    check("muitas", &(0..STEP * 3 + 7).map(|i| format!("linha {i} ação\n")).collect::<String>());
    // o fim do arquivo exatamente na virada da página
    check("virada", &"x\n".repeat(STEP * 2));
    check("virada-sem-fim", &format!("{}x", "x\n".repeat(STEP * 2 - 1)));
    // linhas maiores que uma fileira, com caracteres de vários bytes atravessando o corte
    for pad in 0..4 { check("longa", &format!("{}{}\nfim", "a".repeat(pad), "é😀ção".repeat(MAX_ROW))); }
    // uma linha só ocupando mais de uma página e passando do pedaço de leitura
    check("enorme", &"0123456789abcde ".repeat(STEP * MAX_ROW / 16 + 5000));
    check("exata", &format!("{}\n{}\nz", "a".repeat(MAX_ROW), "b".repeat(MAX_ROW - 1)));
}

#[test]
fn a_file_that_grew_continues_from_the_end() {
    let part = (0..STEP * 2 + 10).map(|i| format!("{i}\n")).collect::<String>();
    let f = Tmp::new("log", part.as_bytes());
    let old = indexed(&f.0, None);
    let more = format!("{part}meio{}", "novo\n".repeat(STEP * 2));
    std::fs::write(&f.0, &more).unwrap();
    let (new, clean) = (indexed(&f.0, Some(&old)), indexed(&f.0, None));
    let (a, b) = (new.table(), clean.table());
    assert_eq!((&a.points, a.rows, a.lines), (&b.points, b.rows, b.lines));
}

#[test]
fn encodings_are_guessed_from_the_start() {
    assert_eq!(sniff("ação".as_bytes(), true), Some(Kind::Utf8));
    assert_eq!(sniff(&"ação".as_bytes()[..3], false), Some(Kind::Utf8), "começo cortado no meio de um caractere");
    let latin: Vec<u8> = "A configuração não está disponível; verifique a instalação.\n".chars().map(|c| c as u8).collect();
    assert!(matches!(sniff(&latin, true), Some(Kind::Legacy(_))));
    assert_eq!(sniff(&[0xff, 0xfe, b'a', 0, b'\n', 0], true), None, "UTF-16 não se divide em bytes de \\n");
    let f = Tmp::new("latin", &latin);
    let i = indexed(&f.0, None);
    let (a, b) = i.page(0).unwrap();
    assert!(read(&f.0, sniff(&latin, true).unwrap(), a, b).unwrap()[0].text.starts_with("A configuração não"));
}

#[test]
fn copies_across_pages_and_stops_at_the_limit() {
    let body: String = (0..STEP * 2 + 5).map(|i| format!("ação {i}\n")).collect();
    let f = Tmp::new("copia", body.as_bytes());
    let i = indexed(&f.0, None);
    let get = |a, b, max| text(&f.0, Kind::Utf8, &i, a, b, max).unwrap();
    let s = |row: usize, col| Spot { row: row as u64, col };
    assert_eq!(get(s(1, 2), s(1, 4), 99), ("ão".to_string(), false));
    assert_eq!(get(s(STEP, 4), s(STEP - 1, 1), 99), (format!("ção {}\nação", STEP - 1), false), "de trás para a frente e na virada da página");
    assert!(get(s(0, 0), s(STEP * 2 + 5, usize::MAX), 1 << 20) == (body.clone(), false));
    let (cut, yes) = get(s(0, 0), s(STEP * 2 + 5, usize::MAX), 100);
    assert!(yes && cut.len() <= 100 && body.starts_with(&cut));
    // uma linha dividida em fileiras é copiada sem quebra
    let long = "é".repeat(MAX_ROW);
    let g = Tmp::new("copia-longa", long.as_bytes());
    let i = indexed(&g.0, None);
    assert!(text(&g.0, Kind::Utf8, &i, s(0, 0), s(9, usize::MAX), 1 << 20).unwrap().0 == long);
}

#[test]
fn a_shrunken_or_missing_file_is_an_error_not_a_crash() {
    let f = Tmp::new("some", "a\n".repeat(STEP * 2).as_bytes());
    let i = indexed(&f.0, None);
    let (a, b) = i.page(1).unwrap();
    std::fs::write(&f.0, "x").unwrap();
    assert!(read(&f.0, Kind::Utf8, a, b).unwrap().is_empty());
    std::fs::remove_file(&f.0).unwrap();
    assert!(read(&f.0, Kind::Utf8, a, b).is_err());
    let gone = Index::start(&f.0, None, || {});
    let t0 = Instant::now();
    while !gone.table().done { assert!(t0.elapsed() < Duration::from_secs(10)); }
    assert!(gone.table().error.is_some());
}

#[test]
fn the_handle_reaches_both_ends() {
    let total = 40_000_000.0;
    let (h, y) = scrollbar::handle(600.0, 0.0, 40.0, total);
    assert_eq!((h, y), (28.0, 0.0));
    let (h, y) = scrollbar::handle(600.0, total - 40.0, 40.0, total);
    assert_eq!(h + y, 600.0);
    assert_eq!(scrollbar::handle(600.0, 0.0, 40.0, 20.0), (600.0, 0.0));
}

fn frame(ctx: &egui::Context, v: &mut BigView, hl: &Highlighter, events: Vec<egui::Event>) -> egui::FullOutput {
    let input = egui::RawInput { events, screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 600.0))), ..Default::default() };
    ctx.run(input, |ctx| { egui::CentralPanel::default().show(ctx, |ui| { v.show(ui, &Look { theme: theme_find("ice"), hl, size: 13.0, keys: true }); }); })
}

fn settle(ctx: &egui::Context, v: &mut BigView, hl: &Highlighter) {
    let t0 = Instant::now();
    loop { frame(ctx, v, hl, vec![]); if v.ready() { return; } assert!(t0.elapsed() < Duration::from_secs(120)); std::thread::sleep(Duration::from_millis(3)); }
}

fn drawn(o: &egui::FullOutput) -> Vec<String> {
    o.shapes.iter().filter_map(|s| match &s.shape { egui::Shape::Text(t) => Some(t.galley.text().to_string()), _ => None }).collect()
}

fn press(key: egui::Key, ctrl: bool) -> egui::Event {
    egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: if ctrl { egui::Modifiers::COMMAND } else { Default::default() } }
}

#[test]
fn shows_only_what_fits_and_goes_anywhere() {
    let n = STEP * 5;
    let f = Tmp::new("tela.rs", (0..n).map(|i| format!("let v{i} = \"texto\"; // nota\n")).collect::<String>().as_bytes());
    let (ctx, hl) = (egui::Context::default(), Highlighter::new());
    let mut v = BigView::open(&f.0, &ctx).unwrap();
    settle(&ctx, &mut v, &hl);
    let o = frame(&ctx, &mut v, &hl, vec![]);
    let t = drawn(&o);
    assert!(t.iter().any(|s| s.starts_with("let v0 ")) && t.len() < 150, "{} textos desenhados", t.len());
    let row = o.shapes.iter().find_map(|s| match &s.shape { egui::Shape::Text(t) if t.galley.text().starts_with("let v0 ") => Some(t.galley.job.sections.len()), _ => None });
    assert!(row.unwrap() >= 4, "a linha tem cores: {row:?}");
    // fim do arquivo
    frame(&ctx, &mut v, &hl, vec![press(egui::Key::End, true)]);
    settle(&ctx, &mut v, &hl);
    assert!(drawn(&frame(&ctx, &mut v, &hl, vec![])).iter().any(|s| s.starts_with(&format!("let v{} ", n - 1))));
    // ir para uma linha
    v.goto(STEP * 2 + 3, 4);
    settle(&ctx, &mut v, &hl);
    assert!(drawn(&frame(&ctx, &mut v, &hl, vec![])).iter().any(|s| s.starts_with(&format!("let v{} ", STEP * 2 + 3))));
    assert_eq!(v.cursor(), (STEP * 2 + 3, 4));
    // selecionar tudo e copiar
    let o = frame(&ctx, &mut v, &hl, vec![press(egui::Key::A, true), egui::Event::Copy]);
    let copied = o.platform_output.commands.iter().find_map(|c| match c { egui::OutputCommand::CopyText(s) => Some(s.clone()), _ => None }).unwrap();
    assert!(copied == std::fs::read_to_string(&f.0).unwrap());
}

/// As cores de uma página são as mesmas que o editor comum dá ao mesmo trecho.
#[test]
fn colors_match_the_editor() {
    use super::page::{Job, Order, Part};
    let body: String = (0..STEP + 300).map(|i| match i % 7 { 0 => "/* abre\n".into(), 1 => "fecha */ let a = 1;\n".into(), 2 => "let s = \"ação\n".into(), 3 => "fim\";\n".into(), n => format!("fn f{i}(x: u8) -> u8 {{ x + {n} }} // nota\n") }).collect();
    let f = Tmp::new("cores.rs", body.as_bytes());
    let (hl, i, theme) = (Highlighter::new(), indexed(&f.0, None), theme_find("ice"));
    let (mut st, cx) = (hl.colorer(&f.0, theme).unwrap(), hl.context(theme));
    let want: Vec<_> = body.lines().map(|l| { let mut out = vec![]; assert!(st.line(&cx, &format!("{l}\n"), 0, &mut out, &|| false)); out }).collect();
    for n in 0..2 {
        let (start, end) = i.page(n).unwrap();
        let before = (n > 0).then(|| i.page(n - 1).unwrap().0);
        let job = Job::start(&hl, Order { path: f.0.clone(), kind: Kind::Utf8, start, end, before, theme }, || {});
        let mut got = vec![];
        for part in job.rx.iter() { if let Part::Colors(at, c) = part { assert_eq!(at, got.len()); got.extend(c); } }
        let from = n * STEP;
        let to = (from + STEP).min(want.len());
        assert!(got[..to - from] == want[from..to], "página {n}");
    }
}

#[test]
fn a_growing_log_shows_the_new_lines() {
    let lines = |a: usize, b: usize| (a..b).map(|i| format!("evento {i}\n")).collect::<String>();
    let f = Tmp::new("cresce.log", lines(0, STEP + 5).as_bytes());
    let (ctx, hl) = (egui::Context::default(), Highlighter::new());
    let mut v = BigView::open(&f.0, &ctx).unwrap();
    settle(&ctx, &mut v, &hl);
    for n in [STEP + 9, STEP * 3, STEP * 3 + 2] {
        frame(&ctx, &mut v, &hl, vec![press(egui::Key::End, true)]);
        settle(&ctx, &mut v, &hl);
        std::fs::write(&f.0, lines(0, n)).unwrap();
        v.reload(&ctx);
        // dá tempo de o índice novo passar na frente
        std::thread::sleep(Duration::from_millis(30));
        settle(&ctx, &mut v, &hl);
        frame(&ctx, &mut v, &hl, vec![press(egui::Key::End, true)]);
        settle(&ctx, &mut v, &hl);
        assert!(drawn(&frame(&ctx, &mut v, &hl, vec![])).contains(&format!("evento {}", n - 1)), "{n}");
    }
    // trocado por outro menor
    std::fs::write(&f.0, "outro\n").unwrap();
    v.reload(&ctx);
    settle(&ctx, &mut v, &hl);
    let t = drawn(&frame(&ctx, &mut v, &hl, vec![]));
    assert!(t.contains(&"outro".to_string()) && !t.iter().any(|s| s.starts_with("evento")));
}

#[test]
fn opening_and_saving_never_touches_the_file() {
    let body = format!("{}fim", "uma linha qualquer\n".repeat((9 << 20) / 19));
    let f = Tmp::new("grande.md", body.as_bytes());
    let ctx = egui::Context::default();
    let ini = std::env::temp_dir().join(format!("ced-big-{}.ini", std::process::id()));
    let mut app = crate::app::App::new(ctx, crate::settings::Settings::load(&ini));
    let i = app.open_doc(&f.0).expect("abre direto, sem perguntar");
    assert!(app.modal.is_none() && app.docs[i].huge.is_some() && app.docs[i].text.is_empty());
    app.docs[i].touch();
    app.docs[i].save_with(true).unwrap();
    app.run_command("save");
    app.run_command("md_preview");
    app.close_doc(i, true);
    assert!(std::fs::read_to_string(&f.0).unwrap() == body, "o arquivo mudou");
    // UTF-16 não dá para ler em pedaços: continua perguntando antes de carregar tudo
    let wide: Vec<u8> = [0xff, 0xfe].into_iter().chain("linha\n".repeat(800_000).encode_utf16().flat_map(u16::to_le_bytes)).collect();
    let g = Tmp::new("wide.txt", &wide);
    assert!(app.open_doc(&g.0).is_none() && app.modal.is_some());
}

/// Medição: CED_BIG=arquivo cargo test big::tests::bench -- --ignored --nocapture
#[test]
#[ignore = "medição com um arquivo de CED_BIG"]
fn bench() {
    let path = std::env::var("CED_BIG").unwrap();
    let rss = || std::fs::read_to_string("/proc/self/statm").map_or(0, |s| s.split(' ').nth(1).unwrap().parse::<usize>().unwrap() * 4096 >> 20);
    let (ctx, hl, before) = (egui::Context::default(), Highlighter::new(), rss());
    frame(&ctx, &mut BigView::open(&path, &ctx).unwrap(), &hl, vec![]);
    let t0 = Instant::now();
    let mut v = BigView::open(&path, &ctx).unwrap();
    while !drawn(&frame(&ctx, &mut v, &hl, vec![])).iter().any(|s| s.contains("nota")) { std::thread::sleep(Duration::from_millis(1)); }
    let first = t0.elapsed();
    settle(&ctx, &mut v, &hl);
    println!("texto na tela em {first:?}; arquivo inteiro percorrido em {:?}", t0.elapsed());
    let t0 = Instant::now();
    frame(&ctx, &mut v, &hl, vec![press(egui::Key::End, true)]);
    settle(&ctx, &mut v, &hl);
    println!("fim do arquivo, com cores, em {:?}", t0.elapsed());
    let t0 = Instant::now();
    for _ in 0..100 { frame(&ctx, &mut v, &hl, vec![press(egui::Key::PageUp, false)]); }
    println!("cada quadro rolando: {:?}; memória a mais: {} MB", t0.elapsed() / 100, rss() - before);
}
