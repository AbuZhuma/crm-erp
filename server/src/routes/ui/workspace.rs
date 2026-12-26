//! `/w/{ws}/...`: the workspace application. The server draws the shell (top bar, the
//! section tree, the page title) and puts everything the scripts start from into the
//! page as JSON: the workspace, the caller's rights, sections, collections, members and,
//! on a section, the first page of records. The scripts then draw the work area at once,
//! without a request of their own, and move between pages without reloading.

use super::boot::{boot, At};
use super::home::caller;
use super::script_json;
use crate::auth::PageUser;
use crate::db::sections::Section;
use crate::db::workspaces::Workspace;
use crate::error::AppResult;
use crate::i18n::Locale;
use crate::routes::{pages, personal, render, Shell};
use crate::AppState;
use askama::Template;
use axum::{
    extract::{OriginalUri, Path, State},
    http::StatusCode,
};

/// A section in the server-drawn side panel; the scripts redraw it as a tree.
pub struct TreeRow {
    pub id: String,
    pub name: String,
    pub depth: usize,
    /// A category: a heading without a page of its own.
    pub heading: bool,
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
    let collection = uri.query().and_then(|q| query_value(q, "c"));
    let page = uri.query().and_then(|q| query_value(q, "page"));
    let lang = t.lang;
    let built = state
        .db
        .read(move |conn| {
            let at = At {
                section,
                collection,
                page,
            };
            let watches =
                crate::commands::stopwatch::of_user(conn, &env, &c).map_err(anyhow::Error::from)?;
            Ok((boot(conn, &env, &c, &ws, at, lang.code()), watches))
        })
        .await?;
    let (built, watches) = built;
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
    let who = user.clone();
    let page = WorkspaceTpl {
        shell: Shell::new(user, "workspace", uri.path())
            .in_workspace(&boot.workspace)
            .with_stopwatch(watches, t.code),
        tree: tree(&boot.sections),
        current: section_id,
        ws_id: boot.workspace.id.clone(),
        boot: script_json(&boot),
        title,
        t,
    };
    personal(render(StatusCode::OK, page), &who)
}

/// `?<key>=<value>` from the query string; IDs need no decoding.
fn query_value(query: &str, key: &str) -> Option<String> {
    query
        .split('&')
        .find_map(|p| p.strip_prefix(key)?.strip_prefix('='))
        .map(str::to_string)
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
                heading: s.is_category(),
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
