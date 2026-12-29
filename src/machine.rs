//! Uso da CPU, temperatura da CPU e memória livre, lidos do próprio sistema (Linux: /proc e /sys).
//! Onde não dá para ler, o valor fica ausente e nada é mostrado.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const EVERY: Duration = Duration::from_secs(2);
/// O uso da CPU é a diferença entre duas leituras: a segunda vem logo.
pub const FIRST: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Reading {
    /// 0 a 100
    pub cpu: Option<f32>,
    /// Graus Celsius
    pub temp: Option<f32>,
    /// (livre para os programas, total), em bytes
    pub memory: Option<(u64, u64)>,
}

struct Meter { proc: PathBuf, sys: PathBuf, sensor: Option<PathBuf>, last: Option<(u64, u64)>, at: Option<Instant>, now: Reading }

/// Última leitura; relê só quando já passou tempo suficiente.
pub fn now() -> Reading {
    thread_local!(static METER: RefCell<Meter> = RefCell::new(Meter::new("/proc".into(), "/sys/class".into())));
    METER.with_borrow_mut(|m| {
        let wait = if m.now.cpu.is_none() { FIRST } else { EVERY };
        if m.at.is_none_or(|t| t.elapsed() >= wait) { m.at = Some(Instant::now()); m.read(); }
        m.now
    })
}

fn text(p: &Path) -> Option<String> { std::fs::read_to_string(p).ok() }

/// (ocupado, total) desde que a máquina ligou. Esperar o disco conta como parado.
fn cpu_time(stat: &str) -> Option<(u64, u64)> {
    let v: Vec<u64> = stat.lines().next()?.strip_prefix("cpu ")?.split_whitespace().take(8).filter_map(|x| x.parse().ok()).collect();
    let total: u64 = v.iter().sum();
    (v.len() >= 4).then(|| (total - v[3] - v.get(4).unwrap_or(&0), total))
}

/// "Disponível" inclui o que o sistema usa de cache e devolve quando um programa precisa.
fn memory(info: &str) -> Option<(u64, u64)> {
    let kb = |k: &str| info.lines().find_map(|l| l.strip_prefix(k))?.split_whitespace().next()?.parse::<u64>().ok();
    Some((kb("MemAvailable:")? * 1024, kb("MemTotal:")? * 1024))
}

fn degrees(p: &Path) -> Option<f32> { text(p)?.trim().parse::<f32>().ok().map(|x| x / 1000.0).filter(|x| (1.0..150.0).contains(x)) }

fn children(p: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).collect();
    v.sort();
    v
}

/// O sensor do processador: Intel, AMD ou, em placas ARM, a zona térmica da CPU.
fn sensor(sys: &Path) -> Option<PathBuf> {
    for h in children(&sys.join("hwmon")) {
        let name = text(&h.join("name")).unwrap_or_default();
        if !["coretemp", "k10temp", "zenpower", "cpu_thermal"].contains(&name.trim()) { continue; }
        let inputs: Vec<PathBuf> = children(&h).into_iter().filter(|p| p.file_name().is_some_and(|n| { let n = n.to_string_lossy(); n.starts_with("temp") && n.ends_with("_input") })).collect();
        let whole = |p: &&PathBuf| text(Path::new(&p.to_string_lossy().replace("_input", "_label"))).is_some_and(|l| l.starts_with("Package") || l.starts_with("Tctl") || l.starts_with("Tdie"));
        if let Some(p) = inputs.iter().find(whole).or(inputs.first()) { return Some(p.clone()); }
    }
    children(&sys.join("thermal")).into_iter().find(|z| text(&z.join("type")).is_some_and(|k| k.starts_with("x86_pkg_temp") || k.starts_with("cpu"))).map(|z| z.join("temp"))
}

impl Meter {
    fn new(proc: PathBuf, sys: PathBuf) -> Meter { Meter { proc, sys, sensor: None, last: None, at: None, now: Reading::default() } }

    fn read(&mut self) {
        let time = text(&self.proc.join("stat")).and_then(|s| cpu_time(&s));
        if let (Some((b0, t0)), Some((b1, t1))) = (self.last, time) {
            if t1 > t0 { self.now.cpu = Some((b1.saturating_sub(b0) as f32 * 100.0 / (t1 - t0) as f32).clamp(0.0, 100.0)); }
        }
        self.last = time;
        self.now.memory = text(&self.proc.join("meminfo")).and_then(|s| memory(&s));
        if self.sensor.is_none() { self.sensor = sensor(&self.sys); }
        self.now.temp = self.sensor.as_deref().and_then(degrees);
        // o sensor pode mudar de lugar depois de suspender
        if self.now.temp.is_none() { self.sensor = None; }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(p: PathBuf, s: &str) { std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(p, s).unwrap(); }

    fn fake(name: &str) -> (PathBuf, Meter) {
        let d = std::env::temp_dir().join(format!("ced-machine-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        (d.clone(), Meter::new(d.join("proc"), d.join("sys")))
    }

    #[test]
    fn cpu_is_the_difference_between_two_readings() {
        let (d, mut m) = fake("cpu");
        write(d.join("proc/stat"), "cpu  100 0 100 700 100 0 0 0 0 0\ncpu0 1 1 1 1\n");
        write(d.join("proc/meminfo"), "MemTotal:       16000 kB\nMemFree:  1 kB\nMemAvailable:   4000 kB\n");
        m.read();
        assert_eq!((m.now.cpu, m.now.temp, m.now.memory), (None, None, Some((4000 * 1024, 16000 * 1024))));
        write(d.join("proc/stat"), "cpu  130 0 120 740 110 0 0 0 9 9\n");
        m.read();
        assert_eq!(m.now.cpu, Some(50.0));
        write(d.join("proc/stat"), "estranho");
        m.read();
        assert_eq!(m.now.cpu, Some(50.0));
    }

    #[test]
    fn finds_the_processor_sensor_among_others() {
        let (d, mut m) = fake("temp");
        write(d.join("sys/hwmon/hwmon0/name"), "acpitz\n");
        write(d.join("sys/hwmon/hwmon0/temp1_input"), "27800\n");
        write(d.join("sys/hwmon/hwmon1/name"), "coretemp\n");
        write(d.join("sys/hwmon/hwmon1/temp1_input"), "50000\n");
        write(d.join("sys/hwmon/hwmon1/temp2_input"), "64000\n");
        write(d.join("sys/hwmon/hwmon1/temp2_label"), "Package id 0\n");
        write(d.join("sys/thermal/thermal_zone0/type"), "x86_pkg_temp\n");
        write(d.join("sys/thermal/thermal_zone0/temp"), "63000\n");
        m.read();
        assert_eq!(m.now.temp, Some(64.0));
        std::fs::remove_dir_all(d.join("sys/hwmon")).unwrap();
        m.read();
        assert_eq!(m.now.temp, None);
        m.read();
        assert_eq!(m.now.temp, Some(63.0), "procura outro sensor");
    }

    #[test]
    #[ignore = "lê esta máquina e mede o custo"]
    fn this_machine() {
        let mut m = Meter::new("/proc".into(), "/sys/class".into());
        m.read();
        std::thread::sleep(FIRST);
        m.read();
        let t = Instant::now();
        for _ in 0..200 { m.read(); }
        println!("{:?}; {:?} por leitura", m.now, t.elapsed() / 200);
    }
}
