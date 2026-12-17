//! SQLite access. One connection writes, several read in parallel (WAL mode lets readers
//! work while a write is in progress). All SQL lives in this module and its children.
//!
//! Handlers never touch a connection directly: they pass a closure to [`Db::read`] or
//! [`Db::write`], which run it on a blocking thread, so slow disks never stall the async
//! runtime. Every write runs in one `IMMEDIATE` transaction: all of it or nothing.

mod migrations;
pub mod sessions;
pub mod users;

use anyhow::{Context, Result};
use rusqlite::{Connection, OpenFlags, Transaction, TransactionBehavior};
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

fn configure(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA foreign_keys = ON;
         PRAGMA busy_timeout = 5000;",
    )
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
        let result = f(&conn);
        self.readers
            .idle
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(conn);
        self.readers.returned.notify_one();
        result
    }
}

/// Current time as stored in the database: milliseconds since the Unix epoch, UTC.
pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

#[cfg(test)]
pub(crate) fn test_db(name: &str) -> Arc<Db> {
    let dir = std::env::temp_dir().join(format!("crm-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    Db::open(&dir.join("crm.db")).expect("open test db")
}
