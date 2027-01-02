//! Signing in, registering and new passwords (docs/051). Routes check the form; the
//! rules and the order of the steps live here. A password is hashed between a read and
//! a write, never inside a database transaction: hashing is slow on purpose.

use anyhow::{anyhow, Result};
use rusqlite::Connection;

use super::{limits, links, password, session};
use crate::db::auth_links::{self, RESET};
use crate::db::users::{self, NewUser, User};
use crate::db::{self, sessions};
use crate::AppState;

pub enum SignIn {
    Done(User),
    /// Unknown login and wrong password alike, so the answer never tells which.
    Wrong,
    TooMany,
    /// The right password of a blocked account.
    Blocked,
}

pub async fn sign_in(state: &AppState, login: String, pass: String, ip: String) -> Result<SignIn> {
    let now = db::now_ms();
    let (l, i) = (login.clone(), ip.clone());
    let found = state
        .db
        .read(move |c| {
            if !limits::sign_in_allowed(c, &l, &i, now)? {
                return Ok(None);
            }
            Ok(Some(users::for_sign_in(c, &l)?))
        })
        .await?;
    let Some(found) = found else {
        return Ok(SignIn::TooMany);
    };
    let hash = found.as_ref().and_then(|f| f.password_hash.clone());
    let right = password::verify(hash, pass).await;
    match found {
        Some(f) if right && f.blocked => Ok(SignIn::Blocked),
        Some(f) if right => {
            let id = f.user.public_id.clone();
            state
                .db
                .write(move |c| {
                    limits::signed_in(c, &login)?;
                    users::signed_in(c, &id, now)
                })
                .await?;
            Ok(SignIn::Done(f.user))
        }
        _ => {
            state
                .db
                .write(move |c| limits::sign_in_failed(c, &login, &ip, now))
                .await?;
            Ok(SignIn::Wrong)
        }
    }
}

/// A new browser session of the account: the token for its cookie.
pub async fn open_session(state: &AppState, user_id: &str) -> Result<String> {
    let (token, hash) = session::new_token();
    let id = user_id.to_string();
    state
        .db
        .write(move |c| sessions::create(c, &hash, &id, session::SESSION_DAYS))
        .await?;
    Ok(token)
}

/// A new account as the registration form gives it, already checked.
pub struct NewAccount {
    pub login: String,
    pub display_name: Option<String>,
    pub password: String,
}

pub enum Registered {
    Done(User),
    Taken,
    TooMany,
}

/// Register: the first account of the server becomes its administrator.
pub async fn register(state: &AppState, acc: NewAccount, ip: String) -> Result<Registered> {
    let now = db::now_ms();
    let (login, i) = (acc.login.clone(), ip.clone());
    let refused = state.db.read(move |c| refusal(c, &login, &i, now)).await?;
    if let Some(r) = refused {
        return Ok(r);
    }
    let hash = password::hash(acc.password).await?;
    let tz = state.config.default_timezone.name().to_string();
    state
        .db
        .write(move |c| {
            // Checked again: another registration may have come in while hashing.
            if let Some(r) = refusal(c, &acc.login, &ip, now)? {
                return Ok(r);
            }
            let id = free_user_id(c)?;
            let first = users::count(c)? == 0;
            users::insert(
                c,
                &NewUser {
                    public_id: &id,
                    login: &acc.login,
                    display_name: acc.display_name.as_deref(),
                    password_hash: Some(&hash),
                    timezone: &tz,
                    is_admin: first,
                    now,
                },
            )?;
            limits::registered(c, &ip, now)?;
            users::signed_in(c, &id, now)?;
            let user = users::get(c, &id)?.ok_or_else(|| anyhow!("new account {id} is gone"))?;
            Ok(Registered::Done(user))
        })
        .await
}

fn refusal(c: &Connection, login: &str, ip: &str, now: i64) -> Result<Option<Registered>> {
    if !limits::register_allowed(c, ip, now)? {
        return Ok(Some(Registered::TooMany));
    }
    if users::login_taken(c, login)? {
        return Ok(Some(Registered::Taken));
    }
    Ok(None)
}

/// A user ID nobody has yet.
pub fn free_user_id(c: &Connection) -> Result<String> {
    for _ in 0..10 {
        let id = password::new_user_id();
        if !users::exists(c, &id)? {
            return Ok(id);
        }
    }
    Err(anyhow!("no free user ID after 10 tries"))
}

/// The account a live reset link sets the password of.
pub async fn reset_target(state: &AppState, code: &str) -> Result<Option<User>> {
    let hash = links::code_hash(code);
    let now = db::now_ms();
    state
        .db
        .read(move |c| {
            let Some(link) = auth_links::live(c, &hash, RESET, now)? else {
                return Ok(None);
            };
            match link.user_id {
                Some(id) => users::get(c, &id),
                None => Ok(None),
            }
        })
        .await
}

/// Set the password through a reset link: the link is used up and every session of the
/// account is closed. `None`: the link was not live.
pub async fn reset_password(state: &AppState, code: &str, new: String) -> Result<Option<User>> {
    let Some(user) = reset_target(state, code).await? else {
        return Ok(None);
    };
    let pw = password::hash(new).await?;
    let hash = links::code_hash(code);
    let now = db::now_ms();
    state
        .db
        .write(move |c| {
            let Some(link) = auth_links::live(c, &hash, RESET, now)? else {
                return Ok(None);
            };
            if !auth_links::use_once(c, &link.id, &user.public_id, now)? {
                return Ok(None);
            }
            users::set_password(c, &user.public_id, &pw, now)?;
            sessions::delete_for_user(c, &user.public_id, None)?;
            users::signed_in(c, &user.public_id, now)?;
            Ok(Some(user))
        })
        .await
}

pub enum Change {
    Done,
    Wrong,
    TooMany,
}

/// A new password from the profile: the current one first. The other sessions of the
/// account are closed; `keep` is the hash of the session in use.
pub async fn change_password(
    state: &AppState,
    user: &User,
    current: String,
    new: String,
    ip: String,
    keep: String,
) -> Result<Change> {
    let now = db::now_ms();
    let (id, login) = (user.public_id.clone(), user.username.clone());
    let (i, l, uid) = (ip.clone(), login.clone(), id.clone());
    let stored = state
        .db
        .read(move |c| {
            if !limits::sign_in_allowed(c, &l, &i, now)? {
                return Ok(None);
            }
            Ok(Some(users::password_hash(c, &uid)?))
        })
        .await?;
    let Some(stored) = stored else {
        return Ok(Change::TooMany);
    };
    if !password::verify(stored, current).await {
        state
            .db
            .write(move |c| limits::sign_in_failed(c, &login, &ip, now))
            .await?;
        return Ok(Change::Wrong);
    }
    let pw = password::hash(new).await?;
    state
        .db
        .write(move |c| {
            users::set_password(c, &id, &pw, now)?;
            sessions::delete_for_user(c, &id, Some(&keep))?;
            Ok(())
        })
        .await?;
    Ok(Change::Done)
}
