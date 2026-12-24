//! Real time (docs/019): who follows which workspace, and getting committed changes to
//! them.
//!
//! - One [`hub`] task per workspace someone follows. It reads new journal entries once,
//!   filters them for each follower (`commands::feed`) and sends the result.
//! - The dispatcher listens to the event bus and wakes the hub of the workspace.
//!   Hubs always read from the journal by number, so a missed or late wake-up only
//!   delays delivery, it never loses or reorders anything.
//! - Connections (`routes::api::live`) join and leave hubs.

mod hub;

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Once};
use tokio::sync::{broadcast, mpsc};

use crate::commands::{Caller, Env};
use crate::db::Db;
use crate::events::Bus;
use crate::locks::Lock;

/// Open connections of one person at most.
pub const MAX_CONNECTIONS_PER_USER: usize = 20;
/// Messages waiting for one connection; a follower this far behind is dropped and
/// catches up when it subscribes again.
pub const QUEUE: usize = 256;

/// Someone who starts following a workspace.
pub struct Joiner {
    pub id: u64,
    pub caller: Caller,
    /// The last journal number the client has.
    pub since: i64,
    /// Where the follower's messages go.
    pub tx: mpsc::Sender<Out>,
}

/// A message for a follower, JSON text.
pub enum Out {
    Message(String),
    /// The subscription ends with this one (`gone`, `reset`).
    Last(String),
}

enum ToHub {
    Join(Joiner),
    Leave(u64),
    /// Something was committed in the workspace.
    Wake,
    /// A lock was taken (`true`) or ended.
    Lock(Lock, bool),
    /// A message for one person's connections only: (user, message).
    Personal(String, String),
}

pub struct Live {
    db: Arc<Db>,
    env: Env,
    bus: Arc<Bus>,
    hubs: Mutex<HashMap<String, mpsc::UnboundedSender<ToHub>>>,
    connections: Mutex<HashMap<String, usize>>,
    next_id: AtomicU64,
    started: Once,
}

/// Holds one of a person's connection places; gives it back when dropped.
pub struct Connection {
    live: Arc<Live>,
    user: String,
}

impl Drop for Connection {
    fn drop(&mut self) {
        let mut map = guard(&self.live.connections);
        if let Some(n) = map.get_mut(&self.user) {
            *n -= 1;
            if *n == 0 {
                map.remove(&self.user);
            }
        }
    }
}

fn guard<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Live {
    pub fn new(db: Arc<Db>, env: Env, bus: Arc<Bus>) -> Arc<Self> {
        Arc::new(Live {
            db,
            env,
            bus,
            hubs: Mutex::default(),
            connections: Mutex::default(),
            next_id: AtomicU64::new(1),
            started: Once::new(),
        })
    }

    /// A place for one more connection of this person, unless they have too many.
    pub fn connect(self: &Arc<Self>, user: &str) -> Option<Connection> {
        let mut map = guard(&self.connections);
        let n = map.entry(user.to_string()).or_default();
        if *n >= MAX_CONNECTIONS_PER_USER {
            return None;
        }
        *n += 1;
        Some(Connection {
            live: self.clone(),
            user: user.to_string(),
        })
    }

    pub fn next_id(&self) -> u64 {
        self.next_id.fetch_add(1, Ordering::Relaxed)
    }

    /// Start following `ws`. The hub answers on `j.tx`; if it drops the sender, the
    /// subscription ended and the client should subscribe again.
    pub fn join(self: &Arc<Self>, ws: &str, j: Joiner) {
        self.start();
        let mut hubs = guard(&self.hubs);
        let mut msg = ToHub::Join(j);
        if let Some(tx) = hubs.get(ws) {
            match tx.send(msg) {
                Ok(()) => return,
                Err(mpsc::error::SendError(back)) => msg = back,
            }
        }
        let (tx, rx) = mpsc::unbounded_channel();
        let _ = tx.send(msg);
        hubs.insert(ws.to_string(), tx);
        tokio::spawn(hub::Hub::new(self.clone(), ws.to_string()).run(rx));
    }

    pub fn leave(&self, ws: &str, id: u64) {
        if let Some(tx) = guard(&self.hubs).get(ws) {
            let _ = tx.send(ToHub::Leave(id));
        }
    }

    /// Tell the followers of `ws` that a lock was taken or ended.
    pub fn lock_changed(&self, ws: &str, lock: Lock, held: bool) {
        if let Some(tx) = guard(&self.hubs).get(ws) {
            let _ = tx.send(ToHub::Lock(lock, held));
        }
    }

    /// Tell one person something that is theirs alone (their stopwatch), in every
    /// workspace they follow: the top bar shows it on every screen.
    pub fn personal(&self, user: &str, msg: String) {
        for tx in guard(&self.hubs).values() {
            let _ = tx.send(ToHub::Personal(user.to_string(), msg.clone()));
        }
    }

    fn wake(&self, ws: &str) {
        if let Some(tx) = guard(&self.hubs).get(ws) {
            let _ = tx.send(ToHub::Wake);
        }
    }

    fn wake_all(&self) {
        for tx in guard(&self.hubs).values() {
            let _ = tx.send(ToHub::Wake);
        }
    }

    /// A hub with no followers ends, unless a message for it is already waiting.
    /// Messages are sent under the same lock, so none can slip in between.
    fn release(&self, ws: &str, rx: &mpsc::UnboundedReceiver<ToHub>) -> bool {
        let mut hubs = guard(&self.hubs);
        if !rx.is_empty() {
            return false;
        }
        hubs.remove(ws);
        true
    }

    /// The dispatcher starts with the first follower: until then nobody is waiting.
    fn start(self: &Arc<Self>) {
        self.started.call_once(|| {
            let rx = self.bus.subscribe();
            tokio::spawn(dispatch(Arc::downgrade(self), rx));
            tokio::spawn(sweep(Arc::downgrade(self)));
        });
    }
}

async fn dispatch(
    live: std::sync::Weak<Live>,
    mut rx: broadcast::Receiver<Arc<crate::events::Event>>,
) {
    loop {
        let got = rx.recv().await;
        let Some(live) = live.upgrade() else { return };
        match got {
            Ok(e) => live.wake(&e.workspace_id),
            // Hubs read from the journal, so waking every one of them is enough.
            Err(broadcast::error::RecvError::Lagged(_)) => live.wake_all(),
            Err(broadcast::error::RecvError::Closed) => return,
        }
    }
}

/// How often run-out locks are looked for: a lease is 30 s, so this is close enough.
const SWEEP_EVERY: std::time::Duration = std::time::Duration::from_secs(5);

/// Locks whose holder went away run out; their followers are told.
async fn sweep(live: std::sync::Weak<Live>) {
    let mut tick = tokio::time::interval(SWEEP_EVERY);
    loop {
        tick.tick().await;
        let Some(live) = live.upgrade() else { return };
        for e in live.env.locks.sweep(crate::db::now_ms()) {
            live.lock_changed(&e.workspace, e.lock, false);
        }
    }
}

#[cfg(test)]
mod tests;
