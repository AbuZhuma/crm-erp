//! Edit locks (docs/019): one person changes one object at a time.
//!
//! A lock is a lease of [`LEASE_MS`], renewed while the person stays in the object.
//! Locks live in memory: a lease is short and the server is one process, so a restart
//! simply releases them all, as a lost connection would. Rules (who may take, who may
//! break, what a lock blocks) are in `commands::locks`; this is only the table.

use serde::Serialize;
use std::collections::HashMap;
use std::sync::Mutex;

/// How long a lock holds without being renewed.
pub const LEASE_MS: i64 = 30_000;
/// At most this many locks per workspace: far above what people hold by hand.
pub const MAX_PER_WORKSPACE: usize = 10_000;

/// What can be locked: a record, or a section in the builder (its pages, blocks and
/// the forms of its collections).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Record,
    Section,
}

impl Kind {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "record" => Some(Kind::Record),
            "section" => Some(Kind::Section),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Lock {
    pub id: String,
    pub entity: Kind,
    pub entity_id: String,
    /// The member holding it.
    pub holder: String,
    #[serde(serialize_with = "crate::db::ts::serialize")]
    pub since: i64,
    #[serde(serialize_with = "crate::db::ts::serialize")]
    pub expires_at: i64,
}

/// A lock that ended: released, broken or expired.
#[derive(Clone, Debug)]
pub struct Ended {
    pub workspace: String,
    pub lock: Lock,
}

type Key = (Kind, String);

#[derive(Default)]
pub struct Table {
    by_workspace: Mutex<HashMap<String, HashMap<Key, Lock>>>,
}

/// Why taking a lock did not work.
pub enum Refused {
    /// Someone else holds it.
    Held(Lock),
    Full,
}

impl Table {
    fn with<T>(&self, f: impl FnOnce(&mut HashMap<String, HashMap<Key, Lock>>) -> T) -> T {
        let mut map = self.by_workspace.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut map)
    }

    /// The live lock on an object, if any.
    pub fn find(&self, ws: &str, kind: Kind, id: &str, now: i64) -> Option<Lock> {
        self.with(|m| {
            m.get(ws)?
                .get(&(kind, id.to_string()))
                .filter(|l| l.expires_at > now)
                .cloned()
        })
    }

    /// Take the lock for `member`, or renew it if they hold it already.
    pub fn take(
        &self,
        ws: &str,
        kind: Kind,
        id: &str,
        member: &str,
        now: i64,
    ) -> Result<Lock, Refused> {
        self.with(|m| {
            let locks = m.entry(ws.to_string()).or_default();
            let key = (kind, id.to_string());
            if let Some(l) = locks.get_mut(&key).filter(|l| l.expires_at > now) {
                if l.holder != member {
                    return Err(Refused::Held(l.clone()));
                }
                l.expires_at = now + LEASE_MS;
                return Ok(l.clone());
            }
            if locks.len() >= MAX_PER_WORKSPACE {
                locks.retain(|_, l| l.expires_at > now);
                if locks.len() >= MAX_PER_WORKSPACE {
                    return Err(Refused::Full);
                }
            }
            let lock = Lock {
                id: crate::db::new_id(),
                entity: kind,
                entity_id: id.to_string(),
                holder: member.to_string(),
                since: now,
                expires_at: now + LEASE_MS,
            };
            locks.insert(key, lock.clone());
            Ok(lock)
        })
    }

    /// A live lock by its ID.
    pub fn get(&self, ws: &str, lock_id: &str, now: i64) -> Option<Lock> {
        self.with(|m| {
            m.get(ws)?
                .values()
                .find(|l| l.id == lock_id && l.expires_at > now)
                .cloned()
        })
    }

    /// Renew a live lock; `None` if it is gone.
    pub fn renew(&self, ws: &str, lock_id: &str, now: i64) -> Option<Lock> {
        self.with(|m| {
            let l = m
                .get_mut(ws)?
                .values_mut()
                .find(|l| l.id == lock_id && l.expires_at > now)?;
            l.expires_at = now + LEASE_MS;
            Some(l.clone())
        })
    }

    /// Remove a lock; the caller checked who may.
    pub fn remove(&self, ws: &str, lock_id: &str) -> Option<Lock> {
        self.with(|m| {
            let locks = m.get_mut(ws)?;
            let key = locks.iter().find(|(_, l)| l.id == lock_id)?.0.clone();
            let gone = locks.remove(&key);
            if locks.is_empty() {
                m.remove(ws);
            }
            gone
        })
    }

    /// Live locks of a workspace.
    pub fn list(&self, ws: &str, now: i64) -> Vec<Lock> {
        self.with(|m| {
            m.get(ws).map_or_else(Vec::new, |locks| {
                let mut all: Vec<Lock> = locks
                    .values()
                    .filter(|l| l.expires_at > now)
                    .cloned()
                    .collect();
                all.sort_by_key(|l| l.since);
                all
            })
        })
    }

    /// Take out the expired locks, to tell their followers.
    pub fn sweep(&self, now: i64) -> Vec<Ended> {
        self.with(|m| {
            let mut out = Vec::new();
            m.retain(|ws, locks| {
                locks.retain(|_, l| {
                    let live = l.expires_at > now;
                    if !live {
                        out.push(Ended {
                            workspace: ws.clone(),
                            lock: l.clone(),
                        });
                    }
                    live
                });
                !locks.is_empty()
            });
            out
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lease_is_held_renewed_and_runs_out() {
        let t = Table::default();
        let a = t.take("w", Kind::Record, "r", "m1", 0).ok().unwrap();
        assert!(
            matches!(t.take("w", Kind::Record, "r", "m2", 1000), Err(Refused::Held(l)) if l.holder == "m1")
        );
        // The holder taking it again renews it; the ID stays.
        let again = t.take("w", Kind::Record, "r", "m1", 20_000).ok().unwrap();
        assert_eq!(
            (again.id.as_str(), again.expires_at),
            (a.id.as_str(), 50_000)
        );
        assert!(t.find("w", Kind::Record, "r", 49_999).is_some());
        assert!(t.find("w", Kind::Section, "r", 1).is_none());
        assert!(t.renew("w", &a.id, 60_000).is_none(), "ran out");
        let ended = t.sweep(60_000);
        assert_eq!(ended.len(), 1);
        assert!(t.list("w", 60_000).is_empty());
        // Free again for anyone.
        let b = t.take("w", Kind::Record, "r", "m2", 60_000).ok().unwrap();
        assert_ne!(b.id, a.id);
        assert_eq!(t.remove("w", &b.id).map(|l| l.holder), Some("m2".into()));
        assert!(t.find("w", Kind::Record, "r", 60_001).is_none());
    }
}
