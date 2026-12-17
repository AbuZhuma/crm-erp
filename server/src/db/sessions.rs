//! Browser sessions of this service. Only the SHA-256 of the cookie token is stored.

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};

use super::{now_ms, users};

pub fn create(conn: &Connection, token_hash: &str, user_id: &str, days: i64) -> Result<()> {
    let now = now_ms();
    let expires = now + days * 24 * 3600 * 1000;
    conn.execute("DELETE FROM sessions WHERE expires_at <= ?1", [now])?;
    conn.execute(
        "INSERT INTO sessions (token_hash, user_id, created_at, expires_at) VALUES (?1, ?2, ?3, ?4)",
        params![token_hash, user_id, now, expires],
    )?;
    Ok(())
}

/// The account a live session belongs to.
pub fn user(conn: &Connection, token_hash: &str) -> Result<Option<users::User>> {
    let cols = users::COLS
        .split(", ")
        .map(|c| format!("u.{c}"))
        .collect::<Vec<_>>()
        .join(", ");
    Ok(conn
        .query_row(
            &format!(
                "SELECT {cols} FROM sessions s JOIN users u ON u.public_id = s.user_id
                 WHERE s.token_hash = ?1 AND s.expires_at > ?2"
            ),
            params![token_hash, now_ms()],
            users::from_row,
        )
        .optional()?)
}

pub fn delete(conn: &Connection, token_hash: &str) -> Result<()> {
    conn.execute("DELETE FROM sessions WHERE token_hash = ?1", [token_hash])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn sessions_live_until_deleted_or_expired() {
        let db = crate::db::test_db("sessions");
        db.write(|c| {
            let who = users::SignedIn {
                public_id: "AZ-00000001".into(),
                username: "a".into(),
                account_created_at: "x".into(),
            };
            users::sign_in(c, &who, "UTC")?;
            create(c, "live", "AZ-00000001", 1)?;
            create(c, "dead", "AZ-00000001", -1)
        })
        .await
        .unwrap();
        assert!(db.read(|c| user(c, "live")).await.unwrap().is_some());
        assert!(db.read(|c| user(c, "dead")).await.unwrap().is_none());
        db.write(|c| delete(c, "live")).await.unwrap();
        assert!(db.read(|c| user(c, "live")).await.unwrap().is_none());
    }
}
