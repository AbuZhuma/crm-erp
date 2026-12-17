//! Schema changes, applied in order at start. The database remembers how many were applied
//! (`PRAGMA user_version`). Rules:
//! - never edit or reorder a migration that has been deployed; add a new one;
//! - each migration runs in its own transaction, together with the version bump.

use anyhow::{bail, Context, Result};
use rusqlite::Connection;

/// Index + 1 is the schema version after the migration.
const MIGRATIONS: &[&str] = &[
    // 1: accounts known to this service and their browser sessions.
    "CREATE TABLE users (
         public_id TEXT PRIMARY KEY,           -- ecosystem ID from abuzhuma: AZ-XXXXXXXX
         username TEXT NOT NULL,               -- copy, refreshed at every sign-in
         timezone TEXT NOT NULL,               -- IANA name
         lang TEXT,                            -- NULL: chosen by the browser
         account_created_at TEXT NOT NULL,     -- when the abuzhuma account was made
         first_seen_at INTEGER NOT NULL,       -- ms UTC
         last_login_at INTEGER NOT NULL
     ) STRICT;
     CREATE TABLE sessions (
         token_hash TEXT PRIMARY KEY,          -- SHA-256 of the cookie token
         user_id TEXT NOT NULL REFERENCES users(public_id) ON DELETE CASCADE,
         created_at INTEGER NOT NULL,
         expires_at INTEGER NOT NULL
     ) STRICT;
     CREATE INDEX sessions_user ON sessions(user_id);
     CREATE INDEX sessions_expiry ON sessions(expires_at);",
];

pub fn run(conn: &mut Connection) -> Result<()> {
    let applied: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    let applied = usize::try_from(applied).context("negative schema version")?;
    if applied > MIGRATIONS.len() {
        bail!(
            "database schema version {applied} is newer than this build ({})",
            MIGRATIONS.len()
        );
    }
    for (index, sql) in MIGRATIONS.iter().enumerate().skip(applied) {
        let version = i64::try_from(index + 1)?;
        let tx = conn.transaction()?;
        tx.execute_batch(sql)
            .with_context(|| format!("migration {version}"))?;
        tx.pragma_update(None, "user_version", version)?;
        tx.commit()?;
        tracing::info!("database migrated to version {version}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn migrations_apply_once() {
        let db = crate::db::test_db("migrations");
        drop(db);
        // Reopening the same file must not apply anything twice.
        let dir = std::env::temp_dir().join(format!("crm-test-migrations-{}", std::process::id()));
        crate::db::Db::open(&dir.join("crm.db")).expect("reopen");
    }
}
