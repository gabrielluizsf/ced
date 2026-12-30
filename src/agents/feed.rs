//! Mantém o retrato dos agentes atualizado numa thread, só enquanto alguém estiver olhando.

use super::files::now_ms;
use super::scan::World;
use super::Snapshot;
use crate::tasks::store::Store;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub type Wake = Arc<dyn Fn() + Send + Sync>;

const EVERY: Duration = Duration::from_millis(1000);

#[derive(Default)]
struct Shared { snap: Mutex<Arc<Snapshot>>, version: AtomicU64 }

#[derive(Default)]
pub struct Feed { shared: Arc<Shared>, stop: Mutex<Option<Sender<()>>>, wake: Mutex<Option<Wake>> }

impl Shared {
    fn publish(&self, s: Snapshot) -> bool {
        let mut cur = self.snap.lock().unwrap_or_else(|e| e.into_inner());
        // a primeira leitura conta mesmo vazia: a tela sai do "carregando"
        if **cur == s && self.version.load(Ordering::Acquire) > 0 { return false; }
        *cur = Arc::new(s);
        self.version.fetch_add(1, Ordering::AcqRel);
        true
    }
}

impl Feed {
    pub fn set_wake(&self, w: Wake) { *self.wake.lock().unwrap_or_else(|e| e.into_inner()) = Some(w); }
    pub fn snapshot(&self) -> Arc<Snapshot> { self.shared.snap.lock().unwrap_or_else(|e| e.into_inner()).clone() }
    /// Muda a cada retrato novo; 0 = ainda não leu nada.
    pub fn version(&self) -> u64 { self.shared.version.load(Ordering::Acquire) }

    #[cfg(test)]
    pub fn set(&self, s: Snapshot) { self.shared.publish(s); }

    pub fn start(&self) {
        let mut stop = self.stop.lock().unwrap_or_else(|e| e.into_inner());
        if stop.is_some() { return; }
        let (tx, rx) = channel();
        *stop = Some(tx);
        let (shared, wake) = (self.shared.clone(), self.wake.lock().unwrap_or_else(|e| e.into_inner()).clone());
        std::thread::spawn(move || {
            let mut world = World::local();
            let tasks = Store::local();
            loop {
                let mut snap = Snapshot { tasks: tasks.recent(now_ms()), names: tasks.agent_names(), ..world.refresh(now_ms()) };
                super::finished::hide(&mut snap, &tasks.finished_sessions());
                if shared.publish(snap) { if let Some(w) = &wake { w(); } }
                if !matches!(rx.recv_timeout(EVERY), Err(RecvTimeoutError::Timeout)) { return; }
            }
        });
    }

    /// Soltar o canal encerra a thread.
    pub fn stop(&self) { self.stop.lock().unwrap_or_else(|e| e.into_inner()).take(); }
}
