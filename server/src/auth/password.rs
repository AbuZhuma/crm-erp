//! Logins, names and passwords of accounts (docs/051). Only an Argon2id hash of a
//! password is stored; hashing is slow on purpose, so it runs off the async threads.

use argon2::password_hash::{phc::PasswordHash, PasswordHasher, PasswordVerifier};
use argon2::Argon2;
use std::ops::RangeInclusive;
use std::sync::OnceLock;

pub const LOGIN_LEN: RangeInclusive<usize> = 3..=32;
pub const PASSWORD_LEN: RangeInclusive<usize> = 10..=200;
pub const NAME_MAX: usize = 100;

/// Latin letters, digits, `_`, `.`, `-`.
pub fn login_ok(login: &str) -> bool {
    LOGIN_LEN.contains(&login.len())
        && login
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
}

pub fn password_ok(password: &str) -> bool {
    PASSWORD_LEN.contains(&password.chars().count())
}

/// A name to show: trimmed, one line, at most [`NAME_MAX`] characters; `Ok(None)` when
/// empty (the login is shown instead).
pub fn clean_name(name: &str) -> Result<Option<String>, ()> {
    let name = name.trim();
    if name.chars().count() > NAME_MAX || name.chars().any(char::is_control) {
        return Err(());
    }
    Ok((!name.is_empty()).then(|| name.to_string()))
}

fn hash_now(password: &str) -> anyhow::Result<String> {
    Ok(Argon2::default()
        .hash_password(password.as_bytes())
        .map_err(|e| anyhow::anyhow!("hash password: {e}"))?
        .to_string())
}

/// With no hash (an unknown login, an account without a password) the same work is done
/// against a stand-in, so the time of the answer does not tell whether a login exists.
fn verify_now(hash: Option<&str>, password: &str) -> bool {
    static STAND_IN: OnceLock<String> = OnceLock::new();
    let known = hash.is_some();
    let hash = hash.unwrap_or_else(|| {
        STAND_IN.get_or_init(|| hash_now("a password nobody has").unwrap_or_default())
    });
    let Ok(parsed) = PasswordHash::new(hash) else {
        return false;
    };
    let ok = Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok();
    ok && known
}

pub async fn hash(password: String) -> anyhow::Result<String> {
    tokio::task::spawn_blocking(move || hash_now(&password)).await?
}

pub async fn verify(hash: Option<String>, password: String) -> bool {
    tokio::task::spawn_blocking(move || verify_now(hash.as_deref(), &password))
        .await
        .unwrap_or(false)
}

/// A new user ID: `U-` and 8 characters of Crockford's base32 (40 bits).
pub fn new_user_id() -> String {
    const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
    let mut buf = [0u8; 8];
    getrandom::fill(&mut buf).expect("os rng");
    let tail: String = buf
        .iter()
        .map(|b| ALPHABET[(b & 31) as usize] as char)
        .collect();
    format!("U-{tail}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logins_and_passwords_are_checked() {
        assert!(login_ok("aibek.k_1-2"));
        assert!(!login_ok("ab"));
        assert!(!login_ok("айбек"));
        assert!(!login_ok("a b c"));
        assert!(!login_ok(&"a".repeat(33)));
        assert!(password_ok("0123456789"));
        assert!(!password_ok("012345678"));
        assert_eq!(clean_name("  "), Ok(None));
        assert_eq!(clean_name(" Айбек "), Ok(Some("Айбек".into())));
        assert!(clean_name("a\nb").is_err());
        let id = new_user_id();
        assert!(id.starts_with("U-") && id.len() == 10, "{id}");
    }

    #[test]
    fn a_hash_checks_only_its_password() {
        let h = hash_now("correct horse battery").unwrap();
        assert!(h.starts_with("$argon2id$"));
        assert!(verify_now(Some(&h), "correct horse battery"));
        assert!(!verify_now(Some(&h), "wrong horse battery"));
        assert!(
            !verify_now(None, "a password nobody has"),
            "no hash, no entry"
        );
    }
}
