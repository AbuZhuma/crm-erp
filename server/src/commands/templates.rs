//! A section from a template (docs/015): the section, its collections with their first
//! records and its pages, in one transaction. Templates were checked at start, so only
//! the place, the rights and the limits can refuse.

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use super::access::{self, Need};
use super::collections::{self as coll, New};
use super::sections::{self as sec, Place};
use super::{clean_name, pages, Caller, Env, Journal};
use crate::db::collections::Collection;
use crate::db::pages::Page;
use crate::db::sections::Section;
use crate::db::{collections as db_collections, sections as db_sections};
use crate::error::ApiError;
use crate::metrics::widget::WidgetBlock;
use crate::packages::spaces::{bound, Bound};
use crate::packages::Registry;
use crate::views::{Block, PageBlock};
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    pub template: String,
    /// Defaults to the template's title in the caller's language.
    pub name: Option<String>,
    pub parent_id: Option<String>,
    pub position: Option<i64>,
}

/// Everything the template made, so the client needs no second request.
#[derive(Serialize)]
pub struct Made {
    pub section: Section,
    pub collections: Vec<Collection>,
    pub pages: Vec<Page>,
    pub rules: Vec<crate::db::rules::RuleRow>,
}

/// Collections made by the templates of one command, by template and key: widgets of a
/// later template find the tables of an earlier one here.
pub type Placed = HashMap<String, HashMap<String, String>>;

pub fn apply(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    ws_id: &str,
    input: Input,
) -> Result<Made, ApiError> {
    apply_in(conn, j, env, caller, ws_id, input, &mut Placed::new())
}

pub fn apply_in(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    ws_id: &str,
    input: Input,
    placed: &mut Placed,
) -> Result<Made, ApiError> {
    let reg = &env.reg;
    let a = access::workspace(conn, env, caller, ws_id, Need::Write)?;
    let t = reg.templates.get(&input.template).ok_or_else(|| {
        ApiError::invalid("unknown_template", "no such template").field("template")
    })?;
    let lang = caller.user.lang.as_deref().unwrap_or("ru");
    let name = clean_name(input.name.as_deref().unwrap_or(t.title.get(lang)), "name")?;
    let place = Place {
        parent_id: input.parent_id,
        position: input.position,
        kind: "section",
    };
    let section = sec::insert(conn, j, &a, name, place, Some(t.id.clone()))?;
    let mut keys: HashMap<&str, String> = HashMap::new();
    let mut collections = Vec::new();
    for c in &t.collections {
        let new = New {
            section_id: &section.id,
            schema: &c.schema,
            name: clean_name(c.name.get(lang), "name")?,
            position: None,
            datasets: &c.datasets,
            own: false,
        };
        let mut made = coll::insert(conn, j, reg, &a, new)?;
        for id in &c.processes {
            let p = reg
                .processes
                .get(id)
                .ok_or_else(|| anyhow::anyhow!("template {} names process {id}", t.id))?;
            made = super::processes::attach_checked(conn, j, reg, &a, &made, p)?;
        }
        keys.insert(&c.key, made.id.clone());
        collections.push(made);
    }
    // Actions last: their targets may be collections made after theirs.
    for (c, made) in t.collections.iter().zip(collections.iter_mut()) {
        for ta in &c.actions {
            let d = reg
                .actions
                .get(&ta.action)
                .ok_or_else(|| anyhow::anyhow!("template {} names action {}", t.id, ta.action))?;
            let targets = ta
                .targets
                .iter()
                .map(|(k, key)| (k.clone(), keys[key.as_str()].clone()))
                .collect();
            *made = super::actions::attach_checked(conn, j, env, &a, made, d, targets, true)?;
        }
    }
    let mut made_pages = Vec::new();
    for p in &t.pages {
        let mut blocks = Vec::new();
        for b in &p.blocks {
            match b {
                PageBlock::View(b) => blocks.push(PageBlock::View(Block {
                    collection: keys[b.collection.as_str()].clone(),
                    ..b.clone()
                })),
                PageBlock::Widget(w) => {
                    // A widget whose tables are not in the workspace is left out.
                    if let Some(w) = bind_widget(conn, reg, ws_id, w, &keys, placed)? {
                        blocks.push(PageBlock::Widget(w));
                    }
                }
            }
        }
        // What the template names from packages is copied into its blocks (docs/070).
        let blocks = blocks
            .into_iter()
            .map(|b| super::block_defs::keep(reg, b))
            .collect();
        let name = clean_name(p.name.get(lang), "name")?;
        made_pages.push(pages::insert(conn, j, &a, &section.id, name, None, blocks)?);
    }
    let mut rules = Vec::new();
    for tr in &t.rules {
        let input = super::rules::EnableInput {
            rule: tr.rule.clone(),
            targets: tr
                .targets
                .iter()
                .map(|(k, c)| (k.clone(), keys[c.as_str()].clone()))
                .collect(),
            timezone: None,
        };
        let tz = (caller.user.timezone.as_str(), true);
        rules.push(super::rules::enable_checked(
            conn,
            j,
            reg,
            &a,
            &section.id,
            input,
            tz,
        )?);
    }
    let own = keys.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
    placed.insert(t.id.clone(), own);
    Ok(Made {
        section,
        collections,
        pages: made_pages,
        rules,
    })
}

/// The widget with its targets bound to collection IDs; `None` if one has no table.
fn bind_widget(
    conn: &Connection,
    reg: &Registry,
    ws_id: &str,
    w: &WidgetBlock,
    keys: &HashMap<&str, String>,
    placed: &Placed,
) -> Result<Option<WidgetBlock>, ApiError> {
    let mut targets = BTreeMap::new();
    for (k, value) in &w.targets {
        let found = match bound(value) {
            Bound::Own(key) => keys.get(key).cloned(),
            Bound::Other { template, key } => match placed.get(template) {
                Some(m) => m.get(key).cloned(),
                None => made_before(conn, reg, ws_id, template, key)?,
            },
        };
        let Some(id) = found else { return Ok(None) };
        targets.insert(k.clone(), id);
    }
    Ok(Some(WidgetBlock {
        targets,
        ..w.clone()
    }))
}

/// The table `key` of a section made earlier from `template`: the first live one of its
/// schema there.
fn made_before(
    conn: &Connection,
    reg: &Registry,
    ws_id: &str,
    template: &str,
    key: &str,
) -> Result<Option<String>, ApiError> {
    let schema = reg
        .templates
        .get(template)
        .and_then(|t| t.collections.iter().find(|c| c.key == key))
        .map(|c| c.schema.clone());
    let Some(schema) = schema else {
        return Ok(None);
    };
    let section = db_sections::list(conn, ws_id)?
        .into_iter()
        .find(|s| s.archived_at.is_none() && s.template_id.as_deref() == Some(template));
    let Some(section) = section else {
        return Ok(None);
    };
    Ok(db_collections::list(conn, ws_id)?
        .into_iter()
        .find(|c| c.section_id == section.id && c.archived_at.is_none() && c.schema_id == schema)
        .map(|c| c.id))
}
