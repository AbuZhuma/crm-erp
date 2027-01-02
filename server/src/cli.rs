//! Commands for the one who runs the server, from its terminal (docs/051):
//!
//! `server account reset-link <login> [--admin]` prints a one-time link to set the
//! account's password; with `--admin` the account also becomes a server administrator.
//! For when no administrator can sign in, such as on a server just moved.

use anyhow::{bail, Result};

use crate::auth::{admin, links};
use crate::config::Config;
use crate::db::{self, Db};

const USAGE: &str = "usage: server account reset-link <login> [--admin]";

pub async fn run(args: &[String]) -> Result<()> {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let (login, make_admin) = match words.as_slice() {
        ["account", "reset-link", login] => (login.to_string(), false),
        ["account", "reset-link", login, "--admin"] => (login.to_string(), true),
        _ => bail!("{USAGE}"),
    };
    let config = Config::from_env()?;
    let db = Db::open(&config.database_path)?;
    let url = reset_link(&db, &config.public_url, login.clone(), make_admin).await?;
    match url {
        Some(url) => {
            println!("{url}");
            eprintln!("The link works once, for 24 hours.");
            Ok(())
        }
        None => bail!("no account with the login {login:?}"),
    }
}

/// The link, or `None` with no such login.
pub async fn reset_link(
    db: &std::sync::Arc<Db>,
    public_url: &str,
    login: String,
    make_admin: bool,
) -> Result<Option<String>> {
    let now = db::now_ms();
    let code = db
        .write(move |c| admin::reset_by_login(c, &login, make_admin, now))
        .await?;
    Ok(code.map(|code| links::reset_url(public_url, &code)))
}
