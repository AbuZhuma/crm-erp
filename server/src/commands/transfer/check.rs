//! Checks of a workspace file against this server's packages (docs/046): every schema
//! and field the file uses is here with the same type, and what the structure names
//! (processes, actions, rules, views, widgets, permissions) exists. JSON kept in columns
//! must read as the server reads it.

use std::collections::BTreeMap;

use serde::de::DeserializeOwned;
use serde_json::Value as Json;

use super::format::{Manifest, Problems, Structure};
use super::remap::is_id;
use crate::access::atoms;
use crate::db::collections::{parse_fields, Attached, AttachedAction, Own};
use crate::db::transfer::Row;
use crate::packages::own_logic::OwnDef;
use crate::packages::{own, Registry};
use crate::process::rule::Rule;
use crate::views::{Group, PageBlock};

pub fn schemas(reg: &Registry, m: &Manifest, p: &mut Problems) {
    for (id, sigs) in &m.schemas {
        let Some(s) = reg.schema(id) else {
            p.add("manifest", format!("schema `{id}` is not on this server"));
            continue;
        };
        for sig in sigs {
            match s.fields.iter().find(|f| f.id() == sig.id) {
                None => p.add(
                    "manifest",
                    format!("field `{id}.{}` is not on this server", sig.id),
                ),
                Some(f) if f.def.type_id != sig.type_id => p.add(
                    "manifest",
                    format!(
                        "field `{id}.{}` is `{}` here and `{}` in the file",
                        sig.id, f.def.type_id, sig.type_id
                    ),
                ),
                Some(_) => {}
            }
        }
    }
}

fn text<'r>(row: &'r Row, key: &str) -> &'r str {
    row.get(key).and_then(Json::as_str).unwrap_or_default()
}

/// A column that keeps JSON, read as the server reads it.
fn parsed<T: DeserializeOwned>(row: &Row, key: &str, at: &str, p: &mut Problems) -> Option<T> {
    match serde_json::from_str(text(row, key)) {
        Ok(v) => Some(v),
        Err(e) => {
            p.add(format!("{at}.{key}"), e);
            None
        }
    }
}

fn collection(reg: &Registry, m: &Manifest, row: &Row, at: &str, p: &mut Problems) {
    let schema = text(row, "schema_id");
    if own::is_own(schema) {
        own_table(reg, row, schema, at, p);
    } else if !m.schemas.contains_key(schema) {
        p.add(at, format!("schema `{schema}` is not in the manifest"));
    }
    if let Err(e) = parse_fields(text(row, "fields")) {
        p.add(format!("{at}.fields"), e);
    }
    for a in parsed::<Vec<Attached>>(row, "processes", at, p).unwrap_or_default() {
        match &a.def {
            Some(d) if d.def.is_none() => {
                p.add(at, format!("own process `{}` does not read", a.process))
            }
            Some(_) => {}
            None if !reg.processes.contains_key(&a.process) => {
                p.add(at, format!("process `{}` is not on this server", a.process));
            }
            None => {}
        }
    }
    for a in parsed::<Vec<AttachedAction>>(row, "actions", at, p).unwrap_or_default() {
        match &a.def {
            Some(d) if d.def.is_none() => {
                p.add(at, format!("own action `{}` does not read", a.action))
            }
            Some(_) => {}
            None if !reg.actions.contains_key(&a.action) => {
                p.add(at, format!("action `{}` is not on this server", a.action));
            }
            None => {}
        }
    }
}

/// An own table carries its structure in the row; its schema ID must be its own.
/// Its declared interfaces (docs/068) must be of this server and fit the structure.
fn own_table(reg: &Registry, row: &Row, schema: &str, at: &str, p: &mut Problems) {
    if schema != own::schema_id(text(row, "id")) {
        p.add(at, format!("schema `{schema}` belongs to another table"));
    }
    match Own::parse(text(row, "own")) {
        Err(e) => p.add(format!("{at}.own"), e),
        Ok(o) => {
            if let Err(e) = crate::commands::own_fields::check_interfaces(reg, &o) {
                p.add(format!("{at}.own"), e.message);
            }
        }
    }
}

fn page(reg: &Registry, row: &Row, at: &str, p: &mut Problems) {
    for b in parsed::<Vec<PageBlock>>(row, "blocks", at, p).unwrap_or_default() {
        match b {
            PageBlock::View(v) if !reg.views.contains_key(&v.view) => {
                p.add(at, format!("view `{}` is not on this server", v.view));
            }
            PageBlock::Widget(w) => match (&w.widget, &w.def) {
                (Some(id), _) if !reg.widgets.contains_key(id) => {
                    p.add(at, format!("widget `{id}` is not on this server"));
                }
                (None, Some(d)) if crate::metrics::widget::data_of(&d.kind).is_none() => {
                    p.add(
                        at,
                        format!("widget kind `{}` is not on this server", d.kind),
                    );
                }
                _ => {}
            },
            _ => {}
        }
    }
}

fn rule(reg: &Registry, row: &Row, at: &str, p: &mut Problems) {
    let id = text(row, "rule");
    // An own rule (docs/058) carries its definition in the row.
    if row.get("def").is_some_and(|d| !d.is_null()) {
        match parsed::<OwnDef<Rule>>(row, "def", at, p) {
            Some(d) if d.def.is_none() => p.add(at, format!("own rule `{id}` does not read")),
            _ => {}
        }
    } else if !reg.rules.contains_key(id) {
        p.add(at, format!("rule `{id}` is not on this server"));
    }
    parsed::<BTreeMap<String, String>>(row, "targets", at, p);
}

fn role(reg: &Registry, row: &Row, at: &str, p: &mut Problems) {
    for atom in parsed::<Vec<String>>(row, "permissions", at, p).unwrap_or_default() {
        if !atoms::known(reg, &atom) {
            p.add(at, format!("permission `{atom}` is not on this server"));
        }
    }
}

fn assignment(reg: &Registry, row: &Row, at: &str, p: &mut Problems) {
    let id = text(row, "role_id");
    if !is_id(id) && !reg.roles.contains_key(id) {
        p.add(at, format!("role `{id}` is not on this server"));
    }
}

pub fn structure(reg: &Registry, m: &Manifest, s: &Structure, p: &mut Problems) {
    for (table, rows) in &s.tables {
        for (n, row) in rows.iter().enumerate() {
            let at = format!("{table}.{n}");
            match table.as_str() {
                "collections" => collection(reg, m, row, &at, p),
                "pages" => page(reg, row, &at, p),
                "forms" => {
                    parsed::<Vec<Group>>(row, "layout", &at, p);
                }
                "rules" => rule(reg, row, &at, p),
                "roles" => role(reg, row, &at, p),
                "role_assignments" => assignment(reg, row, &at, p),
                _ => {}
            }
        }
    }
}
