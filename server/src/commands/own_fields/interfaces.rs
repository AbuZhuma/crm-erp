//! Interfaces of the core on own tables (docs/068). Declaring one gives the table the
//! interface's required fields under its codes, so «Сегодня», «День» and the calendar
//! find the table as they find a package schema. While declared, those fields keep their
//! type and the choices the code knows; taking it back leaves fields and data.

use std::collections::BTreeMap;

use rusqlite::Connection;
use serde_json::json;

use super::{own_of, save};
use crate::commands::access::Access;
use crate::commands::{values, Journal};
use crate::db::collections::{Collection, Own};
use crate::error::ApiError;
use crate::fields::{Choice, Field, FieldDef, Options, Title};
use crate::packages::registry::Interface;
use crate::packages::InterfaceField;
use crate::packages::Registry;
use crate::wiki::core_interface;

fn interface<'a>(reg: &'a Registry, id: &str) -> Result<&'a Interface, ApiError> {
    reg.interfaces
        .get(id)
        .filter(|_| core_interface(id))
        .ok_or_else(|| {
            ApiError::invalid(
                "unknown_interface",
                format!("`{id}` is no interface of the core"),
            )
            .field("interface")
        })
}

pub fn declare(
    conn: &Connection,
    j: &mut Journal,
    reg: &Registry,
    a: &Access,
    t: &values::Target,
    id: &str,
    roles: &BTreeMap<String, String>,
) -> Result<Collection, ApiError> {
    let iface = interface(reg, id)?;
    let mut own = own_of(&t.coll)?;
    if own.implements.iter().any(|i| i == id) {
        return Ok(t.coll.clone());
    }
    give_roles(&mut own, iface, roles)?;
    let mut made = Vec::new();
    for need in iface.fields.iter().filter(|f| !f.optional) {
        if give(&mut own, need)? {
            made.push(need.id.clone());
        }
    }
    own.implements.push(id.to_string());
    let after = json!({ "interface": id, "fields": made, "roles": roles });
    save(
        conn,
        j,
        reg,
        a,
        &t.coll,
        &own,
        "interface_add",
        None,
        Some(after),
    )
}

pub fn undeclare(
    conn: &Connection,
    j: &mut Journal,
    reg: &Registry,
    a: &Access,
    t: &values::Target,
    id: &str,
) -> Result<Collection, ApiError> {
    let mut own = own_of(&t.coll)?;
    let Some(pos) = own.implements.iter().position(|i| i == id) else {
        return Err(ApiError::not_found("interface"));
    };
    own.implements.remove(pos);
    if let Ok(iface) = interface(reg, id) {
        for f in &mut own.fields {
            if iface
                .fields
                .iter()
                .any(|n| f.options.role.as_deref() == Some(n.id.as_str()))
            {
                f.options.role = None;
            }
        }
    }
    let before = json!({ "interface": id });
    save(
        conn,
        j,
        reg,
        a,
        &t.coll,
        &own,
        "interface_remove",
        Some(before),
        None,
    )
}

/// Fields of the table chosen to play fields of the interface under their own codes, such
/// as «Слово» for the front of a flashcard (docs/078): same type, one part each.
fn give_roles(
    own: &mut Own,
    iface: &Interface,
    roles: &BTreeMap<String, String>,
) -> Result<(), ApiError> {
    let bad =
        |need: &str, m: String| ApiError::invalid("invalid_role", m).field(format!("roles.{need}"));
    for (need_id, field_id) in roles {
        let Some(need) = iface.fields.iter().find(|f| &f.id == need_id) else {
            return Err(bad(
                need_id,
                format!("the interface has no field `{need_id}`"),
            ));
        };
        if roles.iter().any(|(n, f)| f == field_id && n != need_id) {
            return Err(bad(need_id, format!("`{field_id}` is given two parts")));
        }
        if field_id == need_id {
            continue;
        }
        if own.fields.iter().any(|f| &f.id == need_id) {
            return Err(bad(
                need_id,
                format!("the table has a field `{need_id}` already"),
            ));
        }
        let Some(f) = own.fields.iter_mut().find(|f| &f.id == field_id) else {
            return Err(bad(need_id, format!("no field `{field_id}` in the table")));
        };
        same_type(f, need)?;
        if f.options.role.as_ref().is_some_and(|r| r != need_id) {
            return Err(bad(
                need_id,
                format!("`{field_id}` plays another part already"),
            ));
        }
        f.options.role = Some(need_id.clone());
    }
    Ok(())
}

