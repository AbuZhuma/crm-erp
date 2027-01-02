//! What a server administrator does to accounts (docs/051). Every step is written to
//! `admin_log`: who, to whom, what. `by` `None`: the server's command line.

use anyhow::Result;
use rusqlite::Connection;

use super::{links, local};
use crate::db::auth_links::admin_log;
use crate::db::sessions;
use crate::db::users::{self, NewUser};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Block,
    Unblock,
    MakeAdmin,
    RemoveAdmin,
}

impl Action {
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "block" => Action::Block,
            "unblock" => Action::Unblock,
            "admin" => Action::MakeAdmin,
            "unadmin" => Action::RemoveAdmin,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Action::Block => "block",
            Action::Unblock => "unblock",
            Action::MakeAdmin => "admin",
            Action::RemoveAdmin => "unadmin",
        }
    }
}

pub enum Outcome {
    Done,
    NoAccount,
    /// An administrator does nothing of this to their own account, so the server always
    /// keeps an administrator who can sign in.
    Yourself,
    LoginTaken,
}

/// Block (its sessions close, its tokens stop working), unblock, give or take the
/// administrator's right.
pub fn act(conn: &Connection, by: &str, target: &str, action: Action, now: i64) -> Result<Outcome> {
    if !users::exists(conn, target)? {
        return Ok(Outcome::NoAccount);
    }
    if by == target {
        return Ok(Outcome::Yourself);
    }
    match action {
        Action::Block => {
            users::set_blocked(conn, target, Some(now))?;
            sessions::delete_for_user(conn, target, None)?;
        }
        Action::Unblock => users::set_blocked(conn, target, None)?,
        Action::MakeAdmin => users::set_admin(conn, target, true)?,
        Action::RemoveAdmin => users::set_admin(conn, target, false)?,
    }
    admin_log::add(conn, Some(by), action.name(), target, now)?;
    Ok(Outcome::Done)
}

/// A link to set the account's password: its code, or `None` with no such account.
pub fn reset_link(
    conn: &Connection,
    by: Option<&str>,
    target: &str,
    now: i64,
) -> Result<Option<String>> {
    if !users::exists(conn, target)? {
        return Ok(None);
    }
    let code = links::make_reset(conn, target, by, now)?;
    admin_log::add(conn, by, "reset_link", target, now)?;
    Ok(Some(code))
}

/// An account made by an administrator has no password: the code of a link to set one.
pub fn create(
    conn: &Connection,
    by: &str,
    login: &str,
    display_name: Option<&str>,
    timezone: &str,
    now: i64,
) -> Result<(Outcome, Option<String>)> {
    if users::login_taken(conn, login)? {
        return Ok((Outcome::LoginTaken, None));
    }
    let id = local::free_user_id(conn)?;
    users::insert(
        conn,
        &NewUser {
            public_id: &id,
            login,
            display_name,
            password_hash: None,
            timezone,
            is_admin: false,
            now,
        },
    )?;
    admin_log::add(conn, Some(by), "create", &id, now)?;
    let code = links::make_reset(conn, &id, Some(by), now)?;
    Ok((Outcome::Done, Some(code)))
}

/// `server account reset-link <login> [--admin]`: for the one who runs the server, when
/// no administrator can sign in. The code, or `None` with no such login.
pub fn reset_by_login(
    conn: &Connection,
    login: &str,
    make_admin: bool,
    now: i64,
) -> Result<Option<String>> {
    let Some(user) = users::for_sign_in(conn, login)? else {
        return Ok(None);
    };
    let id = user.user.public_id;
    if make_admin && !user.user.is_admin {
        users::set_admin(conn, &id, true)?;
        admin_log::add(conn, None, Action::MakeAdmin.name(), &id, now)?;
    }
    reset_link(conn, None, &id, now)
}
