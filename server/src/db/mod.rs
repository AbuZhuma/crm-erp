//! SQLite access. One connection writes, several read in parallel (WAL mode lets readers
//! work while a write is in progress). All SQL lives in this module and its children.
//!
//! Handlers never touch a connection directly: they pass a closure to [`Db::read`] or
//! [`Db::write`], which run it on a blocking thread, so slow disks never stall the async
//! runtime. Every write runs in one `IMMEDIATE` transaction: all of it or nothing.

pub mod access;
pub mod auth_links;
pub mod changes;
pub mod collections;
pub mod commands;
pub mod convert;
pub mod extra;
pub mod field_values;
pub mod files;
pub mod forms;
pub mod grants;
pub mod jobs;
pub mod market;
pub mod market_people;
pub mod members;
pub mod metrics;
mod migrations;
pub mod own_tables;
pub mod pages;
pub mod positions;
#[cfg(test)]
mod query_cases;
pub mod record_list;
pub mod records;
pub mod roles;
pub mod rules;
pub mod schema_sync;
pub mod sections;
pub mod sessions;
pub mod stopwatches;
pub mod tokens;
pub mod transfer;
pub mod users;
pub mod workspace_delete;
pub mod workspaces;

use anyhow::{Context, Result};
use rusqlite::{functions::FunctionFlags, Connection, OpenFlags, Transaction, TransactionBehavior};
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex};

pub struct Db {
    writer: Mutex<Connection>,
    readers: Readers,
}

/// A fixed set of read-only connections; a reader waits for a free one.
struct Readers {
    idle: Mutex<Vec<Connection>>,
    returned: Condvar,
}

/// Prepared statements kept per connection; record queries are built per schema and
/// filter set, so the default (16) would thrash.
const STATEMENT_CACHE: usize = 256;

fn configure(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA foreign_keys = ON;
         PRAGMA busy_timeout = 5000;",
    )?;
    conn.set_prepared_statement_cache_capacity(STATEMENT_CACHE);
    // `crm_contains(text, needle)`: case-insensitive for every script (SQLite's own
    // LIKE folds ASCII only, so "Отчёт" would not match "отчёт").
    conn.create_scalar_function(
        "crm_contains",
        2,
        FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
        |ctx| {
            let hay: Option<String> = ctx.get(0)?;
            let needle: String = ctx.get(1)?;
            Ok(hay.is_some_and(|h| h.to_lowercase().contains(&needle.to_lowercase())))
        },
    )?;
    // `crm_bucket(date or moment, period, tz)`: the first day of the period, for series
    // of metrics (docs/023).
    conn.create_scalar_function(
        "crm_bucket",
        3,
        FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
        |ctx| {
            use rusqlite::types::ValueRef;
            let period: String = ctx.get(1)?;
            let tz: String = ctx.get(2)?;
            Ok(match ctx.get_raw(0) {
                ValueRef::Text(t) => {
                    let day = std::str::from_utf8(t).ok();
                    crate::metrics::buckets::sql_bucket(day, None, &period, &tz)
                }
                ValueRef::Integer(ms) => {
                    crate::metrics::buckets::sql_bucket(None, Some(ms), &period, &tz)
                }
                _ => None,
            })
        },
    )?;
    // `crm_part(date or moment, part, tz)`: the weekday or the hour, for metrics by
    // part of the day or week (docs/027).
    conn.create_scalar_function(
        "crm_part",
        3,
        FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
        |ctx| {
            use rusqlite::types::ValueRef;
            let part: String = ctx.get(1)?;
            let tz: String = ctx.get(2)?;
            Ok(match ctx.get_raw(0) {
                ValueRef::Text(t) => {
                    let day = std::str::from_utf8(t).ok();
                    crate::metrics::buckets::sql_part(day, None, &part, &tz)
                }
                ValueRef::Integer(ms) => {
                    crate::metrics::buckets::sql_part(None, Some(ms), &part, &tz)
                }
                _ => None,
            })
        },
    )?;
    extra::register(conn)
}