/// The table gets the field an interface needs: it has it already (missing choices are
/// added), a removed one of that code and type comes back, or a new one is made. `true`
/// when the field is new or came back.
fn give(own: &mut Own, need: &InterfaceField) -> Result<bool, ApiError> {
    if let Some(f) = own.fields.iter_mut().find(|f| answers(f, need)) {
        same_type(f, need)?;
        add_choices(f, need);
        return Ok(false);
    }
    if let Some(pos) = own.removed.iter().position(|f| f.id == need.id) {
        same_type(&own.removed[pos], need)?;
        let mut f = own.removed.remove(pos);
        f.required = false;
        add_choices(&mut f, need);
        own.fields.push(f);
        return Ok(true);
    }
    own.fields.push(new_field(need)?);
    Ok(true)
}

/// The field answering an interface field: the one with its code, or one that takes it
/// as its role, as a table moved from a package schema has (docs/076).
fn answers(f: &FieldDef, need: &InterfaceField) -> bool {
    f.id == need.id || f.options.role.as_deref() == Some(need.id.as_str())
}

fn same_type(f: &FieldDef, need: &InterfaceField) -> Result<(), ApiError> {
    if f.type_id == need.type_id {
        return Ok(());
    }
    Err(ApiError::conflict(
        "field_type_mismatch",
        format!(
            "The field `{}` is of type `{}`; the interface needs `{}`.",
            f.id, f.type_id, need.type_id
        ),
    )
    .details(json!({ "field": f.id, "type": need.type_id })))
}

/// Choices the code knows go into a field it reads; starting ones only into a new field.
fn add_choices(f: &mut FieldDef, need: &InterfaceField) {
    let needed: &[Choice] = &need.options;
    if needed.is_empty() || need.starting_options {
        return;
    }
    let list = f.options.options.get_or_insert_with(Vec::new);
    for c in needed {
        if !list.iter().any(|x| x.id == c.id) {
            list.push(c.clone());
        }
    }
}

/// A field as the interface describes it. A choice without known options is open: its
/// values come from people (a track, a phase).
fn new_field(need: &InterfaceField) -> Result<FieldDef, ApiError> {
    let choice = matches!(need.type_id.as_str(), "core.choice" | "core.multi");
    let options = Options {
        options: (choice && !need.options.is_empty()).then(|| need.options.clone()),
        open: (choice && need.options.is_empty()).then_some(true),
        target: need.target.clone(),
        ..Options::default()
    };
    let mut def = FieldDef {
        id: need.id.clone(),
        type_id: need.type_id.clone(),
        title: Title::Both(need.title.clone()),
        required: false,
        index: false,
        options,
    };
    let made = Field::new(def.clone()).map_err(anyhow::Error::msg)?;
    def.index = matches!(made.ty.columns(), [c] if c.suffix.is_empty());
    Ok(def)
}

/// Every declared interface still fits the structure: its required fields are there with
/// their type and the choices the code knows (docs/068).
pub fn check(reg: &Registry, own: &Own) -> Result<(), ApiError> {
    for id in &own.implements {
        let iface = interface(reg, id)?;
        for need in &iface.fields {
            let Some(f) = own.fields.iter().find(|f| answers(f, need)) else {
                if need.optional {
                    continue;
                }
                return Err(needed(id, &need.id, "is needed"));
            };
            if f.type_id != need.type_id {
                return Err(needed(
                    id,
                    &need.id,
                    &format!("must be of type `{}`", need.type_id),
                ));
            }
            if need.starting_options {
                continue;
            }
            let have = f.options.options.as_deref().unwrap_or_default();
            if let Some(c) = need
                .options
                .iter()
                .find(|c| !have.iter().any(|x| x.id == c.id))
            {
                return Err(needed(
                    id,
                    &need.id,
                    &format!("must keep the option `{}`", c.id),
                ));
            }
        }
    }
    Ok(())
}

fn needed(iface: &str, field: &str, what: &str) -> ApiError {
    ApiError::conflict(
        "field_in_interface",
        format!("The field `{field}` {what}: the table declares `{iface}`. Take the interface off first."),
    )
    .details(json!({ "interface": iface, "field": field }))
}
