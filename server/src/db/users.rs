//! Accounts known to this service. The account itself lives in abuzhuma; here are a copy
//! of its name and this service's settings.

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension, Row};

use super::now_ms;

#[derive(Clone, Debug)]
pub struct User {
    pub public_id: String,
    pub username: String,
    pub timezone: String,
    /// `None`: the interface language follows the browser.
    pub lang: Option<String>,
    pub account_created_at: String,
}

/// What the account service told us at sign-in.
pub struct SignedIn {
    pub public_id: String,
    pub username: String,
    pub account_created_at: String,
}

pub(super) const COLS: &str = "public_id, username, timezone, lang, account_created_at";

pub(super) fn from_row(r: &Row) -> rusqlite::Result<User> {
    from_row_at(r, 0)
}

/// A user from `COLS` starting at column `at` of a joined row.
pub(super) fn from_row_at(r: &Row, at: usize) -> rusqlite::Result<User> {
    Ok(User {
        public_id: r.get(at)?,
        username: r.get(at + 1)?,
        timezone: r.get(at + 2)?,
        lang: r.get(at + 3)?,
        account_created_at: r.get(at + 4)?,
    })
}

/// Record a sign-in: a new account is added with `default_timezone`, a known one gets its
/// name refreshed (it may have changed in abuzhuma).
pub fn sign_in(conn: &Connection, who: &SignedIn, default_timezone: &str) -> Result<()> {
    let now = now_ms();
    conn.execute(
        "INSERT INTO users (public_id, username, timezone, account_created_at, first_seen_at, last_login_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?5)
         ON CONFLICT(public_id) DO UPDATE SET username = excluded.username, last_login_at = excluded.last_login_at",
        params![who.public_id, who.username, default_timezone, who.account_created_at, now],
    )?;
    Ok(())
}

/// Someone invited before their first sign-in: known by ID and name, never signed in
/// (`last_login_at` 0). A known account only gets its name refreshed.
pub fn remember(conn: &Connection, who: &SignedIn, default_timezone: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO users (public_id, username, timezone, account_created_at, first_seen_at, last_login_at)
         VALUES (?1, ?2, ?3, ?4, ?5, 0)
         ON CONFLICT(public_id) DO UPDATE SET username = excluded.username",
        params![who.public_id, who.username, default_timezone, who.account_created_at, now_ms()],
    )?;
    Ok(())
}

pub fn get(conn: &Connection, public_id: &str) -> Result<Option<User>> {
    Ok(conn
        .query_row(
            &format!("SELECT {COLS} FROM users WHERE public_id = ?1"),
            [public_id],
            from_row,
        )
        .optional()?)
}

/// Save profile settings. Values must be validated by the caller.
pub fn save_settings(
    conn: &Connection,
    public_id: &str,
    timezone: &str,
    lang: Option<&str>,
) -> Result<()> {
    conn.execute(
        "UPDATE users SET timezone = ?1, lang = ?2 WHERE public_id = ?3",
        params![timezone, lang, public_id],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn sign_in_adds_then_refreshes() {
        let db = crate::db::test_db("users");
        let who = |name: &str| SignedIn {
            public_id: "AZ-7K3F9Q2M".into(),
            username: name.into(),
            account_created_at: "2026-12-17T00:00:00Z".into(),
        };
        let first = who("old");
        db.write(move |c| sign_in(c, &first, "Asia/Bishkek"))
            .await
            .unwrap();
        db.write(|c| save_settings(c, "AZ-7K3F9Q2M", "Europe/Berlin", Some("en")))
            .await
            .unwrap();
        let second = who("new");
        db.write(move |c| sign_in(c, &second, "Asia/Bishkek"))
            .await
            .unwrap();
        let u = db.read(|c| get(c, "AZ-7K3F9Q2M")).await.unwrap().unwrap();
        assert_eq!(u.username, "new");
        assert_eq!(u.timezone, "Europe/Berlin", "settings survive a sign-in");
        assert_eq!(u.lang.as_deref(), Some("en"));
    }
}
