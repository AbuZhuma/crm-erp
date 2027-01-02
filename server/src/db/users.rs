//! Accounts of this service (docs/051). `username` is the login: unique without regard
//! to case. Only the Argon2id hash of a password is kept.

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension, Row};

#[derive(Clone, Debug)]
pub struct User {
    pub public_id: String,
    /// The login.
    pub username: String,
    pub timezone: String,
    /// `None`: the interface language follows the browser.
    pub lang: Option<String>,
    pub account_created_at: String,
    /// The name shown to people; the login when not given.
    pub display_name: Option<String>,
    /// May manage the accounts of the whole server.
    pub is_admin: bool,
}

impl User {
    pub fn name(&self) -> &str {
        self.display_name.as_deref().unwrap_or(&self.username)
    }
}

/// A new account.
pub struct NewUser<'a> {
    pub public_id: &'a str,
    pub login: &'a str,
    pub display_name: Option<&'a str>,
    pub password_hash: Option<&'a str>,
    pub timezone: &'a str,
    pub is_admin: bool,
    pub now: i64,
}

/// An account as the server administrator sees it.
pub struct Listed {
    pub user: User,
    pub has_password: bool,
    pub blocked_at: Option<i64>,
    /// 0: never signed in.
    pub last_login_at: i64,
}

/// What signing in needs to know of an account.
pub struct ForSignIn {
    pub user: User,
    pub password_hash: Option<String>,
    pub blocked: bool,
}

pub(super) const COLS: &str =
    "public_id, username, timezone, lang, account_created_at, display_name, is_admin";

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
        display_name: r.get(at + 5)?,
        is_admin: r.get(at + 6)?,
    })
}

fn iso(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|d| d.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
        .unwrap_or_default()
}

pub fn insert(conn: &Connection, u: &NewUser) -> Result<()> {
    conn.execute(
        "INSERT INTO users (public_id, username, timezone, account_created_at, first_seen_at, last_login_at,
                            display_name, password_hash, is_admin, password_changed_at)
         VALUES (?1, ?2, ?3, ?4, ?5, 0, ?6, ?7, ?8, ?9)",
        params![
            u.public_id,
            u.login,
            u.timezone,
            iso(u.now),
            u.now,
            u.display_name,
            u.password_hash,
            u.is_admin,
            u.password_hash.map(|_| u.now),
        ],
    )?;
    Ok(())
}

pub fn count(conn: &Connection) -> Result<i64> {
    Ok(conn.query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0))?)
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

/// An account by its login or its ID, case aside.
pub fn find(conn: &Connection, login_or_id: &str) -> Result<Option<User>> {
    Ok(conn
        .query_row(
            &format!(
                "SELECT {COLS} FROM users WHERE lower(username) = lower(?1) OR public_id = upper(?1)"
            ),
            [login_or_id.trim()],
            from_row,
        )
        .optional()?)
}

pub fn for_sign_in(conn: &Connection, login: &str) -> Result<Option<ForSignIn>> {
    Ok(conn
        .query_row(
            &format!(
                "SELECT {COLS}, password_hash, blocked_at IS NOT NULL FROM users
                 WHERE lower(username) = lower(?1)"
            ),
            [login.trim()],
            |r| {
                Ok(ForSignIn {
                    user: from_row(r)?,
                    password_hash: r.get(7)?,
                    blocked: r.get(8)?,
                })
            },
        )
        .optional()?)
}

pub fn password_hash(conn: &Connection, public_id: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT password_hash FROM users WHERE public_id = ?1",
            [public_id],
            |r| r.get(0),
        )
        .optional()?
        .flatten())
}

pub fn exists(conn: &Connection, public_id: &str) -> Result<bool> {
    Ok(conn
        .prepare_cached("SELECT 1 FROM users WHERE public_id = ?1")?
        .exists([public_id])?)
}

pub fn login_taken(conn: &Connection, login: &str) -> Result<bool> {
    Ok(conn
        .prepare_cached("SELECT 1 FROM users WHERE lower(username) = lower(?1)")?
        .exists([login])?)
}

pub fn signed_in(conn: &Connection, public_id: &str, now: i64) -> Result<()> {
    conn.execute(
        "UPDATE users SET last_login_at = ?2 WHERE public_id = ?1",
        params![public_id, now],
    )?;
    Ok(())
}

pub fn set_password(conn: &Connection, public_id: &str, hash: &str, now: i64) -> Result<()> {
    conn.execute(
        "UPDATE users SET password_hash = ?2, password_changed_at = ?3 WHERE public_id = ?1",
        params![public_id, hash, now],
    )?;
    Ok(())
}

pub fn set_blocked(conn: &Connection, public_id: &str, at: Option<i64>) -> Result<()> {
    conn.execute(
        "UPDATE users SET blocked_at = ?2 WHERE public_id = ?1",
        params![public_id, at],
    )?;
    Ok(())
}

pub fn set_admin(conn: &Connection, public_id: &str, admin: bool) -> Result<()> {
    conn.execute(
        "UPDATE users SET is_admin = ?2 WHERE public_id = ?1",
        params![public_id, admin],
    )?;
    Ok(())
}

/// Every account, the newest first, for the server administrator.
pub fn list_all(conn: &Connection) -> Result<Vec<Listed>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLS}, password_hash IS NOT NULL, blocked_at, last_login_at
         FROM users ORDER BY first_seen_at DESC, public_id"
    ))?;
    let rows = stmt.query_map([], |r| {
        Ok(Listed {
            user: from_row(r)?,
            has_password: r.get(7)?,
            blocked_at: r.get(8)?,
            last_login_at: r.get(9)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Save profile settings. Values must be validated by the caller.
pub fn save_settings(
    conn: &Connection,
    public_id: &str,
    display_name: Option<&str>,
    timezone: &str,
    lang: Option<&str>,
) -> Result<()> {
    conn.execute(
        "UPDATE users SET display_name = ?2, timezone = ?3, lang = ?4 WHERE public_id = ?1",
        params![public_id, display_name, timezone, lang],
    )?;
    Ok(())
}

/// The interface language alone, as the switcher in the top bar sets it.
pub fn save_lang(conn: &Connection, public_id: &str, lang: &str) -> Result<()> {
    conn.execute(
        "UPDATE users SET lang = ?2 WHERE public_id = ?1",
        params![public_id, lang],
    )?;
    Ok(())
}

#[cfg(test)]
pub fn test_user<'a>(public_id: &'a str, login: &'a str) -> NewUser<'a> {
    NewUser {
        public_id,
        login,
        display_name: None,
        password_hash: None,
        timezone: "UTC",
        is_admin: false,
        now: 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn logins_ignore_case() {
        let db = crate::db::test_db("users");
        db.write(|c| insert(c, &test_user("U-AAAAAAAA", "Aibek")))
            .await
            .unwrap();
        let u = db.read(|c| find(c, "aibek")).await.unwrap().unwrap();
        assert_eq!(u.public_id, "U-AAAAAAAA");
        assert_eq!(u.name(), "Aibek");
        assert!(db.read(|c| find(c, "u-aaaaaaaa")).await.unwrap().is_some());
        assert!(db.read(|c| login_taken(c, "AIBEK")).await.unwrap());
        let again = db
            .write(|c| insert(c, &test_user("U-BBBBBBBB", "aibek")))
            .await;
        assert!(again.is_err(), "the unique index refuses the same login");
    }
}
