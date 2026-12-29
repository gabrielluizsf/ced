//! O jdtls só sobe com um Java recente (21, ou o que a versão instalada declarar): procura um JDK que sirva,
//! lendo o arquivo `release` de cada um.
use std::path::{Path, PathBuf};

pub const MIN_JAVA: u32 = 21;

/// Java exigido pelo jdtls instalado em `program` (lido do manifesto de um dos pacotes dele).
pub fn required(program: &Path) -> u32 { jdtls_home(program).and_then(|h| declared(&h)).map_or(MIN_JAVA, |v| v.max(MIN_JAVA)) }

/// Pasta do jdtls, seguindo o atalho `sh` que o instalador do Ced grava.
fn jdtls_home(program: &Path) -> Option<PathBuf> {
    let mut p = program.canonicalize().ok()?;
    if std::fs::metadata(&p).ok()?.len() < 4096 {
        let text = std::fs::read_to_string(&p).ok()?;
        if let Some(target) = text.lines().find_map(|l| l.strip_prefix("exec \"")?.split('"').next()) { p = PathBuf::from(target).canonicalize().ok()?; }
    }
    Some(p.parent()?.parent()?.to_path_buf())
}

fn declared(home: &Path) -> Option<u32> {
    use std::io::Read;
    let jar = std::fs::read_dir(home.join("plugins")).ok()?.flatten().map(|e| e.path())
        .find(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("org.eclipse.core.resources_")))?;
    let mut zip = zip::ZipArchive::new(std::fs::File::open(jar).ok()?).ok()?;
    let mut text = String::new();
    zip.by_name("META-INF/MANIFEST.MF").ok()?.take(256 * 1024).read_to_string(&mut text).ok()?;
    text.lines().find_map(|l| l.strip_prefix("Bundle-RequiredExecutionEnvironment: JavaSE-"))?.trim().parse().ok()
}

/// Versão principal do JDK em `home` ("17.0.2" -> 17, "1.8.0" -> 8).
pub fn version(home: &Path) -> Option<u32> {
    use std::io::Read;
    let mut text = String::new();
    std::fs::File::open(home.join("release")).ok()?.take(64 * 1024).read_to_string(&mut text).ok()?;
    let v = text.lines().find_map(|l| l.strip_prefix("JAVA_VERSION="))?.trim_matches('"');
    let mut it = v.split(['.', '+', '-', '_']).map(|n| n.parse::<u32>().ok());
    match it.next()?? { 1 => it.next()?, n => Some(n) }
}

/// `Ok(Some(jdk))` = usar este JAVA_HOME; `Ok(None)` = não deu para saber, deixa o jdtls decidir;
/// `Err(versão)` = só há Java antigo (a mais nova encontrada).
pub fn pick(homes: &[PathBuf], need: u32) -> Result<Option<PathBuf>, u32> {
    let mut old = None;
    for h in homes {
        match version(h) {
            Some(v) if v >= need => return Ok(Some(h.clone())),
            Some(v) => old = old.max(Some(v)),
            None => {}
        }
    }
    match old { Some(v) => Err(v), None => Ok(None) }
}

/// JDKs conhecidos: JAVA_HOME, o `java` do PATH e os lugares onde instaladores costumam deixá-los.
pub fn homes(dirs: &[PathBuf]) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::env::var_os("JAVA_HOME").filter(|h| !h.is_empty()).map(PathBuf::from).into_iter().collect();
    for java in crate::toolpath::candidates("java", dirs) {
        if let Some(home) = java.canonicalize().ok().as_deref().and_then(Path::parent).and_then(Path::parent) { v.push(home.to_path_buf()); }
    }
    let home = crate::platform::home_dir();
    for base in [PathBuf::from("/usr/lib/jvm"), home.join(".sdkman/candidates/java"), home.join(".jdks"), home.join(".local/share/ced/jdk")] {
        v.extend(std::fs::read_dir(base).into_iter().flatten().flatten().map(|e| e.path()));
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    /// O jdtls de hoje declara JavaSE-25: o número vem do jar, seguindo o atalho do instalador.
    #[cfg(unix)]
    #[test]
    fn reads_the_java_the_installed_jdtls_needs() {
        use std::io::Write;
        let d = std::env::temp_dir().join(format!("ced-jdtls-{}", std::process::id()));
        for sub in ["jdtls/bin", "jdtls/plugins", "bin"] { std::fs::create_dir_all(d.join(sub)).unwrap(); }
        let jar = std::fs::File::create(d.join("jdtls/plugins/org.eclipse.core.resources_3.0.jar")).unwrap();
        let mut zip = zip::ZipWriter::new(jar);
        zip.start_file("META-INF/MANIFEST.MF", zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(b"Manifest-Version: 1.0\r\nBundle-RequiredExecutionEnvironment: JavaSE-25\r\n").unwrap();
        zip.finish().unwrap();
        std::fs::write(d.join("jdtls/bin/jdtls"), "#!/usr/bin/env python3\n").unwrap();
        std::fs::write(d.join("bin/jdtls"), format!("#!/bin/sh\nexec \"{}\" \"$@\"\n", d.join("jdtls/bin/jdtls").display())).unwrap();
        assert_eq!(required(&d.join("bin/jdtls")), 25);
        assert_eq!(required(&d.join("nada")), MIN_JAVA);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn needs_java_21() {
        let d = std::env::temp_dir().join(format!("ced-jdk-{}", std::process::id()));
        let jdk = |name: &str, ver: &str| {
            let h = d.join(name);
            std::fs::create_dir_all(&h).unwrap();
            std::fs::write(h.join("release"), format!("IMPLEMENTOR=\"x\"\nJAVA_VERSION=\"{ver}\"\n")).unwrap();
            h
        };
        let (j8, j17, j21) = (jdk("8", "1.8.0_392"), jdk("17", "17.0.2"), jdk("21", "21"));
        assert_eq!(version(&j8), Some(8));
        assert_eq!(pick(&[j8.clone(), j17.clone()], 21), Err(17));
        assert_eq!(pick(&[j17.clone(), d.join("nada"), j21.clone()], 21), Ok(Some(j21.clone())));
        assert_eq!(pick(&[j17, j21], 25), Err(21));
        assert_eq!(pick(&[d.join("nada")], 21), Ok(None));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
