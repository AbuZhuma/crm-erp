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
use crate::error::ApiError;
use crate::views::{Block, PageBlock};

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

pub fn apply(
    conn: &Connection,
    j: &mut Journal,
    env: &Env,
    caller: &Caller,
    ws_id: &str,
    input: Input,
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
        let blocks: Vec<PageBlock> = p
            .blocks
            .iter()
            .map(|b| {
                PageBlock::View(Block {
                    collection: keys[b.collection.as_str()].clone(),
                    ..b.clone()
                })
            })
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
    Ok(Made {
        section,
        collections,
        pages: made_pages,
        rules,
    })
}
