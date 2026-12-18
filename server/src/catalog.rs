//! The catalog: every package and detail as JSON, built from the registry. The wiki
//! (stage 3) and the section builder read it; `/api/v1/catalog` serves it.

use serde_json::{json, Value as Json};

use crate::access::atoms::ATOMS;
use crate::fields::{currencies, type_ops, Field, TYPES};
use crate::packages::registry::package_of;
use crate::packages::registry::Role;
use crate::packages::{Registry, Schema};

/// A field as the catalog and the API reference show it.
pub fn field_json(f: &Field) -> Json {
    let mut v = serde_json::to_value(&f.def).unwrap_or_default();
    v["value"] = f.ty.schema();
    v["ops"] = json!(f.ty.ops().iter().map(|o| o.name()).collect::<Vec<_>>());
    v
}

fn schema_json(reg: &Registry, s: &Schema) -> Json {
    json!({
        "id": s.id,
        "kind": "schema",
        "package": s.package,
        "title": s.title,
        "implements": s.implements,
        "requires": reg.requires(s),
        "fields": s.fields.iter().map(field_json).collect::<Vec<_>>(),
        "datasets": reg.datasets.values().filter(|d| d.schema == s.id).map(|d| d.id.clone()).collect::<Vec<_>>(),
    })
}

fn role_json(r: &Role) -> Json {
    json!({ "id": r.id, "kind": "role", "package": r.package, "title": r.title, "permissions": r.permissions })
}

/// Every permission atom with the narrowest object it can be granted on.
fn atoms_json() -> Json {
    const LEVELS: [&str; 4] = ["workspace", "section", "collection", "field"];
    json!(ATOMS
        .iter()
        .map(|(id, level)| json!({ "id": id, "narrowest": LEVELS[*level as usize] }))
        .collect::<Vec<_>>())
}

pub fn build(reg: &Registry) -> Json {
    let packages: Vec<Json> = reg
        .packages
        .values()
        .map(|p| json!({ "id": p.id, "version": p.version, "title": p.title, "description": p.description, "depends": p.depends }))
        .collect();
    let field_types: Vec<Json> = TYPES.iter().map(|(id, _)| json!({ "id": id, "kind": "field_type", "package": package_of(id), "title": reg.wiki.get(*id).map(first_line), "ops": type_ops(id) })).collect();
    let interfaces: Vec<Json> = reg
        .interfaces
        .values()
        .map(|i| {
            let by: Vec<&str> = reg.schemas_fitting(&i.id).iter().map(|s| s.id.as_str()).collect();
            json!({ "id": i.id, "kind": "interface", "package": i.package, "title": i.title, "fields": i.fields, "implemented_by": by })
        })
        .collect();
    let schemas: Vec<Json> = reg.schemas.values().map(|s| schema_json(reg, s)).collect();
    let datasets: Vec<Json> = reg
        .datasets
        .values()
        .map(|d| json!({ "id": d.id, "kind": "dataset", "package": d.package, "title": d.title, "schema": d.schema, "records": d.records.len() }))
        .collect();
    let roles: Vec<Json> = reg.roles.values().map(role_json).collect();
    json!({ "packages": packages, "field_types": field_types, "interfaces": interfaces, "schemas": schemas, "datasets": datasets, "roles": roles, "permissions": atoms_json(), "currencies": currencies() })
}

/// The heading of a wiki text in both languages, without `#`.
fn first_line(w: &crate::fields::I18n) -> Json {
    let head = |s: &str| {
        s.lines()
            .next()
            .unwrap_or_default()
            .trim_start_matches('#')
            .trim()
            .to_string()
    };
    json!({ "ru": head(&w.ru), "en": head(&w.en) })
}

/// One package or detail with its wiki text; `None` if there is no such ID.
pub fn detail(reg: &Registry, id: &str) -> Option<Json> {
    let mut v = if let Some(p) = reg.packages.get(id) {
        let details: Vec<&String> = reg
            .interfaces
            .keys()
            .chain(reg.schemas.keys())
            .chain(reg.datasets.keys())
            .chain(reg.roles.keys())
            .filter(|d| package_of(d) == id)
            .collect();
        json!({ "id": p.id, "kind": "package", "version": p.version, "title": p.title, "description": p.description, "depends": p.depends, "details": details })
    } else if let Some(s) = reg.schemas.get(id) {
        schema_json(reg, s)
    } else if let Some(i) = reg.interfaces.get(id) {
        let by: Vec<&str> = reg
            .schemas_fitting(&i.id)
            .iter()
            .map(|s| s.id.as_str())
            .collect();
        json!({ "id": i.id, "kind": "interface", "package": i.package, "title": i.title, "fields": i.fields, "implemented_by": by })
    } else if let Some(d) = reg.datasets.get(id) {
        json!({ "id": d.id, "kind": "dataset", "package": d.package, "title": d.title, "schema": d.schema, "records": d.records })
    } else if let Some(r) = reg.roles.get(id) {
        role_json(r)
    } else if TYPES.iter().any(|(t, _)| *t == id) {
        json!({ "id": id, "kind": "field_type", "package": package_of(id) })
    } else {
        return None;
    };
    v["wiki"] = json!(reg.wiki.get(id));
    Some(v)
}
