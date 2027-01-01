//! Processos no Windows: quem abriu quem, se ainda vivem e com que linha de comando. Faz o papel do /proc.
#![cfg(windows)]
use std::ffi::c_void;

type Handle = *mut c_void;
const INVALID: Handle = -1isize as Handle;
const SNAP_PROCESS: u32 = 2;
const QUERY: u32 = 0x1000; // PROCESS_QUERY_LIMITED_INFORMATION
const STILL_ACTIVE: u32 = 259;
const COMMAND_LINE: u32 = 60; // ProcessCommandLineInformation

#[repr(C)]
struct Entry { size: u32, usage: u32, pid: u32, heap: usize, module: u32, threads: u32, parent: u32, priority: i32, flags: u32, name: [u16; 260] }

#[link(name = "kernel32")]
extern "system" {
    fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> Handle;
    fn Process32FirstW(h: Handle, e: *mut Entry) -> i32;
    fn Process32NextW(h: Handle, e: *mut Entry) -> i32;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
    fn GetExitCodeProcess(h: Handle, code: *mut u32) -> i32;
    fn GetProcessTimes(h: Handle, created: *mut u64, ended: *mut u64, kernel: *mut u64, user: *mut u64) -> i32;
    fn CloseHandle(h: Handle) -> i32;
    fn SetConsoleCtrlHandler(f: *const c_void, add: i32) -> i32;
}
#[link(name = "ntdll")]
extern "system" { fn NtQueryInformationProcess(h: Handle, class: u32, out: *mut c_void, size: u32, used: *mut u32) -> i32; }

/// Fecha sozinho.
struct Open(Handle);
impl Open {
    // SAFETY (em todo o bloco): as chamadas só recebem o identificador aberto aqui e ponteiros para variáveis locais.
    fn process(pid: u32) -> Option<Open> { let h = unsafe { OpenProcess(QUERY, 0, pid) }; (!h.is_null()).then_some(Open(h)) }
    fn running(&self) -> bool { let mut c = 0; unsafe { GetExitCodeProcess(self.0, &mut c) != 0 && c == STILL_ACTIVE } }
    fn created(&self) -> Option<u64> { let (mut a, mut b, mut c, mut d) = (0, 0, 0, 0); (unsafe { GetProcessTimes(self.0, &mut a, &mut b, &mut c, &mut d) } != 0).then_some(a) }
}
impl Drop for Open { fn drop(&mut self) { unsafe { CloseHandle(self.0); } } }

#[derive(Debug, Clone, PartialEq)]
pub struct Process { pub pid: u32, pub parent: u32, pub name: String }

pub fn all() -> Vec<Process> {
    let mut out = Vec::new();
    // SAFETY: `e` tem o tamanho que declara em `size` e vale durante as chamadas.
    unsafe {
        let h = CreateToolhelp32Snapshot(SNAP_PROCESS, 0);
        if h == INVALID { return out; }
        let h = Open(h);
        let mut e: Entry = std::mem::zeroed();
        e.size = std::mem::size_of::<Entry>() as u32;
        let mut more = Process32FirstW(h.0, &mut e);
        while more != 0 {
            let n = e.name.iter().position(|c| *c == 0).unwrap_or(e.name.len());
            out.push(Process { pid: e.pid, parent: e.parent, name: String::from_utf16_lossy(&e.name[..n]) });
            more = Process32NextW(h.0, &mut e);
        }
    }
    out
}

/// Quem abre o Ced em segundo plano pode passar a ordem de ignorar o Ctrl+C, que seguiria para os programas do terminal.
/// SAFETY: sem função, a chamada só liga ou desliga essa ordem.
pub fn hear_ctrl_c() { unsafe { SetConsoleCtrlHandler(std::ptr::null(), 0) }; }

pub fn alive(pid: u32) -> bool { Open::process(pid).is_some_and(|p| p.running()) }

/// O Windows reaproveita números: só é filho quem nasceu depois do pai.
fn born_after(child: u32, parent: u32) -> bool {
    let at = |p| Open::process(p).and_then(|p| p.created());
    matches!((at(child), at(parent)), (Some(c), Some(p)) if c >= p)
}

/// Quem abriu este processo, quem abriu aquele…, do mais próximo ao mais distante.
pub fn ancestors() -> Vec<Process> {
    let all = all();
    let (mut pid, mut out) = (std::process::id(), Vec::<Process>::new());
    while out.len() < 30 {
        let Some(up) = all.iter().find(|p| p.pid == pid).map(|p| p.parent) else { break };
        let Some(p) = all.iter().find(|p| p.pid == up && up != 0 && up != pid) else { break };
        if !born_after(pid, up) { break; }
        pid = up;
        out.push(p.clone());
    }
    out
}

/// O texto que abriu o processo; vazio se o sistema não deixa ver.
fn command_line(pid: u32) -> String {
    let Some(p) = Open::process(pid) else { return String::new() };
    // u64: alinhado para o cabeçalho (tamanhos e ponteiro), que vem seguido do texto
    let mut buf = vec![0u64; 8 * 1024 + 2];
    let bytes = (buf.len() * 8) as u32;
    let mut used = 0;
    // SAFETY: o sistema escreve no máximo `bytes` em `buf`.
    if unsafe { NtQueryInformationProcess(p.0, COMMAND_LINE, buf.as_mut_ptr().cast(), bytes, &mut used) } < 0 { return String::new(); }
    let head = if cfg!(target_pointer_width = "64") { 8 } else { 4 };
    let len = (buf[0] & 0xFFFF) as usize / 2;
    let text: Vec<u16> = buf[head / 4..].iter().flat_map(|x| [*x as u16, (*x >> 16) as u16, (*x >> 32) as u16, (*x >> 48) as u16]).take(len).collect();
    String::from_utf16_lossy(&text).trim().to_string()
}

/// O que roda diretamente sob `pid`. A janela de console que o próprio sistema abre não conta.
pub fn children(pid: u32) -> Vec<String> {
    all().into_iter().filter(|p| p.parent == pid && p.pid != pid && !["conhost.exe", "openconsole.exe"].contains(&p.name.to_lowercase().as_str()))
        .filter(|p| alive(p.pid) && born_after(p.pid, pid))
        .map(|p| Some(command_line(p.pid)).filter(|c| !c.is_empty()).unwrap_or(p.name)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    #[test]
    fn a_child_is_seen_while_it_runs() {
        let mut c = Command::new("ping").args(["-n", "30", "127.0.0.1"]).stdout(Stdio::null()).spawn().unwrap();
        let me = std::process::id();
        let mine = || children(me).iter().any(|l| l.to_lowercase().contains("ping") && l.contains("-n 30"));
        assert!(mine() && alive(c.id()), "{:?}", children(me));
        c.kill().unwrap();
        c.wait().unwrap();
        assert!(!mine() && !alive(c.id()), "encerrado não conta");
        assert!(!alive(0xFFFF_FFF0) && children(0xFFFF_FFF0).is_empty());
    }

    #[test]
    fn the_one_who_opened_this_process_comes_first() {
        let up = ancestors();
        let parent = all().into_iter().find(|p| p.pid == std::process::id()).unwrap().parent;
        assert!(alive(std::process::id()));
        if alive(parent) { assert_eq!(up.first().map(|p| p.pid), Some(parent)); }
        assert!(up.iter().all(|p| p.pid != std::process::id()));
    }
}
