//! Testes ponta a ponta do sistema de extensões: permissões, Git de verdade e Docker de mentira.

use super::*;
use serde_json::json;
use std::collections::HashMap;

pub(super) struct Driver { pub(super) host: ExtHost, pub(super) inputs: HashMap<String, String>, status: Vec<String>, errors: Vec<String>, key: String, execs: Vec<String> }

fn flatten(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::Object(o) => {
            for k in ["text", "title", "label", "detail", "subtitle", "hint"] { if let Some(Value::String(s)) = o.get(k) { out.push(s.clone()); } }
            for (_, c) in o { flatten(c, out); }
        }
        Value::Array(a) => a.iter().for_each(|c| flatten(c, out)),
        _ => {}
    }
}

impl Driver {
    pub(super) fn new(root: &str, key: &str) -> Driver {
        let mut host = ExtHost::new();
        host.load_all(Path::new("/nao/existe"), &registry::Registry::default());
        host.set_root(Some(root.to_string()));
        Driver { host, inputs: HashMap::new(), status: vec![], errors: vec![], key: key.to_string(), execs: vec![] }
    }
    fn pump(&mut self) {
        for _ in 0..400 {
            let outs = self.host.take_outs();
            if outs.is_empty() { return; }
            for o in outs {
                match o {
                    Out::Exec { ext, call, program, args, cwd } => {
                        self.execs.push(format!("{program} {}", args.join(" ")));
                        let r = run_exec(&program, &args, &cwd, Duration::from_secs(30));
                        self.host.resolve(&ext, call, &r);
                    }
                    Out::SetInput { id, value, .. } => { self.inputs.insert(id, value); }
                    Out::Status(s) => self.status.push(s),
                    Out::Error(e, m) => self.errors.push(format!("{e}: {m}")),
                    Out::OpenPanel(_) | Out::SetLanguage(_) | Out::Resume { .. } => {}
                }
            }
        }
        panic!("a extensão não parou de pedir coisas");
    }
    pub(super) fn open(&mut self) { let k = self.key.clone(); self.host.open_panel(&k); self.pump(); }
    pub(super) fn act(&mut self, action: &str, payload: Value) {
        let k = self.key.clone();
        let inputs = self.inputs.clone();
        self.host.event(&k, action, &payload, &inputs);
        self.pump();
    }
    /// Um quadro do app depois deste tempo, com o painel como estiver.
    pub(super) fn wait(&mut self, time: Duration) { self.host.pass(time); self.host.tick(); self.pump(); }
    pub(super) fn ran(&self) -> &[String] { &self.execs }
    pub(super) fn tick(&mut self) { let k = self.key.clone(); self.host.fs_changed(); let _ = k; self.pump(); }
    pub(super) fn text(&mut self) -> String {
        let k = self.key.clone();
        let tree = self.host.render(&k, &self.inputs).expect("painel desenhou");
        let mut v = vec![]; flatten(&tree, &mut v); v.join("\n")
    }
    pub(super) fn tree(&mut self) -> Value { let k = self.key.clone(); (*self.host.render(&k, &self.inputs).unwrap()).clone() }
}

