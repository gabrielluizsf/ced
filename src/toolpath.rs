//! Onde achar as ferramentas do usuário. Aberto pelo menu do sistema, o Ced recebe um PATH curto (sem nvm, ~/.go/bin…):
//! aqui juntamos o PATH do processo, o do shell de login e as pastas de sempre. Nunca nada de dentro do projeto aberto.
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

static LOGIN: OnceLock<Vec<PathBuf>> = OnceLock::new();
static STARTED: OnceLock<()> = OnceLock::new();

/// Pergunta o PATH ao shell de login, numa thread à parte (uma vez só).
pub fn start_login_path() {
    STARTED.get_or_init(|| { std::thread::spawn(|| {
        use std::io::IsTerminal;
        // aberto de um terminal o PATH já veio completo, e um shell interativo poderia disputar o tty
        let path = if std::io::stdin().is_terminal() { Vec::new() } else { login_path(&std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into()), Duration::from_secs(5)) };
        let _ = LOGIN.set(path);
    }); });
}

/// O shell de login ainda não respondeu.
pub fn pending() -> bool { STARTED.get().is_some() && LOGIN.get().is_none() }

#[cfg(unix)]
fn login_path(shell: &str, wait: Duration) -> Vec<PathBuf> {
    use std::io::Read;
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};
    use std::time::Instant;
    let child = Command::new(shell).args(["-ilc", "printf '\\n__CED_PATH__%s__CED_END__\\n' \"$PATH\""])
        .current_dir(crate::platform::home_dir()).process_group(0)
        .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
    let Ok(mut child) = child else { return Vec::new() };
    let Some(out) = child.stdout.take() else { return Vec::new() };
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut got = Vec::new();
        let mut out = out.take(256 * 1024);
        let mut buf = [0u8; 4096];
        while let Ok(n) = out.read(&mut buf) {
            if n == 0 { break; }
            got.extend_from_slice(&buf[..n]);
            // um processo deixado em segundo plano pelo rc segura o pipe: parar assim que a resposta chegar
            if got.windows(11).any(|w| w == b"__CED_END__") { break; }
        }
        let _ = tx.send(got);
    });
    let out = rx.recv_timeout(wait).unwrap_or_default();
    let t = Instant::now();
    while matches!(child.try_wait(), Ok(None)) && t.elapsed() < Duration::from_millis(500) { std::thread::sleep(Duration::from_millis(20)); }
    let _ = child.kill();
    let _ = child.wait();
    parse_login(&String::from_utf8_lossy(&out))
}
#[cfg(not(unix))]
fn login_path(_shell: &str, _wait: Duration) -> Vec<PathBuf> { Vec::new() }

/// Tira o PATH de entre as marcas (o rc do usuário pode imprimir o que quiser em volta).
pub fn parse_login(out: &str) -> Vec<PathBuf> {
    let Some(v) = out.split_once("__CED_PATH__").and_then(|(_, r)| r.split_once("__CED_END__")) else { return Vec::new() };
    std::env::split_paths(v.0).filter(|p| p.is_absolute()).take(200).collect()
}

