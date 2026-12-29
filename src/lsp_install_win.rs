//! Instaladores dos servidores de linguagem no Windows: scripts de PowerShell que gravam em %LOCALAPPDATA%\ced, sem administrador.
use crate::lang::LangId;

// Começa com BOM: sem ele o PowerShell 5.1 (o que vem no Windows) lê o arquivo como ANSI e estraga os caracteres fora do ASCII.
const PRE: &str = "\u{feff}$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
$Root = Join-Path $env:LOCALAPPDATA 'ced'
$B = Join-Path $Root 'bin'
$L = Join-Path $Root 'lsp'
function Need($n) { if (-not (Get-Command $n -ErrorAction SilentlyContinue)) { throw \"Requires '$n' to be installed\" } }
function Check($what) { if ($LASTEXITCODE -ne 0) { throw \"$what failed (exit code $LASTEXITCODE)\" } }
function Arch { if ($env:PROCESSOR_ARCHITECTURE -eq 'ARM64') { 'aarch64' } else { 'x86_64' } }
function Fetch($url, $out) { Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $out }
function Fresh($d) { if (Test-Path -LiteralPath $d) { Remove-Item -LiteralPath $d -Recurse -Force }; New-Item -ItemType Directory -Force -Path $d | Out-Null }
function Shim($name, $target) { Set-Content -LiteralPath (Join-Path $B \"$name.cmd\") -Encoding Default -Value \"@call `\"$target`\" %*\" }
function Venv($name, $pkg, $exe) {
  Need python
  $v = Join-Path $L $name
  python -m venv $v; Check 'python -m venv'
  & (Join-Path $v 'Scripts\\python.exe') -m pip install -q --upgrade $pkg; Check 'pip install'
  Shim $exe (Join-Path $v \"Scripts\\$exe.exe\")
}
function NpmInstall($pkgs) { Need npm; npm install -g --prefix $B @pkgs; Check 'npm install' }
try {
  New-Item -ItemType Directory -Force -Path $B, $L | Out-Null
";

const POST: &str = "
  Write-Host \"✔ Installed in $B\"
} catch { Write-Host \"✘ Failed: $_\"; exit 1 }
";

pub fn script(id: LangId) -> String {
    let body = match id {
        LangId::C | LangId::Cpp => "  Venv 'clangd' 'clangd' 'clangd'",
        LangId::Py => "  Venv 'pylsp' 'python-lsp-server' 'pylsp'",
        LangId::Rust => "  $z = Join-Path $L 'ra.zip'; $d = Join-Path $L 'ra'
  Fetch \"https://github.com/rust-lang/rust-analyzer/releases/latest/download/rust-analyzer-$(Arch)-pc-windows-msvc.zip\" $z
  Fresh $d; Expand-Archive -LiteralPath $z -DestinationPath $d -Force
  Copy-Item -LiteralPath (Join-Path $d 'rust-analyzer.exe') -Destination $B -Force",
        LangId::Zig => "  $z = Join-Path $L 'zls.zip'; $d = Join-Path $L 'zls'
  Fetch \"https://github.com/zigtools/zls/releases/latest/download/zls-$(Arch)-windows.zip\" $z
  Fresh $d; Expand-Archive -LiteralPath $z -DestinationPath $d -Force
  $exe = Get-ChildItem -LiteralPath $d -Recurse -Filter 'zls.exe' | Select-Object -First 1
  Copy-Item -LiteralPath $exe.FullName -Destination $B -Force",
        LangId::Go => "  Need go
  $env:GOBIN = $B; go install golang.org/x/tools/gopls@latest; Check 'go install'",
        LangId::Java => "  Need java; Need python; Need tar
  $z = Join-Path $L 'jdtls.tar.gz'; $d = Join-Path $L 'jdtls'
  Fetch 'https://download.eclipse.org/jdtls/snapshots/jdt-language-server-latest.tar.gz' $z
  Fresh $d; tar -xzf $z -C $d; Check 'tar'
  Shim 'jdtls' (Join-Path $d 'bin\\jdtls.bat')
  Write-Host 'Note: jdtls requires a recent JDK (current versions need Java 25+)'",
        // typescript@7 é o port nativo e não traz tsserver.js: o typescript-language-server não inicia com ele
        LangId::Ts | LangId::Js | LangId::Jsx => "  NpmInstall @('typescript@5', 'typescript-language-server')",
        LangId::Html | LangId::Css => "  NpmInstall @('vscode-langservers-extracted')",
    };
    format!("{PRE}{body}{POST}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang::{lsp_program, LANGS};

    #[test]
    fn every_language_has_a_script() {
        for l in LANGS {
            let s = script(l.id);
            assert!(s.starts_with('\u{feff}') && s.trim_end().ends_with("exit 1 }"), "{}", l.name);
            assert_eq!(s.matches('{').count(), s.matches('}').count(), "{}", l.name);
            assert!(!s.contains("http://"), "só HTTPS");
        }
        assert!(script(LangId::C).contains(lsp_program(&LANGS[0])));
    }

    /// O próprio PowerShell confere a sintaxe (roda no CI do Windows).
    #[cfg(windows)]
    #[test]
    fn powershell_parses_every_script() {
        for l in LANGS {
            let f = std::env::temp_dir().join(format!("ced-ps-{}-{}.ps1", l.lsp_id, std::process::id()));
            std::fs::write(&f, script(l.id)).unwrap();
            let cmd = format!("$e=$null; [void][Management.Automation.Language.Parser]::ParseFile('{}',[ref]$null,[ref]$e); if ($e.Count) {{ $e | Out-String | Write-Host; exit 1 }}", f.display());
            let o = std::process::Command::new("powershell").args(["-NoProfile", "-Command", &cmd]).output().unwrap();
            let _ = std::fs::remove_file(&f);
            assert!(o.status.success(), "{}: {}", l.name, String::from_utf8_lossy(&o.stdout));
        }
    }
}