fn reader_count() -> usize {
    std::thread::available_parallelism().map_or(2, |n| n.get().clamp(2, 8))
}

impl Db {
    pub fn open(path: &Path) -> Result<Arc<Self>> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))?;
        }
        let mut writer =
            Connection::open(path).with_context(|| format!("open {}", path.display()))?;
        configure(&writer)?;
        migrations::run(&mut writer)?;
        let readers = (0..reader_count())
            .map(|_| -> Result<Connection> {
                let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
                let conn = Connection::open_with_flags(path, flags)?;
                configure(&conn)?;
                Ok(conn)
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(Arc::new(Db {
            writer: Mutex::new(writer),
            readers: Readers {
                idle: Mutex::new(readers),
                returned: Condvar::new(),
            },
        }))
    }

    /// Run a read-only query on a free reader connection.
    pub async fn read<T, F>(self: &Arc<Self>, f: F) -> Result<T>
    where
        T: Send + 'static,
        F: FnOnce(&Connection) -> Result<T> + Send + 'static,
    {
        let db = Arc::clone(self);
        tokio::task::spawn_blocking(move || db.with_reader(f)).await?
    }

    /// Run changes in one transaction; it is committed only if `f` succeeds.
    pub async fn write<T, F>(self: &Arc<Self>, f: F) -> Result<T>
    where
        T: Send + 'static,
        F: FnOnce(&Transaction) -> Result<T> + Send + 'static,
    {
        let db = Arc::clone(self);
        tokio::task::spawn_blocking(move || {
            let mut conn = db.writer.lock().unwrap_or_else(|e| e.into_inner());
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let value = f(&tx)?;
            tx.commit()?;
            Ok(value)
        })
        .await?
    }

    fn with_reader<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let conn = {
            let mut idle = self.readers.idle.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if let Some(conn) = idle.pop() {
                    break conn;
                }
                idle = self
                    .readers
                    .returned
                    .wait(idle)
                    .unwrap_or_else(|e| e.into_inner());
            }
        };
        // One read transaction per call: every query of a request sees the same data.
        let result = conn
            .execute_batch("BEGIN")
            .map_err(anyhow::Error::from)
            .and_then(|_| f(&conn));
        if let Err(e) = conn.execute_batch("COMMIT") {
            tracing::warn!("end of read: {e}");
        }
        self.readers
            .idle
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(conn);
        self.readers.returned.notify_one();
        result
    }
}

/// How far the clock was moved forward: only ever by hand, with `DEV=1` (see `shift_clock`).
static CLOCK_SHIFT: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

/// Current time as stored in the database: milliseconds since the Unix epoch, UTC.
pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis() + CLOCK_SHIFT.load(std::sync::atomic::Ordering::Relaxed)
}

/// Move the server's clock forward, to see timed steps and schedules run without waiting.
/// The route that calls it exists only with `DEV=1`.
pub fn shift_clock(by_ms: i64) {
    CLOCK_SHIFT.fetch_add(by_ms.max(0), std::sync::atomic::Ordering::Relaxed);
}

/// A new ID for any entity: UUIDv7, ordered by creation time.
pub fn new_id() -> String {
    uuid::Uuid::now_v7().to_string()
}

/// Timestamps leave the API as RFC 3339 UTC with milliseconds.
pub mod ts {
    use serde::Serializer;

    pub fn format(ms: i64) -> String {
        crate::fields::format_datetime(ms)
    }

    pub fn serialize<S: Serializer>(ms: &i64, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&format(*ms))
    }

    pub fn option<S: Serializer>(ms: &Option<i64>, s: S) -> Result<S::Ok, S::Error> {
        match ms {
            Some(ms) => s.serialize_str(&format(*ms)),
            None => s.serialize_none(),
        }
    }
}

#[cfg(test)]
pub(crate) fn test_db(name: &str) -> Arc<Db> {
    let dir = std::env::temp_dir().join(format!("crm-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    Db::open(&dir.join("crm.db")).expect("open test db")
}
