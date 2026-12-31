//! Baixa um arquivo pelo `curl` do sistema. O Ced não tem código de internet próprio: isto só roda quando o
//! usuário instala uma extensão por um link e para procurar versões novas do Ced (dá para desligar nos Ajustes).
use crate::i18n::{tr, tr_args};
use std::io::Read;
use std::process::{Command, Stdio};

/// Só https, também depois de redirecionamentos; `-q` ignora o `.curlrc`, que poderia desligar as conferências.
pub fn args(url: &str, max: u64, seconds: u32) -> Vec<String> {
    ["-q", "--proto", "=https", "--proto-redir", "=https", "--tlsv1.2", "--fail", "--silent", "--show-error", "--location", "--max-redirs", "5",
        "--connect-timeout", "15", "--max-time", &seconds.to_string(), "--user-agent", "ced", "--max-filesize", &max.to_string(), "--url", url].map(str::to_string).to_vec()
}

pub fn get(url: &str, max: u64) -> Result<Vec<u8>, String> { run(url, max, 60) }

/// Para arquivos grandes, também em conexões lentas.
pub fn get_slow(url: &str, max: u64) -> Result<Vec<u8>, String> { run(url, max, 1800) }

fn run(url: &str, max: u64, seconds: u32) -> Result<Vec<u8>, String> {
    let fail = |e: &dyn std::fmt::Display| tr_args("could not download {url}: {e}", &[("url", &url), ("e", e)]);
    let mut c = Command::new("curl");
    c.args(args(url, max, seconds)).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = crate::platform::quiet(&mut c).spawn().map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => tr("installing from a link needs the curl program: install it and try again").to_string(),
        _ => fail(&e),
    })?;
    let (out, err) = (child.stdout.take(), child.stderr.take());
    let errors = std::thread::spawn(move || { let mut s = Vec::new(); let _ = err.map(|e| e.take(4096).read_to_end(&mut s)); s });
    let mut data = Vec::new();
    let read = out.map(|o| o.take(max + 1).read_to_end(&mut data));
    let big = data.len() as u64 > max;
    if big { let _ = child.kill(); }
    let status = child.wait().map_err(|e| fail(&e))?;
    let said = String::from_utf8_lossy(&errors.join().unwrap_or_default()).trim().to_string();
    if big || status.code() == Some(63) { return Err(tr_args("download larger than {n} MiB", &[("n", &(max >> 20))])); }
    if !status.success() { return Err(fail(&if said.is_empty() { status.to_string() } else { said })); }
    match read { Some(Err(e)) => Err(fail(&e)), _ => Ok(data) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_leaves_https() {
        let a = args("https://github.com/a/b.zip", 10, 60);
        for pair in [["--proto", "=https"], ["--proto-redir", "=https"], ["--url", "https://github.com/a/b.zip"]] { assert!(a.windows(2).any(|w| w == pair), "{pair:?}"); }
        assert_eq!(a[0], "-q", "só vale como primeira opção");
        assert!(!a.iter().any(|x| x == "--insecure" || x == "-k"));
        // sem servidor nenhum: o próprio curl recusa o endereço (ou nem existe nesta máquina)
        let e = get("http://127.0.0.1:9/x.zip", 10).unwrap_err();
        assert!(e.contains("curl"), "{e}");
    }
}
