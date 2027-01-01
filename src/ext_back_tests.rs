use super::*;
use eframe::egui::{Event, PointerButton, Pos2};

fn git(d: &std::path::Path, args: &[&str]) { assert!(std::process::Command::new("git").arg("-C").arg(d).args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"]).args(args).output().unwrap().status.success()); }

fn frame(a: &mut App, events: Vec<Event>) {
    let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1200.0, 800.0))), events, ..Default::default() };
    let ctx = a.ctx.clone();
    let _ = ctx.run(raw, |ctx| eframe::App::update(a, ctx, &mut eframe::Frame::_new_kittest()));
}

fn esc(a: &mut App) { for pressed in [true, false] { frame(a, vec![Event::Key { key: Key::Escape, physical_key: None, pressed, repeat: false, modifiers: Default::default() }]); } }

/// Clica onde fica o X da janela do painel.
fn click_x(a: &mut App) {
    let r = a.ctx.memory(|m| m.area_rect(egui::Id::new(("ext-window", KEY)))).unwrap();
    let pos = r.right_top() + Vec2::new(-17.0, 17.0);
    frame(a, vec![Event::PointerMoved(pos)]);
    for pressed in [true, false] { frame(a, vec![Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() }]); }
}

const KEY: &str = "git/main";

#[test]
fn the_comparison_has_no_x_and_goes_back_to_the_list() {
    let d = std::env::temp_dir().join(format!("ced-back-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("proj")).unwrap();
    let proj = d.join("proj");
    git(&proj, &["init", "-q"]);
    std::fs::write(proj.join("a.txt"), "um\n").unwrap();
    git(&proj, &["add", "."]);
    git(&proj, &["commit", "-qm", "x"]);
    std::fs::write(proj.join("a.txt"), "dois\n").unwrap();
    let mut a = App::new(egui::Context::default(), crate::settings::Settings::load(&d.join("settings.ini")));
    a.load_extensions();
    a.root = Some(proj.to_string_lossy().into_owned());
    a.ext_root_changed();
    a.ext_open(KEY);
    let compare = |a: &mut App| {
        let end = Instant::now() + Duration::from_secs(60);
        let mut ask = Instant::now();
        while a.ext_back(KEY).is_none() {
            assert!(Instant::now() < end, "a comparação não abriu");
            // cada pedido recomeça a leitura: repetir sem pausa a atrasaria
            if Instant::now() >= ask {
                a.ext.host.event(KEY, "compare", &serde_json::json!({"path": "a.txt", "side": "changes"}), &HashMap::new());
                ask = Instant::now() + Duration::from_secs(2);
            }
            a.ext_pump();
            frame(a, vec![]);
            std::thread::sleep(Duration::from_millis(30));
        }
        for _ in 0..3 { frame(a, vec![]); }
    };
    let open = |a: &App| matches!(a.modal, Some(Modal::Ext(_)));

    compare(&mut a);
    click_x(&mut a);
    assert!(open(&a) && a.ext_back(KEY).is_some(), "não há X na comparação");
    esc(&mut a);
    assert!(open(&a) && a.ext_back(KEY).is_none(), "o Esc volta para a lista");
    frame(&mut a, vec![]);
    click_x(&mut a);
    assert!(!open(&a), "na lista o X continua");
    let _ = std::fs::remove_dir_all(&d);
}
