use super::*;
use crate::suites::Suite;
use eframe::egui;
use std::time::{Duration, Instant};

/// Programas que demoram, e como aparecem na lista do que está rodando.
fn long(n: u32) -> (String, String) { if cfg!(windows) { (format!("ping -n {n} 127.0.0.1"), format!("-n {n}")) } else { (format!("sleep {n}"), format!("sleep {n}")) } }

fn app(name: &str) -> (App, String) {
    let d = std::env::temp_dir().join(format!("ced-pick-term-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let mut a = App::new(egui::Context::default(), crate::settings::Settings::load(&d.join("settings.ini")));
    let d = crate::settings::canonical(&d.to_string_lossy());
    a.root = Some(d.clone());
    a.ensure_panes();
    (a, d)
}

fn has(a: &App, id: i32, mark: &str) -> bool { a.panes[&id].jobs().iter().any(|j| j.contains(mark)) }

fn wait(a: &mut App, what: &str, done: impl Fn(&App) -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !done(a) {
        assert!(Instant::now() < end, "{what}");
        let pal = a.pal.clone();
        for p in a.panes.values_mut() { p.poll(&pal); }
        std::thread::sleep(Duration::from_millis(30));
    }
}

/// O que o dono abriu num terminal (o Claude, por exemplo) recebia Ctrl+C e o comando de teste.
#[test]
#[cfg(any(target_os = "linux", windows))]
fn tests_and_run_never_use_the_terminal_where_the_owner_works() {
    let (mut a, d) = app("busy");
    let (owner, agent) = (a.active_term, long(301));
    let wake = a.wake.clone();
    a.panes.get_mut(&owner).unwrap().exec(&agent.0, &d, wake).unwrap();
    wait(&mut a, "o programa do dono não começou", |a| has(a, owner, &agent.1));

    let (one, two) = (long(302), long(303));
    let suites = [Suite { lang: "Rust", dir: d.clone(), cmd: one.0.clone() }, Suite { lang: "Go", dir: d.clone(), cmd: two.0.clone() }];
    a.run_suites(&d, &suites);
    assert_eq!(a.layout.count(), 3, "um terminal para cada suíte, além do que já estava em uso");
    let ids = a.layout.leaves();
    wait(&mut a, "os testes não começaram", |a| has(a, ids[1], &one.1) && has(a, ids[2], &two.1));
    assert!(has(&a, owner, &agent.1) && a.panes[&owner].label.is_empty());
    let text = a.panes[&owner].text(200);
    assert!(!text.contains(&one.0) && !text.contains(&two.0), "{text}");

    // de novo: recomeça nos mesmos lugares, sem abrir mais terminais
    a.run_suites(&d, &suites);
    assert_eq!((a.layout.count(), a.panes[&ids[1]].label.as_str(), a.panes[&ids[2]].label.as_str()), (3, "Rust", "Go"));
    wait(&mut a, "os testes não recomeçaram", |a| [(ids[1], &one.1), (ids[2], &two.1)].iter().all(|(id, mark)| !a.panes[id].has_pending() && has(a, *id, mark)));

    // o dono digitou num deles: passa a ser dele
    a.panes.get_mut(&ids[1]).unwrap().ours = false;
    a.term_exec(&long(304).0);
    wait(&mut a, "o programa não começou", |a| has(a, ids[2], &long(304).1));
    assert!(has(&a, owner, &agent.1) && has(&a, ids[1], &one.1));
    let _ = std::fs::remove_dir_all(&d);
}

/// Clicar de novo assim que o programa do primeiro clique abre: a interrupção podia se perder, e o comando novo ficava atrás dele.
#[test]
#[cfg(any(target_os = "linux", windows))]
fn a_second_click_right_after_the_first_still_runs() {
    let (mut a, d) = app("twice");
    let id = a.active_term;
    let run = |a: &mut App, n: u32| { let wake = a.wake.clone(); a.panes.get_mut(&id).unwrap().exec(&long(n).0, &d, wake).unwrap(); };
    run(&mut a, 311);
    for n in 312..315 {
        wait(&mut a, "o programa não abriu", |a| !a.panes[&id].has_pending() && has(a, id, &long(n - 1).1));
        run(&mut a, n);
    }
    wait(&mut a, "o último clique não valeu", |a| has(a, id, &long(314).1));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn typing_makes_a_terminal_the_owners() {
    let (mut p, typed) = Pane::paper(b"");
    (p.ours, p.want_focus) = (true, true);
    let ctx = egui::Context::default();
    let pal = crate::terminal::Palette::from_theme(crate::theme::theme_find("phosphor"));
    for events in [vec![], vec![egui::Event::Text("a".into())]] {
        assert!(p.ours);
        let _ = ctx.run(egui::RawInput { events, focused: true, ..Default::default() }, |ctx| { egui::CentralPanel::default().show(ctx, |ui| { p.ui(ui, &pal, 13.0); }); });
    }
    assert_eq!(typed.try_recv().unwrap(), b"a");
    assert!(!p.ours);
}
