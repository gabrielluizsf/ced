//! O número sobre o botão do Git acompanha o repositório com o painel fechado, também num commit feito por fora.

use super::host_tests::{git, repo, Driver};
use std::time::Duration;

fn badge(g: &Driver) -> String { g.host.panels().into_iter().find(|p| p.key == "git/main").unwrap().badge }

#[test]
fn the_badge_follows_the_repository_with_the_panel_closed() {
    let d = repo("git-badge");
    let mut g = Driver::new(d.to_str().unwrap(), "git/main");
    g.wait(Duration::ZERO);
    assert_eq!(badge(&g), "");

    // um arquivo mudou: o aviso do disco basta
    std::fs::write(d.join("b.txt"), "dois\n").unwrap();
    std::fs::write(d.join("a.txt"), "mudou\n").unwrap();
    g.tick();
    assert_eq!(badge(&g), "2");

    // um renomeado conta uma vez só
    git(&d, &["checkout", "-q", "--", "a.txt"]);
    git(&d, &["mv", "a.txt", "c.txt"]);
    g.tick();
    assert_eq!(badge(&g), "2");

    // commit feito num terminal: só o .git muda e ninguém avisa; é o relógio que percebe
    git(&d, &["add", "-A"]);
    git(&d, &["commit", "-q", "-m", "por fora"]);
    assert!(g.host.background_due().unwrap() > Duration::ZERO, "não roda o git a cada quadro");
    g.wait(Duration::from_millis(100));
    assert_eq!(badge(&g), "2", "ainda não é hora");
    g.wait(Duration::from_secs(4));
    assert_eq!(badge(&g), "");

    // aberto, quem conta é o painel; fechado, volta ao relógio
    g.open();
    assert!(g.host.background_due().is_none());
    g.host.close_panel();
    std::fs::write(d.join("d.txt"), "x\n").unwrap();
    g.wait(Duration::from_secs(4));
    assert_eq!(badge(&g), "1");
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn counting_never_takes_the_lock_of_the_repository() {
    let d = repo("git-badge-lock");
    let mut g = Driver::new(d.to_str().unwrap(), "git/main");
    g.wait(Duration::from_secs(4));
    let ran = g.ran();
    assert!(ran.iter().any(|e| e.contains("--no-optional-locks status")), "{ran:?}");
    std::fs::remove_dir_all(d).unwrap();
}
