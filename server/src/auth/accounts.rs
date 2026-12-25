//! Client of the account service (abuzhuma): where to send the browser to sign in, and
//! the server-to-server exchange of the returned code for the account. See abuzhuma's
//! README, "Ecosystem: public IDs and sign-in for other services".

use anyhow::{bail, Context, Result};
use serde::Deserialize;

use crate::config::Config;
use crate::db::users::SignedIn;

#[derive(Deserialize)]
struct TokenResponse {
    user: RemoteUser,
}

#[derive(Deserialize)]
struct RemoteUser {
    public_id: String,
    username: String,
    created_at: String,
}

/// Percent-encode a query value: everything but unreserved characters.
fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub fn authorize_url(config: &Config, state: &str) -> String {
    format!(
        "{}/oauth/authorize?response_type=code&client_id={}&redirect_uri={}&state={}",
        config.accounts_url,
        encode(&config.client_id),
        encode(&config.callback_url()),
        encode(state),
    )
}

/// Where signing out sends the browser: the account service signs the visitor out there
/// too and sends them back to our «signed out» page (docs/028).
pub fn logout_url(config: &Config) -> String {
    format!(
        "{}/oauth/logout?client_id={}&next={}",
        config.accounts_url,
        encode(&config.client_id),
        encode(&config.signed_out_url()),
    )
}

/// Exchange a sign-in code for the account. Any failure (bad code, service down,
/// unexpected answer) is an error: the visitor is not signed in.
pub async fn exchange_code(
    http: &reqwest::Client,
    config: &Config,
    code: &str,
) -> Result<SignedIn> {
    let url = format!("{}/api/v1/oauth/token", config.accounts_url);
    let callback = config.callback_url();
    let resp = http
        .post(&url)
        .basic_auth(&config.client_id, Some(&config.client_secret))
        .form(&[
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", callback.as_str()),
        ])
        .send()
        .await
        .with_context(|| format!("POST {url}"))?;
    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        bail!("token exchange: {status} {body}");
    }
    let TokenResponse { user } = resp.json().await.context("token exchange: response")?;
    if !user.public_id.starts_with("AZ-") || user.username.is_empty() {
        bail!("token exchange: unexpected account {:?}", user.public_id);
    }
    Ok(SignedIn {
        public_id: user.public_id,
        username: user.username,
        account_created_at: user.created_at,
    })
}

/// Find an account by exact username or public ID, for inviting someone who may never
/// have signed in here. `Ok(None)`: there is no such account.
pub async fn lookup_user(
    http: &reqwest::Client,
    config: &Config,
    q: &str,
) -> Result<Option<SignedIn>> {
    let url = format!(
        "{}/api/v1/users/lookup?q={}",
        config.accounts_url,
        encode(q)
    );
    let resp = http
        .get(&url)
        .basic_auth(&config.client_id, Some(&config.client_secret))
        .send()
        .await
        .context("GET /api/v1/users/lookup")?;
    let status = resp.status();
    if status == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        bail!("user lookup: {status} {body}");
    }
    let user: RemoteUser = resp.json().await.context("user lookup: response")?;
    if !user.public_id.starts_with("AZ-") || user.username.is_empty() {
        bail!("user lookup: unexpected account {:?}", user.public_id);
    }
    Ok(Some(SignedIn {
        public_id: user.public_id,
        username: user.username,
        account_created_at: user.created_at,
    }))
}
