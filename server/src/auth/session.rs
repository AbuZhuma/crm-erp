//! Cookies of this service: the session (`crm_sid`) and the short-lived sign-in state
//! (`crm_signin`). Names differ from abuzhuma's, so both can run on localhost side by side.

use axum::http::{header, HeaderMap, HeaderValue};
use sha2::{Digest, Sha256};

pub const SESSION_COOKIE: &str = "crm_sid";
pub const SESSION_DAYS: i64 = 180;
const SIGNIN_COOKIE: &str = "crm_signin";
const SIGNIN_MAX_AGE_SECS: u32 = 600;

/// A random token for a cookie, and its hash for the database.
pub fn new_token() -> (String, String) {
    let mut buf = [0u8; 32];
    getrandom::fill(&mut buf).expect("os rng");
    let token = hex::encode(buf);
    let hash = token_hash(&token);
    (token, hash)
}

pub fn token_hash(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

fn cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .find_map(|c| {
            let (k, v) = c.trim().split_once('=')?;
            (k == name && !v.is_empty()).then_some(v)
        })
}

fn header_value(s: String) -> HeaderValue {
    HeaderValue::from_str(&s).expect("cookie header")
}

fn secure_flag(secure: bool) -> &'static str {
    if secure {
        "; Secure"
    } else {
        ""
    }
}

pub fn session_token(headers: &HeaderMap) -> Option<&str> {
    cookie(headers, SESSION_COOKIE)
}

pub fn set_session_cookie(token: &str, secure: bool) -> HeaderValue {
    let max_age = SESSION_DAYS * 24 * 3600;
    header_value(format!(
        "{SESSION_COOKIE}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age}{}",
        secure_flag(secure)
    ))
}

pub fn clear_session_cookie() -> HeaderValue {
    header_value(format!(
        "{SESSION_COOKIE}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0"
    ))
}

/// Sign-in in progress: the `state` sent to the account service and the page to return to.
/// `SameSite=Lax` is enough: the browser comes back by a top-level navigation.
pub fn set_signin_cookie(state: &str, next: &str, secure: bool) -> HeaderValue {
    header_value(format!(
        "{SIGNIN_COOKIE}={state}.{}; Path=/auth; HttpOnly; SameSite=Lax; Max-Age={SIGNIN_MAX_AGE_SECS}{}",
        hex::encode(next),
        secure_flag(secure)
    ))
}

pub fn clear_signin_cookie() -> HeaderValue {
    header_value(format!(
        "{SIGNIN_COOKIE}=; Path=/auth; HttpOnly; SameSite=Lax; Max-Age=0"
    ))
}

/// (state, next page) of the sign-in in progress.
pub fn signin_state(headers: &HeaderMap) -> Option<(String, String)> {
    let (state, next) = cookie(headers, SIGNIN_COOKIE)?.split_once('.')?;
    let next = String::from_utf8(hex::decode(next).ok()?).ok()?;
    Some((state.to_string(), next))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signin_state_round_trip() {
        let set = set_signin_cookie("abc", "/profile?x=1&y=ж", true);
        let value = set.to_str().unwrap().split(';').next().unwrap().to_string();
        let mut headers = HeaderMap::new();
        headers.insert(header::COOKIE, HeaderValue::from_str(&value).unwrap());
        let (state, next) = signin_state(&headers).unwrap();
        assert_eq!(state, "abc");
        assert_eq!(next, "/profile?x=1&y=ж");
    }

    #[test]
    fn tokens_hash_consistently() {
        let (token, hash) = new_token();
        assert_eq!(token.len(), 64);
        assert_eq!(token_hash(&token), hash);
    }
}
