//! The catalog: every package and detail as JSON, built from the registry. The wiki
//! (stage 3) and the section builder read it; `/api/v1/catalog` serves it.

use serde_json::{json, Value as Json};

use crate::access::atoms;
use crate::fields::{currencies, type_ops, Field, TYPES};
use crate::metrics::widget::{kind_module, Data, WIDGET_KINDS};
use crate::packages::registry::package_of;
use crate::packages::registry::{Form, Role, Template, View};
use crate::packages::{Registry, Schema};
use crate::views::VIEW_KINDS;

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
        "views": reg.views.values().filter(|v| s.fits(&v.requires)).map(|v| v.id.clone()).collect::<Vec<_>>(),
        "forms": reg.forms.values().filter(|f| s.fits(&f.requires)).map(|f| f.id.clone()).collect::<Vec<_>>(),
        "templates": reg.templates.values().filter(|t| t.collections.iter().any(|c| c.schema == s.id)).map(|t| t.id.clone()).collect::<Vec<_>>(),
        "processes": reg.processes_for(&s.id).iter().map(|p| p.id.clone()).collect::<Vec<_>>(),
    })
}

/// A detail serialized as it is, with its kind.
pub(crate) fn with_kind<T: serde::Serialize>(detail: &T, kind: &str) -> Json {
    let mut v = serde_json::to_value(detail).unwrap_or_default();
    v["kind"] = json!(kind);
    v
}

fn view_json(v: &View) -> Json {
    with_kind(v, "view")
}

fn form_json(f: &Form) -> Json {
    with_kind(f, "form")
}

/// A process with its step atoms; timed steps have none.
pub(crate) fn process_json(p: &crate::process::Process) -> Json {
    let mut v = with_kind(p, "process");
    if let Some(list) = v["transitions"].as_array_mut() {
        for (t, json) in p.transitions.iter().zip(list) {
            if !t.is_timed() {
                json["permission"] = json!(p.atom(&t.id));
            }
        }
    }
    v
}

fn template_json(reg: &Registry, t: &Template) -> Json {
    let mut v = with_kind(t, "template");
    v["requires"] = json!(reg.template_requires(t));
    v
}

/// Field types and view kinds: details that are code, described by their wiki text.
fn code_kind_json(reg: &Registry, id: &str, kind: &str) -> Json {
    json!({ "id": id, "kind": kind, "package": package_of(id), "title": reg.wiki.get(id).map(first_line) })
}

fn role_json(r: &Role) -> Json {
    json!({ "id": r.id, "kind": "role", "package": r.package, "title": r.title, "permissions": r.permissions })
}

/// Every permission atom with the narrowest object it can be granted on.
fn atoms_json(reg: &Registry) -> Json {
    const LEVELS: [&str; 4] = ["workspace", "section", "collection", "field"];
    json!(atoms::all(reg)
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
    let field_types: Vec<Json> = TYPES
        .iter()
        .map(|(id, _)| {
            let mut v = code_kind_json(reg, id, "field_type");
            v["ops"] = json!(type_ops(id));
            v
        })
        .collect();
    let view_kinds: Vec<Json> = VIEW_KINDS
        .iter()
        .map(|id| code_kind_json(reg, id, "view_kind"))
        .collect();
    let widget_kinds: Vec<Json> = WIDGET_KINDS
        .iter()
        .map(|(id, _, data)| {
            let mut v = code_kind_json(reg, id, "widget_kind");
            v["module"] = json!(kind_module(id));
            // A kind that finds its tables names their interfaces: the builder lists
            // those tables for a block to leave some out.
            if let Data::Own(ifaces) = data {
                v["reads"] = json!(ifaces);
            }
            v
        })
        .collect();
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
    let views: Vec<Json> = reg.views.values().map(view_json).collect();
    let forms: Vec<Json> = reg.forms.values().map(form_json).collect();
    let templates: Vec<Json> = reg
        .templates
        .values()
        .map(|t| template_json(reg, t))
        .collect();
    let processes: Vec<Json> = reg.processes.values().map(process_json).collect();
    let rules: Vec<Json> = reg.rules.values().map(|r| with_kind(r, "rule")).collect();
    let actions: Vec<Json> = reg
        .actions
        .values()
        .map(|a| with_kind(a, "action"))
        .collect();
    let metrics: Vec<Json> = reg
        .metrics
        .values()
        .map(|m| with_kind(m, "metric"))
        .collect();
    let widgets: Vec<Json> = reg
        .widgets
        .values()
        .map(|w| with_kind(w, "widget"))
        .collect();
    let spaces: Vec<Json> = reg.spaces.values().map(|s| with_kind(s, "space")).collect();
    json!({
        "packages": packages, "field_types": field_types, "view_kinds": view_kinds, "widget_kinds": widget_kinds,
        "metrics": metrics, "widgets": widgets, "spaces": spaces,
        "interfaces": interfaces, "schemas": schemas, "datasets": datasets, "roles": roles,
        "views": views, "forms": forms, "templates": templates, "processes": processes, "rules": rules, "actions": actions,
        "permissions": atoms_json(reg), "currencies": currencies(),
    })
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
            .chain(reg.views.keys())
            .chain(reg.forms.keys())
            .chain(reg.templates.keys())
            .chain(reg.processes.keys())
            .chain(reg.rules.keys())
            .chain(reg.actions.keys())
            .chain(reg.metrics.keys())
            .chain(reg.widgets.keys())
            .chain(reg.spaces.keys())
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
    } else if let Some(v) = reg.views.get(id) {
        view_json(v)
    } else if let Some(f) = reg.forms.get(id) {
        form_json(f)
    } else if let Some(t) = reg.templates.get(id) {
        template_json(reg, t)
    } else if let Some(p) = reg.processes.get(id) {
        process_json(p)
    } else if let Some(r) = reg.rules.get(id) {
        with_kind(r, "rule")
    } else if let Some(a) = reg.actions.get(id) {
        with_kind(a, "action")
    } else if let Some(m) = reg.metrics.get(id) {
        with_kind(m, "metric")
    } else if let Some(w) = reg.widgets.get(id) {
        with_kind(w, "widget")
    } else if let Some(s) = reg.spaces.get(id) {
        with_kind(s, "space")
    } else if let Some(module) = kind_module(id) {
        json!({ "id": id, "kind": "widget_kind", "package": package_of(id), "module": module })
    } else if TYPES.iter().any(|(t, _)| *t == id) {
        json!({ "id": id, "kind": "field_type", "package": package_of(id) })
    } else if VIEW_KINDS.contains(&id) {
        json!({ "id": id, "kind": "view_kind", "package": package_of(id) })
    } else {
        return None;
    };
    v["wiki"] = json!(reg.wiki.get(id));
    Some(v)
}
