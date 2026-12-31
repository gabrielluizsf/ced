//! Decide quem desenha: a placa de vídeo ou o processador.
use crate::settings::Settings;

pub const FLAG: &str = "--software";

/// O que a última abertura deixou escrito em `graphics`, ao lado das configurações.
#[derive(Clone, Debug, PartialEq)]
pub enum Past { Fine, Trying(u32), Bad(String) }

impl Past {
    pub fn read(text: &str) -> Past {
        let (word, rest) = text.trim().split_once(' ').unwrap_or((text.trim(), ""));
        match word { "bad" => Past::Bad(rest.into()), "trying" => rest.parse().map_or(Past::Fine, Past::Trying), _ => Past::Fine }
    }
    pub fn text(&self) -> String { match self { Past::Fine => "fine".into(), Past::Trying(pid) => format!("trying {pid}"), Past::Bad(v) => format!("bad {v}") } }
}

/// `alive`: se o processo que ficou tentando ainda está aberto (outra janela do Ced abrindo agora).
/// Uma versão nova do Ced tenta a placa outra vez: o defeito pode ter sido corrigido, ou a placa trocada.
pub fn software(asked: bool, setting: bool, past: &Past, version: &str, alive: impl Fn(u32) -> bool) -> bool {
    asked || setting || match past { Past::Fine => false, Past::Trying(pid) => !alive(*pid), Past::Bad(v) => v == version }
}

/// Programas que imitam uma placa de vídeo no processador: o desenho do próprio Ced é mais leve.
pub fn imitation(renderer: &str) -> bool {
    let r = renderer.to_lowercase();
    ["llvmpipe", "softpipe", "swrast", "software rasterizer", "swiftshader", "gdi generic", "microsoft basic render"].iter().any(|n| r.contains(n))
}

fn file() -> std::path::PathBuf { std::path::Path::new(&crate::settings::default_file()).with_file_name("graphics") }

pub fn past() -> Past { std::fs::read_to_string(file()).map_or(Past::Fine, |t| Past::read(&t)) }

pub fn remember(p: &Past) {
    let f = file();
    if let Some(d) = f.parent() { let _ = std::fs::create_dir_all(d); }
    let _ = std::fs::write(f, p.text());
}

pub fn at_start(asked: bool, s: &Settings) -> bool {
    let (past, version) = (past(), env!("CARGO_PKG_VERSION"));
    let soft = software(asked, s.software, &past, version, alive);
    // a abertura anterior caiu sem avisar: fica escrito, para aparecer nos Ajustes e a próxima versão tentar de novo
    if soft && !asked && !s.software && matches!(past, Past::Trying(_)) { remember(&Past::Bad(version.into())); }
    soft
}

/// Ainda abrindo: o aviso é recente e o processo existe.
fn alive(pid: u32) -> bool {
    let recent = std::fs::metadata(file()).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_none_or(|e| e.as_secs() < 30);
    recent && crate::agents::files::alive(pid as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_graphics_card_is_used_until_it_fails() {
        let go = |p: Past| software(false, false, &p, "0.2.0", |pid| pid == 7);
        assert!(!go(Past::Fine) && !go(Past::Trying(7)), "outra janela abrindo não é defeito");
        assert!(go(Past::Trying(8)), "a última abertura morreu antes de mostrar a tela");
        assert!(go(Past::Bad("0.2.0".into())) && !go(Past::Bad("0.1.0".into())));
        assert!(software(true, false, &Past::Fine, "0.2.0", |_| true) && software(false, true, &Past::Fine, "0.2.0", |_| true));
    }

    #[test]
    fn the_file_keeps_what_happened() {
        for p in [Past::Fine, Past::Trying(42), Past::Bad("0.2.0".into())] { assert_eq!(Past::read(&p.text()), p); }
        for t in ["", "trying", "trying x", "lixo"] { assert_eq!(Past::read(t), Past::Fine, "{t}"); }
    }

    #[test]
    fn imitations_of_a_card_are_known() {
        for r in ["llvmpipe (LLVM 15.0.7, 256 bits)", "GDI Generic", "Microsoft Basic Render Driver", "Google SwiftShader"] { assert!(imitation(r), "{r}"); }
        for r in ["Mesa Intel(R) HD Graphics 520 (SKL GT2)", "Mesa DRI Intel(R) G41", "NVIDIA GeForce GT 710/PCIe/SSE2", "AMD Radeon HD 6310"] { assert!(!imitation(r), "{r}"); }
    }
}
