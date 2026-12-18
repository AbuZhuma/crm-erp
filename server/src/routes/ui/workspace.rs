//! `/w/{ws}/...`: the workspace application. The server draws the shell (top bar, the
//! section tree, the page title) and puts everything the scripts start from into the
//! page as JSON: the workspace, the caller's rights, sections, collections, members and,
//! on a section, the first page of records. The scripts then draw the work area at once,
//! without a request of their own, and move between pages without reloading.

use askama::Template;
use axum::{
    extract::{OriginalUri, Path, State},
    http::StatusCode,
};
use serde::Serialize;

use super::home::caller;
use super::script_json;
use crate::auth::PageUser;
use crate::commands::{list, mine, read, Caller, Env};
use crate::db::collections::Collection;
use crate::db::sections::Section;
use crate::db::workspaces::Workspace;
use crate::error::{ApiError, AppResult};
use crate::i18n::Locale;
use crate::routes::{pages, render, Shell};
use crate::AppState;

/// Records drawn with the page; the table asks for more as it scrolls.
const FIRST_PAGE: &str = "100";

#[derive(Serialize)]
struct BootUser {
    public_id: String,
    username: String,
    timezone: String,
}

#[derive(Serialize)]
struct BootWorkspace {
    id: String,
    name: String,
    archived: bool,
}

#[derive(Serialize)]
struct BootMember {
    id: String,
    public_id: String,
    username: String,
    owner: bool,
}

#[derive(Serialize)]
struct FirstRecords {
    collection: String,
    page: list::RecordPage,
}

#[derive(Serialize)]
struct Boot {
    version: &'static str,
    lang: &'static str,
    user: BootUser,
    workspace: Workspace,
    /// Every workspace of the user, for the switcher.
    workspaces: Vec<BootWorkspace>,
    mine: mine::Mine,
    sections: Vec<Section>,
    collections: Vec<Collection>,
    members: Vec<BootMember>,
    /// The section in the address, if the caller sees it.
    section: Option<String>,
    first: Option<FirstRecords>,
}

/// A section in the server-drawn side panel; the scripts redraw it as a tree.
pub struct TreeRow {
    pub id: String,
    pub name: String,
    pub depth: usize,
}

#[derive(Template)]
#[template(path = "workspace.html")]
struct WorkspaceTpl {
    t: Locale,
    shell: Shell,
    title: String,
    tree: Vec<TreeRow>,
    current: Option<String>,
    ws_id: String,
    boot: String,
}

/// `/w/{ws}`
pub async fn root(
    state: State<AppState>,
    t: Locale,
    user: PageUser,
    Path(ws): Path<String>,
    uri: OriginalUri,
) -> AppResult {
    show(state, t, user, ws, String::new(), uri).await
}

/// `/w/{ws}/{*rest}`: every page of the workspace is the same shell.
pub async fn nested(
    state: State<AppState>,
    t: Locale,
    user: PageUser,
    Path((ws, rest)): Path<(String, String)>,
    uri: OriginalUri,
) -> AppResult {
    show(state, t, user, ws, rest, uri).await
}

async fn show(
    State(state): State<AppState>,
    t: Locale,
    PageUser(user): PageUser,
    ws: String,
    rest: String,
    OriginalUri(uri): OriginalUri,
) -> AppResult {
    let c = caller(user.clone());
    let env = state.env();
    let section = rest
        .strip_prefix("s/")
        .map(|s| s.split('/').next().unwrap_or_default().to_string());
    let collection = uri.query().and_then(query_collection);
    let lang = t.lang;
    let built = state
        .db
        .read(move |conn| Ok(boot(conn, &env, &c, &ws, section, collection, lang.code())))
        .await?;
    let boot = match built {
        Ok(b) => b,
        Err(e) if e.status == StatusCode::NOT_FOUND => return pages::not_found(t).await,
        Err(e) => return Err(anyhow::anyhow!("workspace page: {}", e.message).into()),
    };
    let section_id = boot.section.clone();
    let title = section_id
        .as_ref()
        .and_then(|id| boot.sections.iter().find(|s| &s.id == id))
        .map_or_else(|| boot.workspace.name.clone(), |s| s.name.clone());
    let page = WorkspaceTpl {
        shell: Shell::new(user, "workspace", uri.path()).in_workspace(&boot.workspace),
        tree: tree(&boot.sections),
        current: section_id,
        ws_id: boot.workspace.id.clone(),
        boot: script_json(&boot),
        title,
        t,
    };
    render(StatusCode::OK, page)
}