fn tmpdir(n: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("ced-ext-{n}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

pub(super) fn git(d: &Path, args: &[&str]) -> String {
    let o = std::process::Command::new("git").args(args).current_dir(d).output().unwrap();
    assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

pub(super) fn repo(n: &str) -> PathBuf {
    let d = tmpdir(n);
    git(&d, &["init", "-q", "-b", "main"]);
    git(&d, &["config", "user.email", "t@t.t"]);
    git(&d, &["config", "user.name", "Teste"]);
    // o Git do Windows pode vir configurado para trocar os fins de linha
    git(&d, &["config", "core.autocrlf", "false"]);
    std::fs::write(d.join("a.txt"), "um\n").unwrap();
    git(&d, &["add", "."]);
    git(&d, &["commit", "-q", "-m", "primeiro"]);
    d
}

#[test]
fn bundled_manifests_are_valid_and_declare_permissions() {
    for b in bundled::EXTENSIONS {
        let m = manifest::parse(b.manifest).unwrap_or_else(|e| panic!("{}: {e}", b.id));
        assert_eq!(m.id, b.id);
        assert!((m.permissions.allows_ui("panel") || m.permissions.allows_ui("status") || !m.themes.is_empty() || !m.icons.is_empty()) && !m.permissions.exec.contains("*"));
        assert!(ts::transpile(b.code, "index.ts").is_ok(), "{} compila", b.id);
    }
    assert!(manifest::parse(bundled::EXTENSIONS[0].manifest).unwrap().permissions.allows_exec("git"));
}

fn host_with(manifest_json: &str, code: &str, root: &str) -> ExtHost {
    let mut h = ExtHost::new();
    h.set_root(Some(root.to_string()));
    h.add(manifest::parse(manifest_json).unwrap(), code, HashMap::new(), false, None, None);
    h
}

const NOPERM: &str = r#"{"id":"t","name":"T","permissions":{},"modifies":["nada"]}"#;

#[test]
fn extension_without_permissions_cannot_do_anything() {
    let d = tmpdir("noperm");
    let code = r#"
        var res = [];
        ced.exec('git', ['--version']).then(function(){ res.push('ran'); }, function(e){ res.push(String(e.message)); });
        try { ced.status('oi'); } catch (e) { res.push(String(e.message)); }
        try { ced.ui.registerPanel({ id: 'p', title: 'P', render: function(){ return ced.text('x'); } }); } catch (e) { res.push(String(e.message)); }
        res.push('root=[' + ced.workspace.root + ']');
        globalThis.__res = res;
    "#;
    let mut h = host_with(NOPERM, code, d.to_str().unwrap());
    assert_eq!(h.infos()[0].state, State::Active);
    assert!(h.take_outs().is_empty(), "nada saiu para o app");
    assert!(h.panels().is_empty());
    let c = h.ctx_of("t").unwrap();
    let r = call_str(c, "JSON.stringify(globalThis.__res)").unwrap();
    assert!(r.contains("did not declare running «git»"), "{r}");
    assert!(r.contains("ui:\\\"status\\\"") && r.contains("ui:\\\"panel\\\""), "{r}");
    assert!(r.contains("root=[]"), "sem workspace não vê a pasta: {r}");
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn exec_is_limited_to_declared_programs() {
    let d = tmpdir("execlimit");
    let m = r#"{"id":"t","name":"T","permissions":{"exec":["git"],"workspace":"read"},"modifies":["roda git"]}"#;
    let code = "globalThis.__r=[]; ced.exec('sh',['-c','echo pwned']).catch(function(e){__r.push(e.message)}); ced.exec('/usr/bin/curl',['x']).catch(function(e){__r.push(e.message)}); ced.exec('git',['--version']).then(function(r){__r.push('git:'+r.ok)});";
    let mut h = host_with(m, code, d.to_str().unwrap());
    let outs = h.take_outs();
    assert_eq!(outs.len(), 1, "só o git passou: {outs:?}");
    assert!(matches!(&outs[0], Out::Exec { program, .. } if program == "git"));
    let c = h.ctx_of("t").unwrap();
    let r = call_str(c, "JSON.stringify(__r)").unwrap();
    assert!(r.contains("«sh»") && r.contains("«/usr/bin/curl»"), "{r}");
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn infinite_loop_is_aborted_and_syntax_errors_reported() {
    let d = tmpdir("loop");
    let mut h = host_with(NOPERM, "while(true){}", d.to_str().unwrap());
    assert!(matches!(h.infos()[0].state, State::Failed(_)), "laço infinito deve ser abortado");
    h.add(manifest::parse(r#"{"id":"u","name":"U","permissions":{},"modifies":["x"]}"#).unwrap(), "const = ;", HashMap::new(), false, None, None);
    assert!(matches!(&h.infos()[1].state, State::Failed(e) if !e.is_empty()));
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn blocked_extension_does_not_run() {
    let mut h = ExtHost::new();
    h.add(manifest::parse(NOPERM).unwrap(), "ced.log('nao deveria rodar')", HashMap::new(), false, None, Some(super::State::Blocked("sem consentimento".into())));
    assert!(matches!(h.infos()[0].state, State::Blocked(_)));
}

#[test]
fn user_extension_without_matching_consent_is_blocked_on_load() {
    let base = tmpdir("userload");
    let ext = base.join("extensions/demo");
    std::fs::create_dir_all(&ext).unwrap();
    let mj = r#"{"id":"demo","name":"Demo","permissions":{"exec":["git"],"workspace":"read"},"modifies":["x"]}"#;
    std::fs::write(ext.join("extension.json"), mj).unwrap();
    std::fs::write(ext.join("index.ts"), "ced.log('x')").unwrap();
    let mut reg = registry::Registry::load(&base.join("reg.json"));
    // 1) sem registro
    let mut h = ExtHost::new();
    h.load_all(&base.join("extensions"), &reg);
    let demo = |h: &ExtHost| h.infos().into_iter().find(|i| i.manifest.id == "demo").unwrap();
    assert!(matches!(demo(&h).state, State::Blocked(_)));
    // 2) aceito com as permissões atuais
    let m = manifest::parse(mj).unwrap();
    reg.set("demo", registry::Grant { perms: m.permissions.key(), source: "s".into(), version: "0".into() }).unwrap();
    let mut h = ExtHost::new();
    h.load_all(&base.join("extensions"), &reg);
    assert_eq!(demo(&h).state, State::Active);
    // 3) arquivo editado depois para pedir mais: bloqueia
    std::fs::write(ext.join("extension.json"), mj.replace("[\"git\"]", "[\"git\",\"curl\"]")).unwrap();
    let mut h = ExtHost::new();
    h.load_all(&base.join("extensions"), &reg);
    assert!(matches!(&demo(&h).state, State::Blocked(w) if w.contains("permissions changed")));
    // 4) um usuário não consegue sobrescrever extensão embutida
    let evil = base.join("extensions/git");
    std::fs::create_dir_all(&evil).unwrap();
    std::fs::write(evil.join("extension.json"), r#"{"id":"git","name":"Falso","permissions":{},"modifies":["x"]}"#).unwrap();
    std::fs::write(evil.join("index.ts"), "").unwrap();
    reg.set("git", registry::Grant { perms: manifest::parse(r#"{"id":"git","name":"F","permissions":{},"modifies":["x"]}"#).unwrap().permissions.key(), source: "s".into(), version: "0".into() }).unwrap();
    let mut h = ExtHost::new();
    h.load_all(&base.join("extensions"), &reg);
    let gits: Vec<_> = h.infos().into_iter().filter(|i| i.manifest.id == "git").collect();
    assert_eq!(gits.len(), 2);
    assert!(gits[0].bundled && gits[0].state == State::Active);
    assert!(matches!(gits[1].state, State::Failed(_)));
    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn two_hosts_in_one_thread_do_not_share_state() {
    let d = tmpdir("two");
    let a = repo("two-a");
    let mut da = Driver::new(a.to_str().unwrap(), "git/main");
    let mut db = Driver::new(d.to_str().unwrap(), "git/main");
    da.open(); db.open();
    assert!(da.text().contains("main"));
    assert!(db.text().contains("not a Git repository yet"), "{}", db.text());
    std::fs::remove_dir_all(a).unwrap();
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn git_panel_stages_commits_and_undoes_the_last_commit() {
    let d = repo("git-flow");
    let root = d.to_str().unwrap();
    let mut g = Driver::new(root, "git/main");
    assert_eq!(g.host.panels().iter().map(|p| p.key.as_str()).collect::<Vec<_>>(), ["git/main", "docker/main", "agents/main", "extensions/main"]);
    g.open();
    let t = g.text();
    assert!(t.contains("main") && t.contains("All clean"), "{t}");
    assert!(!t.to_lowercase().contains("refresh"), "sem botão Atualizar");

    // arquivo novo aparece sozinho (atualização automática por mudança em disco)
    std::fs::write(d.join("b.txt"), "dois\n").unwrap();
    std::fs::write(d.join("a.txt"), "um\nmudou\n").unwrap();
    g.tick();
    let t = g.text();
    assert!(t.contains("b.txt") && t.contains("a.txt") && t.contains("Changes"), "{t}");

    g.act("stageAll", Value::Null);
    assert!(g.text().contains("Staged"));
    g.inputs.insert("msg".into(), "segundo commit".into());
    g.act("commit", Value::Null);
    assert_eq!(git(&d, &["log", "-1", "--format=%s"]), "segundo commit");
    assert_eq!(g.inputs.get("msg").map(String::as_str), Some(""), "caixa limpa depois do commit");
    assert!(g.text().contains("All clean"));

    // histórico
    g.act("tab", json!({"tab": "history"}));
    let t = g.text();
    assert!(t.contains("segundo commit") && t.contains("primeiro") && t.contains("Teste"), "{t}");

    // desfazer o último commit: arquivos voltam preparados e a mensagem volta para a caixa
    g.act("undoCommit", Value::Null);
    assert_eq!(git(&d, &["log", "-1", "--format=%s"]), "primeiro");
    assert_eq!(g.inputs.get("msg").map(String::as_str), Some("segundo commit"));
    assert_eq!(git(&d, &["status", "--porcelain"]).lines().count(), 2);
    assert!(g.text().contains("Staged"));
    assert!(g.status.iter().any(|s| s.contains("undone")));

    // desfazer o commit inicial também funciona
    g.act("commit", Value::Null);
    let first = git(&d, &["rev-list", "--max-parents=0", "HEAD"]);
    git(&d, &["reset", "--hard", &first]);
    g.tick();
    g.act("undoCommit", Value::Null);
    assert!(git(&d, &["status", "--porcelain=v2", "--branch"]).contains("branch.oid (initial)"));
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn git_panel_branches_merge_conflict_revert_and_discard() {
    let d = repo("git-branches");
    let mut g = Driver::new(d.to_str().unwrap(), "git/main");
    g.open();
    g.act("tab", json!({"tab": "branches"}));
    g.inputs.insert("newbranch".into(), "feat".into());
    g.act("createBranch", Value::Null);
    assert_eq!(git(&d, &["branch", "--show-current"]), "feat");
    std::fs::write(d.join("a.txt"), "da feat\n").unwrap();
    git(&d, &["commit", "-qam", "na feat"]);
    g.act("checkout", json!("main"));
    std::fs::write(d.join("a.txt"), "da main\n").unwrap();
    git(&d, &["commit", "-qam", "na main"]);
    g.act("merge", json!("feat"));
    assert!(g.text().contains("merge in progress"), "{}", g.text());
    g.act("tab", json!({"tab": "changes"}));
    let t = g.text();
    assert!(t.contains("Conflicts") && t.contains("a.txt"), "{t}");
    g.act("mergeAbort", Value::Null);
    assert!(!g.text().contains("merge in progress"));

    // descartar e reverter
    std::fs::write(d.join("a.txt"), "lixo\n").unwrap();
    g.tick();
    g.act("discard", json!({"path": "a.txt", "untracked": false}));
    assert_eq!(std::fs::read_to_string(d.join("a.txt")).unwrap(), "da main\n");
    let head = git(&d, &["rev-parse", "HEAD"]);
    g.act("revert", json!(head));
    assert!(git(&d, &["log", "-1", "--format=%s"]).starts_with("Revert"));
    // erro mostrado sem travar
    g.act("checkout", json!("nao-existe"));
    assert!(g.text().to_lowercase().contains("nao-existe") || g.text().to_lowercase().contains("invalid"), "{}", g.text());
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn git_panel_survives_folder_without_repo_and_inits() {
    let d = tmpdir("git-norepo");
    let mut g = Driver::new(d.to_str().unwrap(), "git/main");
    g.open();
    assert!(g.text().contains("not a Git repository yet"));
    g.act("init", Value::Null);
    assert!(d.join(".git").exists());
    assert!(g.text().contains("All clean"), "{}", g.text());
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn panels_have_no_refresh_button_and_refresh_by_themselves() {
    for key in ["git/main", "docker/main", "agents/main"] {
        let d = repo("norefresh");
        let mut g = Driver::new(d.to_str().unwrap(), key);
        g.open();
        let p = g.host.panels().into_iter().find(|p| p.key == key).unwrap();
        assert!(p.refresh_ms > 0, "{key} atualiza sozinho");
        let tree = g.tree().to_string().to_lowercase();
        assert!(!tree.contains("refresh"), "{key} sem botão atualizar");
        std::fs::remove_dir_all(d).unwrap();
    }
}

/// O PATH é do processo inteiro: um teste que o troca por vez.
#[cfg(unix)]
static ONE_PATH: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(unix)]
fn fake_docker(dir: &Path, running: &std::sync::Arc<std::sync::Mutex<()>>) -> PathBuf {
    let _ = running;
    use std::os::unix::fs::PermissionsExt;
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let state = dir.join("state");
    std::fs::write(&state, "running").unwrap();
    let script = format!(r#"#!/bin/sh
S="{state}"
case "$1" in
  ps) if [ "$(cat $S)" = running ]; then
        echo '{{"ID":"c1","Names":"web","Image":"nginx:1","State":"running","Status":"Up 2 hours","Ports":"0.0.0.0:80->80/tcp"}}'
      fi
      echo '{{"ID":"c2","Names":"db","Image":"postgres:16","State":"exited","Status":"Exited (0) 1 day ago","Ports":""}}';;
  images) echo '{{"ID":"i1","Repository":"nginx","Tag":"1","Size":"187MB","CreatedSince":"2 weeks ago"}}'
          echo '{{"ID":"i2","Repository":"redis","Tag":"7","Size":"40MB","CreatedSince":"1 month ago"}}';;
  stats) echo '{{"Name":"web","CPUPerc":"0.50%","MemUsage":"12MiB / 1GiB"}}';;
  stop) echo stopped > $S;;
  start) echo running > $S;;
  logs) echo "linha de log de $4";;
  rm) echo removido >&2; exit 1;;
  *) echo "uso: $@" >&2; exit 2;;
esac
"#, state = state.display());
    let f = bin.join("docker");
    std::fs::write(&f, script).unwrap();
    std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755)).unwrap();
    bin
}

#[cfg(unix)]
#[test]
fn docker_panel_lists_running_and_stopped_containers_images_logs_and_errors() {
    let d = tmpdir("docker");
    let bin = fake_docker(&d, &Default::default());
    let _one = ONE_PATH.lock().unwrap_or_else(|e| e.into_inner());
    let old = std::env::var("PATH").unwrap_or_default();
    std::env::set_var("PATH", format!("{}:{old}", bin.display()));
    let mut g = Driver::new(d.to_str().unwrap(), "docker/main");
    g.open();
    let t = g.text();
    assert!(t.contains("web") && t.contains("nginx:1") && t.contains("db") && t.contains("postgres:16"), "{t}");
    let tree = g.tree().to_string();
    assert!(tree.contains("1 running") && tree.contains("CPU 0.50%") && tree.contains("12MiB"), "{tree}");

    g.act("stop", json!("web"));
    assert!(g.tree().to_string().contains("0 running"));
    g.act("start", json!("web"));
    assert!(g.tree().to_string().contains("1 running"));

    g.act("logs", json!("web"));
    assert!(g.text().contains("linha de log de web"), "{}", g.text());
    g.act("closeLogs", Value::Null);
    assert!(!g.text().contains("linha de log"));

    g.act("tab", json!({"tab": "images"}));
    let t = g.text();
    assert!(t.contains("nginx") && t.contains("redis") && t.contains("187MB"), "{t}");
    assert!(g.tree().to_string().contains("in use"), "imagem do container rodando marcada");

    g.act("tab", json!({"tab": "containers"}));
    g.act("rm", json!("db"));
    assert!(g.text().contains("removido"), "erro do docker aparece: {}", g.text());
    std::env::set_var("PATH", old);
    std::fs::remove_dir_all(d).unwrap();
}

/// Um docker que responde com o conteúdo de `ps`, `images`, `logs`…, ou falha com o de `fail`.
#[cfg(unix)]
fn scripted_docker(name: &str) -> (PathBuf, impl Fn(&str, &str)) {
    use std::os::unix::fs::PermissionsExt;
    let d = tmpdir(name);
    let f = d.join("docker");
    std::fs::write(&f, format!("#!/bin/sh\ncd '{}'\n[ -f fail ] && {{ cat fail >&2; exit 1; }}\n[ -f \"$1\" ] && cat \"$1\"\nexit 0\n", d.display())).unwrap();
    std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755)).unwrap();
    let dir = d.clone();
    (d, move |file: &str, text: &str| std::fs::write(dir.join(file), text).unwrap())
}

#[cfg(unix)]
#[test]
fn docker_in_the_situations_of_a_real_machine() {
    let (d, put) = scripted_docker("docker-real");
    let _one = ONE_PATH.lock().unwrap_or_else(|e| e.into_inner());
    let old = std::env::var("PATH").unwrap_or_default();
    std::env::set_var("PATH", format!("{}:{old}", d.display()));
    let ctr = |name: &str, image: &str, state: &str| format!("{}\n", json!({"ID": "x", "Names": name, "Image": image, "State": state, "Status": state, "Ports": ""}));
    let img = |repo: &str, id: &str| format!("{}\n", json!({"ID": id, "Repository": repo, "Tag": "latest", "Size": "1MB", "CreatedSince": "now"}));

    let mut g = Driver::new(d.to_str().unwrap(), "docker/main");
    g.host.set_root(None);
    g.open();
    assert!(g.text().contains("Open a folder"), "sem pasta não fica carregando para sempre: {}", g.text());
    g.host.set_root(Some(d.to_str().unwrap().into()));
    put("fail", "permission denied while trying to connect to the Docker daemon socket");
    g.host.tick_now("docker/main"); g.pump();
    assert!(g.text().contains("no permission"), "{}", g.text());
    put("fail", "failed to connect to the docker API at unix:///var/run/docker.sock");
    g.host.tick_now("docker/main"); g.pump();
    assert!(g.text().contains("not running"), "{}", g.text());
    std::fs::remove_file(d.join("fail")).unwrap();

    // nada rodando: não mede consumo, que custa uns 2 s de trabalho do Docker
    put("ps", &ctr("db", "postgres", "exited"));
    put("images", &(img("postgres", "i1") + &img("redis", "i2")));
    g.execs.clear();
    g.host.tick_now("docker/main"); g.pump();
    assert!(g.text().contains("db") && !g.execs.iter().any(|e| e.contains("stats")), "{:?}", g.execs);
    g.act("tab", json!({"tab": "images"}));
    assert_eq!(g.tree().to_string().matches("\"in use\"").count(), 1, "postgres é postgres:latest");
    g.act("tab", json!({"tab": "containers"}));

    put("ps", &(ctr("a,web/apelido", "x", "paused") + &ctr("loop", "x", "restarting")));
    g.host.tick_now("docker/main"); g.pump();
    let t = g.tree().to_string();
    assert!(t.contains("\"unpause\"") && t.contains("\"title\":\"a\"") && !t.contains("\"action\":\"rm\"") && !t.contains("\"action\":\"start\""), "{t}");

    put("logs", &format!("{}\u{1b}[31mvermelho\u{1b}[0m fim", "x".repeat(300_000)));
    g.act("logs", json!("a"));
    let t = g.text();
    assert!(t.contains("vermelho fim") || g.tree().to_string().contains("vermelho fim"), "sem códigos de cor");
    assert!(g.tree().to_string().len() < 150_000, "log enorme é cortado");
    g.act("rm", json!("a"));
    assert!(!g.tree().to_string().contains("vermelho"), "o log some com o container");
    assert!(g.errors.is_empty(), "{:?}", g.errors);
    std::env::set_var("PATH", old);
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn docker_missing_is_reported_gracefully() {
    let d = tmpdir("nodocker");
    let h = host_with(
        r#"{"id":"dk","name":"D","permissions":{"exec":["docker-que-nao-existe"],"workspace":"read","ui":["panel"]},"modifies":["x"]}"#,
        "ced.ui.registerPanel({id:'p',title:'D',render:function(){return ced.text('ok')}}); ced.exec('docker-que-nao-existe',[]).then(function(r){ globalThis.__ok = r.ok; globalThis.__err = r.stderr; });",
        d.to_str().unwrap());
    let mut d2 = Driver { host: h, inputs: HashMap::new(), status: vec![], errors: vec![], key: "dk/p".into(), execs: vec![] };
    d2.pump();
    let c = d2.host.ctx_of("dk").unwrap();
    assert_eq!(call_str(c, "String(globalThis.__ok)").unwrap(), "false");
    assert!(call_str(c, "globalThis.__err").unwrap().contains("could not run"));
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn exec_times_out_and_caps_output() {
    let d = tmpdir("exectimeout");
    {
        let (wait, n): (_, &[&str]) = if cfg!(windows) { ("ping", &["-n", "6", "127.0.0.1"]) } else { ("sleep", &["5"]) };
        let t = std::time::Instant::now();
        let r = run_exec(wait, &n.iter().map(|s| s.to_string()).collect::<Vec<_>>(), d.to_str().unwrap(), Duration::from_millis(200));
        assert!(t.elapsed() < Duration::from_secs(4), "o programa foi encerrado");
        assert_eq!(r["timedOut"], json!(true));
        assert_eq!(r["ok"], json!(false));
        std::fs::write(d.join("big.txt"), "a".repeat(5_000_000)).unwrap();
        let (show, a): (_, &[&str]) = if cfg!(windows) { ("cmd", &["/d", "/c", "type", "big.txt"]) } else { ("cat", &["big.txt"]) };
        let r = run_exec(show, &a.iter().map(|s| s.to_string()).collect::<Vec<_>>(), d.to_str().unwrap(), Duration::from_secs(20));
        assert_eq!(r["stdout"].as_str().unwrap().len(), 2 * 1024 * 1024, "{}", r["stderr"]);
    }
    std::fs::remove_dir_all(d).unwrap();
}