/// Pastas onde as ferramentas costumam ficar, da mais nova para a mais antiga no caso do nvm.
pub fn usual_dirs(home: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = [".local/bin", ".cargo/bin", ".go/bin", "go/bin", ".deno/bin", ".volta/bin", ".elan/bin", ".local/share/fnm/aliases/default/bin"]
        .iter().map(|d| home.join(d)).collect();
    let mut node: Vec<(Vec<u32>, PathBuf)> = std::fs::read_dir(home.join(".nvm/versions/node")).into_iter().flatten().flatten()
        .map(|e| (e.file_name().to_string_lossy().trim_start_matches('v').split('.').filter_map(|n| n.parse().ok()).collect(), e.path().join("bin")))
        .collect();
    node.sort_by(|a, b| b.0.cmp(&a.0));
    v.extend(node.into_iter().map(|n| n.1));
    if cfg!(unix) { v.extend(["/usr/local/go/bin", "/snap/bin", "/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from)); }
    v
}

/// Junta as listas sem repetir; descarta caminhos relativos e o que estiver dentro do projeto.
pub fn merge(lists: &[Vec<PathBuf>], root: Option<&str>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for p in lists.iter().flatten() {
        if p.is_absolute() && !root.is_some_and(|r| p.starts_with(r)) && !out.contains(p) { out.push(p.clone()); }
    }
    out
}

/// O PATH para os terminais: o do processo, intacto, e no fim as pastas de sempre que existem e faltavam nele.
/// No Windows não há shell de login que as acrescente: um Rust recém-instalado não seria achado.
#[cfg(windows)]
pub fn terminal_path(env: &std::ffi::OsStr, home: &Path) -> Option<String> {
    let same = |p: &Path| p.to_string_lossy().trim_end_matches(['/', '\\']).replace('/', "\\").to_lowercase();
    let have: Vec<String> = std::env::split_paths(env).map(|p| same(&p)).collect();
    let more: Vec<PathBuf> = usual_dirs(home).into_iter().filter(|d| d.is_absolute() && d.is_dir() && !have.contains(&same(d))).collect();
    if more.is_empty() { return None; }
    let more = std::env::join_paths(more).ok()?;
    let sep = if cfg!(windows) { ';' } else { ':' };
    Some(format!("{}{sep}{}", env.to_str()?.trim_end_matches(sep), more.to_str()?))
}

pub fn search_dirs(root: Option<&str>) -> Vec<PathBuf> {
    let env = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    merge(&[env, LOGIN.get().cloned().unwrap_or_default(), usual_dirs(&crate::platform::home_dir())], root)
}

fn runnable(p: &Path) -> bool {
    let Ok(m) = std::fs::metadata(p) else { return false };
    #[cfg(unix)]
    { use std::os::unix::fs::PermissionsExt; m.is_file() && m.permissions().mode() & 0o111 != 0 }
    #[cfg(not(unix))]
    { m.is_file() }
}

/// Todos os executáveis chamados `prog` nas pastas, na ordem delas.
pub fn candidates(prog: &str, dirs: &[PathBuf]) -> Vec<PathBuf> {
    let exts: Vec<String> = if cfg!(windows) {
        std::env::var("PATHEXT").unwrap_or(".COM;.EXE;.BAT;.CMD".into()).split(';').map(|s| s.to_lowercase()).collect()
    } else { vec![String::new()] };
    dirs.iter().flat_map(|d| exts.iter().map(move |e| d.join(format!("{prog}{e}")))).filter(|p| runnable(p)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn terminals_also_find_the_usual_tools() {
        let home = std::env::temp_dir().join(format!("ced-path-{}", std::process::id()));
        let cargo = home.join(".cargo/bin");
        std::fs::create_dir_all(&cargo).unwrap();
        let before = std::env::join_paths([home.join("sys"), home.join("meu bin")]).unwrap();
        let path = terminal_path(&before, &home).unwrap();
        assert!(path.starts_with(before.to_str().unwrap()), "o que já havia continua na frente");
        assert_eq!(std::env::split_paths(&path).collect::<Vec<_>>(), [home.join("sys"), home.join("meu bin"), cargo], "só o que existe");
        assert_eq!(terminal_path(path.as_ref(), &home), None, "nada a acrescentar");
        assert_eq!(terminal_path(&before, Path::new("")), None, "pasta relativa não entra");
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn login_output_is_untrusted() {
        let out = "bem-vindo!\n__CED_PATH__/a/bin:.:rel:/b__CED_END__\nlixo";
        assert_eq!(parse_login(out), if cfg!(windows) { parse_login(out) } else { vec![PathBuf::from("/a/bin"), PathBuf::from("/b")] });
        assert!(parse_login("sem marcas /usr/bin").is_empty());
        assert!(parse_login("__CED_PATH__/a").is_empty(), "sem o fim");
    }

    /// O shell de login pode imprimir lixo, deixar processo segurando a saída ou travar.
    #[cfg(unix)]
    #[test]
    fn login_shell_is_bounded() {
        use std::os::unix::fs::PermissionsExt;
        let d = std::env::temp_dir().join(format!("ced-shell-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let shell = |name: &str, body: &str| {
            let p = d.join(name);
            std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
            p.to_string_lossy().into_owned()
        };
        let chatty = shell("chatty", "echo ola; PATH=/x/bin:/usr/bin; eval \"$2\"; sleep 3 &");
        let hung = shell("hung", "exec sleep 30");
        let t = std::time::Instant::now();
        assert_eq!(login_path(&chatty, Duration::from_secs(5)), vec![PathBuf::from("/x/bin"), PathBuf::from("/usr/bin")]);
        assert!(login_path(&hung, Duration::from_millis(300)).is_empty());
        assert!(t.elapsed() < Duration::from_secs(3), "{:?}", t.elapsed());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn finds_tools_outside_path_but_never_inside_the_project() {
        use std::os::unix::fs::PermissionsExt;
        let d = std::env::temp_dir().join(format!("ced-tools-{}", std::process::id()));
        let exe = |p: PathBuf| { std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(&p, "#!/bin/sh\n").unwrap(); std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap(); };
        for v in ["v9.0.0", "v24.1.0"] { exe(d.join("home/.nvm/versions/node").join(v).join("bin/node")); }
        exe(d.join("home/.go/bin/go"));
        exe(d.join("proj/bin/go"));
        std::fs::write(d.join("home/.go/bin/nota"), "").unwrap();
        let dirs = merge(&[vec![d.join("proj/bin"), PathBuf::from(".")], usual_dirs(&d.join("home"))], d.join("proj").to_str());
        assert_eq!(candidates("go", &dirs).first(), Some(&d.join("home/.go/bin/go")));
        assert!(candidates("node", &dirs)[0].starts_with(d.join("home/.nvm/versions/node/v24.1.0")), "o node mais novo");
        assert!(candidates("nota", &dirs).is_empty(), "sem permissão de execução");
        std::fs::remove_dir_all(&d).unwrap();
    }
}
