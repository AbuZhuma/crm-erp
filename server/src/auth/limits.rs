//! Limits on guessing passwords and on making accounts (docs/051). Counted in the
//! database, so a restart does not reset them.

use anyhow::Result;
use rusqlite::Connection;

use crate::db::auth_links::attempts;

const SIGN_IN_WINDOW_MS: i64 = 15 * 60 * 1000;
/// Failed sign-ins to one login, from anywhere.
const PER_LOGIN: i64 = 5;
/// Failed sign-ins from one address, to any login.
const PER_ADDRESS: i64 = 30;
const REGISTER_WINDOW_MS: i64 = 3600 * 1000;
const REGISTER_PER_ADDRESS: i64 = 5;

fn login_key(login: &str) -> String {
    let login: String = login.trim().to_lowercase().chars().take(64).collect();
    format!("login:{login}")
}

fn address_key(ip: &str) -> String {
    format!("ip:{ip}")
}

fn register_key(ip: &str) -> String {
    format!("register:{ip}")
}

pub fn sign_in_allowed(conn: &Connection, login: &str, ip: &str, now: i64) -> Result<bool> {
    let since = now - SIGN_IN_WINDOW_MS;
    Ok(attempts::count(conn, &login_key(login), since)? < PER_LOGIN
        && attempts::count(conn, &address_key(ip), since)? < PER_ADDRESS)
}

pub fn sign_in_failed(conn: &Connection, login: &str, ip: &str, now: i64) -> Result<()> {
    attempts::add(conn, &login_key(login), now)?;
    attempts::add(conn, &address_key(ip), now)
}

/// The right password forgives the login's earlier mistakes, not the address's.
pub fn signed_in(conn: &Connection, login: &str) -> Result<()> {
    attempts::clear(conn, &login_key(login))
}

pub fn register_allowed(conn: &Connection, ip: &str, now: i64) -> Result<bool> {
    Ok(attempts::count(conn, &register_key(ip), now - REGISTER_WINDOW_MS)? < REGISTER_PER_ADDRESS)
}

pub fn registered(conn: &Connection, ip: &str, now: i64) -> Result<()> {
    attempts::add(conn, &register_key(ip), now)
}
