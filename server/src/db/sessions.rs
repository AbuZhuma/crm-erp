//! Browser sessions of this service. Only the SHA-256 of the cookie token is stored. A
//! blocked account's sessions are closed, and none of its sessions counts meanwhile.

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
                 WHERE s.token_hash = ?1 AND s.expires_at > ?2 AND u.blocked_at IS NULL"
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

/// Close every session of the account but `keep` (the one in use, if any).
pub fn delete_for_user(conn: &Connection, user_id: &str, keep: Option<&str>) -> Result<usize> {
    Ok(conn.execute(
        "DELETE FROM sessions WHERE user_id = ?1 AND token_hash IS NOT ?2",
        params![user_id, keep],
    )?)
}

/// Live sessions of the account.
pub fn count_for_user(conn: &Connection, user_id: &str) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM sessions WHERE user_id = ?1 AND expires_at > ?2",
        params![user_id, now_ms()],
        |r| r.get(0),
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn sessions_live_until_deleted_or_expired() {
        let db = crate::db::test_db("sessions");
        db.write(|c| {
            users::insert(c, &users::test_user("AZ-00000001", "a"))?;
            create(c, "live", "AZ-00000001", 1)?;
            create(c, "dead", "AZ-00000001", -1)
        })
        .await
        .unwrap();
        assert!(db.read(|c| user(c, "live")).await.unwrap().is_some());
        assert!(db.read(|c| user(c, "dead")).await.unwrap().is_none());
        db.write(|c| delete(c, "live")).await.unwrap();
        assert!(db.read(|c| user(c, "live")).await.unwrap().is_none());
        db.write(|c| {
            create(c, "a", "AZ-00000001", 1)?;
            create(c, "b", "AZ-00000001", 1)?;
            users::set_blocked(c, "AZ-00000001", Some(1))
        })
        .await
        .unwrap();
        assert!(
            db.read(|c| user(c, "a")).await.unwrap().is_none(),
            "blocked"
        );
        let closed = db
            .write(|c| delete_for_user(c, "AZ-00000001", Some("a")))
            .await
            .unwrap();
        assert_eq!(closed, 1);
    }
}
