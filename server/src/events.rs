//! Events after a command is committed (docs/007). Every journal entry becomes one event.
//! Nobody listens yet: real-time delivery (stage 4) and rules and processes (stage 5)
//! will subscribe here.

use serde::Serialize;
use std::sync::Arc;
use tokio::sync::broadcast;

#[derive(Clone, Debug, Serialize)]
pub struct Event {
    pub workspace_id: String,
    pub seq: i64,
    pub entity: &'static str,
    pub entity_id: String,
    pub collection_id: Option<String>,
    pub op: &'static str,
}

/// Slow subscribers lose the oldest events and catch up from the journal by `seq`.
const CAPACITY: usize = 4096;

pub struct Bus {
    tx: broadcast::Sender<Arc<Event>>,
}

impl Bus {
    pub fn new() -> Self {
        let (tx, _) = broadcast::channel(CAPACITY);
        Bus { tx }
    }

    pub fn publish(&self, events: Vec<Event>) {
        for e in events {
            // An error only means nobody is subscribed.
            let _ = self.tx.send(Arc::new(e));
        }
    }

    #[cfg(test)]
    pub fn subscribe(&self) -> broadcast::Receiver<Arc<Event>> {
        self.tx.subscribe()
    }
}
