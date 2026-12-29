//! What the workspace page carries for its scripts (`<script type="application/json">`):
//! the workspace, the caller's rights, sections, collections, pages, forms, members and,
//! on a section, the first records it opens on, read under the same rules as the API.

use serde::Serialize;

use crate::commands::{forms, list, mine, pages, read, Caller, Env};
use crate::db::collections::Collection;
use crate::db::forms::Form;
use crate::db::pages::Page;
use crate::db::sections::Section;
use crate::db::workspaces::Workspace;
use crate::error::ApiError;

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
    /// `<page>:<block index>` when the records are a block's, with its sort and filters.
    #[serde(skip_serializing_if = "Option::is_none")]
    block: Option<String>,
    page: list::RecordPage,
}

#[derive(Serialize)]
pub struct Boot {
    version: &'static str,
    lang: &'static str,
    user: BootUser,
    pub workspace: Workspace,
    /// Every workspace of the user, for the switcher.
    workspaces: Vec<BootWorkspace>,
    mine: mine::Mine,
    pub sections: Vec<Section>,
    collections: Vec<Collection>,
    /// Live pages of the sections the caller sees, and live own forms.
    pages: Vec<Page>,
    forms: Vec<Form>,
    members: Vec<BootMember>,
    /// The section in the address, if the caller sees it.
    pub section: Option<String>,
    first: Option<FirstRecords>,
}

/// Where in the workspace the address points.
pub struct At {
    pub section: Option<String>,
    pub collection: Option<String>,
    pub page: Option<String>,
}

pub fn boot(
    conn: &rusqlite::Connection,
    env: &Env,
    c: &Caller,
    ws: &str,
    at: At,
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
    let pages: Vec<Page> = pages::all(conn, env, c, ws)?
        .into_iter()
        .filter(|p| p.archived_at.is_none())
        .collect();
    let forms: Vec<Form> = forms::all(conn, env, c, ws)?
        .into_iter()
        .filter(|f| f.archived_at.is_none())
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
    let section = at.section.filter(|id| sections.iter().any(|s| &s.id == id));
    let readable = |coll: &str| {
        mine.collections
            .get(coll)
            .is_some_and(|r| r.can.contains(&"records.read"))
    };
    let first = match &section {
        None => None,
        Some(sec) => {
            let mut own: Vec<&Page> = pages.iter().filter(|p| &p.section_id == sec).collect();
            own.sort_by_key(|p| p.position);
            if own.is_empty() {
                first_of_collection(conn, env, c, ws, &collections, sec, at.collection, readable)?
            } else {
                let page = own
                    .iter()
                    .find(|p| at.page.as_ref() == Some(&p.id))
                    .unwrap_or(&own[0]);
                first_of_page(conn, env, c, ws, page, readable)?
            }
        }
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
        pages,
        forms,
        members,
        section,
        first,
    })
}

/// A section without pages opens on a collection: the one asked for, or its first.
#[allow(clippy::too_many_arguments)]
fn first_of_collection(
    conn: &rusqlite::Connection,
    env: &Env,
    c: &Caller,
    ws: &str,
    collections: &[Collection],
    section: &str,
    asked: Option<String>,
    readable: impl Fn(&str) -> bool,
) -> Result<Option<FirstRecords>, ApiError> {
    let mut own = collections
        .iter()
        .filter(|x| x.section_id == section && readable(&x.id));
    let Some(coll) = (match &asked {
        Some(id) => own.find(|x| &x.id == id),
        None => own.min_by_key(|x| x.position),
    }) else {
        return Ok(None);
    };
    let params = [("limit".to_string(), FIRST_PAGE.to_string())];
    Ok(Some(FirstRecords {
        collection: coll.id.clone(),
        block: None,
        page: list::records(conn, env, c, ws, &coll.id, &params)?,
    }))
}

/// A page opens with the records of its first block the caller reads.
fn first_of_page(
    conn: &rusqlite::Connection,
    env: &Env,
    c: &Caller,
    ws: &str,
    page: &Page,
    readable: impl Fn(&str) -> bool,
) -> Result<Option<FirstRecords>, ApiError> {
    let found = page.blocks.iter().enumerate().find_map(|(n, b)| {
        let b = b.view()?;
        let view = env.reg.views.get(&b.view)?;
        // A form and a notebook do not open with a page of the list.
        let listed = matches!(view.view_kind.as_str(), "core.table" | "core.cards");
        (listed && readable(&b.collection)).then_some((n, b, view))
    });
    let Some((n, block, view)) = found else {
        return Ok(None);
    };
    let mut params = block.list_params(view.sort.as_ref(), &view.filters);
    params.push(("limit".to_string(), FIRST_PAGE.to_string()));
    // A block whose settings no longer fit its collection opens without the first page.
    let Ok(records) = list::records(conn, env, c, ws, &block.collection, &params) else {
        return Ok(None);
    };
    Ok(Some(FirstRecords {
        collection: block.collection.clone(),
        block: Some(format!("{}:{n}", page.id)),
        page: records,
    }))
}