/// `?c=<collection>` from the query string.
fn query_collection(query: &str) -> Option<String> {
    query
        .split('&')
        .find_map(|p| p.strip_prefix("c="))
        .map(str::to_string)
}

fn boot(
    conn: &rusqlite::Connection,
    env: &Env,
    c: &Caller,
    ws: &str,
    section: Option<String>,
    collection: Option<String>,
    lang: &'static str,
) -> Result<Boot, ApiError> {
    let workspace = read::workspace(conn, env, c, ws)?;
    let mine = mine::mine(conn, env, c, ws)?;
    let sections: Vec<Section> = read::sections(conn, env, c, ws)?
        .into_iter()
        .filter(|s| s.archived_at.is_none())
        .collect();
    let collections: Vec<Collection> = read::collections(conn, env, c, ws)?
        .into_iter()
        .filter(|x| x.archived_at.is_none())
        .collect();
    let members = read::members(conn, env, c, ws)?
        .into_iter()
        .filter(|m| m.status == "active")
        .map(|m| BootMember {
            id: m.id,
            public_id: m.user.public_id,
            username: m.user.username,
            owner: m.owner,
        })
        .collect();
    let workspaces = read::workspaces(conn, c)?
        .into_iter()
        .map(|w| BootWorkspace {
            archived: w.archived_at.is_some(),
            id: w.id,
            name: w.name,
        })
        .collect();
    let section = section.filter(|id| sections.iter().any(|s| &s.id == id));
    // The collection the section opens on: the one asked for, or its first readable.
    let first_coll = section.clone().and_then(|sec| {
        let readable = |x: &&Collection| {
            x.section_id == sec
                && mine
                    .collections
                    .get(&x.id)
                    .is_some_and(|r| r.can.contains(&"records.read"))
        };
        let mut own = collections.iter().filter(readable);
        match &collection {
            Some(id) => own.find(|x| &x.id == id),
            None => own.min_by_key(|x| x.position),
        }
        .map(|x| x.id.clone())
    });
    let first = match first_coll {
        Some(coll) => {
            let params = [("limit".to_string(), FIRST_PAGE.to_string())];
            let page = list::records(conn, env, c, ws, &coll, &params)?;
            Some(FirstRecords {
                collection: coll,
                page,
            })
        }
        None => None,
    };
    Ok(Boot {
        version: crate::ASSET_VERSION,
        lang,
        user: BootUser {
            public_id: c.user.public_id.clone(),
            username: c.user.username.clone(),
            timezone: c.user.timezone.clone(),
        },
        workspace,
        workspaces,
        mine,
        sections,
        collections,
        members,
        section,
        first,
    })
}

/// Sections in tree order (parents before children, siblings by position) with depth.
/// A section whose parent the caller does not see stands at the top.
fn tree(sections: &[Section]) -> Vec<TreeRow> {
    fn walk(all: &[Section], parent: Option<&str>, depth: usize, out: &mut Vec<TreeRow>) {
        let shown = |id: &str| all.iter().any(|s| s.id == id);
        let mut kids: Vec<&Section> = all
            .iter()
            .filter(|s| match (parent, s.parent_id.as_deref()) {
                (None, None) => true,
                (None, Some(p)) => !shown(p),
                (Some(want), got) => got == Some(want),
            })
            .collect();
        kids.sort_by_key(|s| s.position);
        for s in kids {
            out.push(TreeRow {
                id: s.id.clone(),
                name: s.name.clone(),
                depth,
            });
            walk(all, Some(&s.id), depth + 1, out);
        }
    }
    let mut out = Vec::new();
    walk(sections, None, 0, &mut out);
    out
}

impl Shell {
    /// The top bar shows the workspace switcher.
    pub fn in_workspace(mut self, ws: &Workspace) -> Self {
        self.workspace = Some((ws.id.clone(), ws.name.clone()));
        self
    }
}
