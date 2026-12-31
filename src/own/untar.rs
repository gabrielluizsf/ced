//! Tira um arquivo só de um `.tar.gz`. O conteúdo vem de fora: tamanhos conferidos, e nada é escrito em disco aqui.
use std::io::Read;

const BAD: &str = "corrupted file";

/// O arquivo comum chamado `name` (ou `./name`), até `max` bytes. Links e pastas com esse nome não servem.
pub fn file(gz: &[u8], name: &str, max: u64) -> Result<Vec<u8>, String> {
    let mut r = flate2::read::GzDecoder::new(gz).take(max.saturating_add(1 << 20));
    let mut h = [0u8; 512];
    loop {
        r.read_exact(&mut h).map_err(|_| BAD)?;
        if h.iter().all(|b| *b == 0) { return Err(format!("{name} is not in the file")); }
        let text = |b: &[u8]| String::from_utf8_lossy(b.split(|c| *c == 0).next().unwrap_or(b)).trim().to_string();
        let sum: u64 = h.iter().enumerate().map(|(i, b)| if (148..156).contains(&i) { 32 } else { *b as u64 }).sum();
        if u64::from_str_radix(&text(&h[148..156]), 8) != Ok(sum) { return Err(BAD.into()); }
        let size = u64::from_str_radix(&text(&h[124..136]), 8).map_err(|_| BAD)?;
        let found = text(&h[..100]);
        let ours = found.strip_prefix("./").unwrap_or(&found) == name && matches!(h[156], b'0' | 0);
        if size > max { return Err("too large".into()); }
        if ours {
            let mut out = Vec::new();
            r.by_ref().take(size).read_to_end(&mut out).map_err(|_| BAD)?;
            return if out.len() as u64 == size { Ok(out) } else { Err(BAD.into()) };
        }
        let skip = size.next_multiple_of(512);
        if std::io::copy(&mut r.by_ref().take(skip), &mut std::io::sink()).map_err(|_| BAD)? != skip { return Err(BAD.into()); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn entry(name: &str, kind: u8, size: u64, data: &[u8]) -> Vec<u8> {
        let mut h = vec![0u8; 512];
        h[..name.len()].copy_from_slice(name.as_bytes());
        h[124..135].copy_from_slice(format!("{size:011o}").as_bytes());
        h[156] = kind;
        h[148..156].fill(b' ');
        let sum: u64 = h.iter().map(|b| *b as u64).sum();
        h[148..155].copy_from_slice(format!("{sum:06o}\0").as_bytes());
        h.extend_from_slice(data);
        h.resize(h.len().next_multiple_of(512), 0);
        h
    }
    fn gz(parts: &[Vec<u8>]) -> Vec<u8> {
        let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        for p in parts { e.write_all(p).unwrap(); }
        e.write_all(&[0; 1024]).unwrap();
        e.finish().unwrap()
    }
    fn with_file(name: &str, data: &[u8]) -> Vec<u8> { gz(&[entry(name, b'0', data.len() as u64, data)]) }

    #[test]
    fn finds_the_file_among_others() {
        let t = gz(&[entry("pasta/", b'5', 0, b""), entry("nota", b'0', 5, b"12345"), entry("./ced", b'0', 3, b"abc")]);
        assert_eq!(file(&t, "ced", 100).unwrap(), b"abc");
        assert!(file(&t, "outro", 100).unwrap_err().contains("not in the file"));
    }

    #[test]
    fn bad_files_are_refused() {
        assert!(file(b"nada disso", "ced", 100).is_err());
        assert!(file(&gz(&[entry("ced", b'2', 0, b"")]), "ced", 100).is_err(), "link");
        assert!(file(&with_file("ced", &[1; 101]), "ced", 100).unwrap_err().contains("too large"));
        assert!(file(&gz(&[entry("ced", b'0', 5000, b"abc")]), "ced", 9000).is_err(), "diz ter mais do que tem");
        assert!(file(&gz(&[entry("x", b'0', 0o77777777777, b"")]), "ced", 100).is_err(), "tamanho absurdo");
        let mut e = entry("ced", b'0', 3, b"abc");
        e[0] = b'd';
        assert!(file(&gz(&[e]), "ded", 100).is_err(), "cabeçalho alterado");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn reads_what_the_tar_program_makes() {
        let d = std::env::temp_dir().join(format!("ced-tar-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("ced"), vec![7u8; 70_000]).unwrap();
        // o mesmo comando do release.yml
        assert!(std::process::Command::new("tar").args(["-czf", "x.tar.gz", "-C", ".", "ced"]).current_dir(&d).status().unwrap().success());
        assert_eq!(file(&std::fs::read(d.join("x.tar.gz")).unwrap(), "ced", 1 << 20).unwrap(), vec![7u8; 70_000]);
        std::fs::remove_dir_all(d).unwrap();
    }
}
