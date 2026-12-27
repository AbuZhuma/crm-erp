//! How loaded details fit together: dependencies, references, interfaces, datasets and
//! wiki texts. Runs after every file was read on its own.

use std::collections::{BTreeMap, BTreeSet};

use super::loader::Loader;
use super::manifest::InterfaceField;
use super::registry::{package_of, Schema};
use crate::fields::TYPES;
use crate::views::VIEW_KINDS;

impl Loader {
    pub fn validate(&mut self) {
        self.check_depends();
        self.check_unique_names();
        self.check_interfaces();
        self.check_schemas();
        self.check_datasets();
        self.check_views();
        self.check_forms();
        self.check_processes();
        self.check_rules();
        self.check_actions();
        self.check_metrics();
        self.check_goals();
        self.check_widgets();
        self.check_templates();
        self.check_template_rules();
        self.check_spaces();
        self.check_roles();
        self.check_wiki();
    }

    pub(super) fn fail(&mut self, detail: &str, message: impl std::fmt::Display) {
        self.errors.push(format!("{detail}: {message}"));
    }

    /// May a detail of package `from` use `id`? Only from its own package or one it
    /// declares in `depends`.
    pub(super) fn visible(&self, from: &str, id: &str) -> bool {
        let pkg = package_of(id);
        pkg == from
            || self
                .reg
                .packages
                .get(from)
                .is_some_and(|p| p.depends.iter().any(|d| d == pkg))
    }

    fn check_depends(&mut self) {
        let mut problems = Vec::new();
        for p in self.reg.packages.values() {
            for d in &p.depends {
                if d == &p.id {
                    problems.push((p.id.clone(), "depends on itself".to_string()));
                } else if !self.reg.packages.contains_key(d) {
                    problems.push((p.id.clone(), format!("depends on unknown package `{d}`")));
                }
            }
        }
        // A cycle: walk the graph, remembering the path.
        fn walk<'a>(
            id: &'a str,
            deps: &'a BTreeMap<String, Vec<String>>,
            path: &mut Vec<&'a str>,
            done: &mut BTreeSet<&'a str>,
        ) -> Option<String> {
            if let Some(pos) = path.iter().position(|p| *p == id) {
                return Some(path[pos..].join(" → ") + " → " + id);
            }
            if !done.insert(id) {
                return None;
            }
            path.push(id);
            for d in deps.get(id).into_iter().flatten() {
                if let Some(cycle) = walk(d, deps, path, done) {
                    return Some(cycle);
                }
            }
            path.pop();
            None
        }
        let deps: BTreeMap<String, Vec<String>> = self
            .reg
            .packages
            .values()
            .map(|p| (p.id.clone(), p.depends.clone()))
            .collect();
        let mut done = BTreeSet::new();
        for id in deps.keys() {
            if let Some(cycle) = walk(id, &deps, &mut Vec::new(), &mut done) {
                problems.push((id.clone(), format!("dependency cycle: {cycle}")));
                break;
            }
        }
        for (id, m) in problems {
            self.fail(&id, m);
        }
    }

    /// Detail names are unique within a package across kinds (they share wiki files).
    fn check_unique_names(&mut self) {
        let mut seen: BTreeMap<String, &str> = BTreeMap::new();
        let mut dupes = Vec::new();
        let kinds = [
            (
                "interface",
                self.reg.interfaces.keys().cloned().collect::<Vec<_>>(),
            ),
            ("schema", self.reg.schemas.keys().cloned().collect()),
            ("dataset", self.reg.datasets.keys().cloned().collect()),
            ("role", self.reg.roles.keys().cloned().collect()),
            ("view", self.reg.views.keys().cloned().collect()),
            ("form", self.reg.forms.keys().cloned().collect()),
            ("template", self.reg.templates.keys().cloned().collect()),
            ("process", self.reg.processes.keys().cloned().collect()),
            ("rule", self.reg.rules.keys().cloned().collect()),
            (
                "view kind",
                VIEW_KINDS.iter().map(|id| id.to_string()).collect(),
            ),
            (
                "field type",
                TYPES.iter().map(|(id, _)| id.to_string()).collect(),
            ),
        ];
        for (kind, ids) in kinds {
            for id in ids {
                if let Some(other) = seen.insert(id.clone(), kind) {
                    dupes.push((id, format!("used by a {other} and a {kind}")));
                }
            }
        }
        for (id, m) in dupes {
            self.fail(&id, m);
        }
    }

    fn check_type_use(&self, from: &str, type_id: &str) -> Option<String> {
        if !TYPES.iter().any(|(id, _)| *id == type_id) {
            Some(format!("unknown field type `{type_id}`"))
        } else if !self.visible(from, type_id) {
            Some(format!(
                "field type `{type_id}`: add `{}` to depends",
                package_of(type_id)
            ))
        } else {
            None
        }
    }

    fn check_interfaces(&mut self) {
        let mut problems = Vec::new();
        for i in self.reg.interfaces.values() {
            for (n, f) in i.fields.iter().enumerate() {
                if i.fields[..n].iter().any(|x| x.id == f.id) {
                    problems.push((i.id.clone(), format!("field `{}` is listed twice", f.id)));
                }
                if let Some(m) = self.check_type_use(&i.package, &f.type_id) {
                    problems.push((i.id.clone(), format!("field `{}`: {m}", f.id)));
                }
                if let Some(m) = interface_options(f) {
                    problems.push((i.id.clone(), format!("field `{}`: {m}", f.id)));
                }
                let target_ok = match (&f.target, f.type_id == "core.ref") {
                    (Some(t), true) => {
                        self.reg.interfaces.contains_key(t) || self.reg.schemas.contains_key(t)
                    }
                    (None, false) => true,
                    _ => false,
                };
                if !target_ok {
                    problems.push((
                        i.id.clone(),
                        format!(
                            "field `{}`: a reference names a known `target`, others none",
                            f.id
                        ),
                    ));
                }
            }
        }
        for (id, m) in problems {
            self.fail(&id, m);
        }
    }

    fn check_schemas(&mut self) {
        let mut problems = Vec::new();
        for s in self.reg.schemas.values() {
            for f in &s.fields {
                if let Some(m) = self.check_type_use(&s.package, &f.def.type_id) {
                    problems.push((s.id.clone(), format!("field `{}`: {m}", f.id())));
                }
                if let Some(target) = f.ty.target() {
                    let known = self.reg.schemas.contains_key(target)
                        || self.reg.interfaces.contains_key(target);
                    if !known {
                        problems.push((
                            s.id.clone(),
                            format!("field `{}`: unknown target `{target}`", f.id()),
                        ));
                    } else if !self.visible(&s.package, target) {
                        problems.push((
                            s.id.clone(),
                            format!(
                                "field `{}`: target `{target}`: add `{}` to depends",
                                f.id(),
                                package_of(target)
                            ),
                        ));
                    }
                }
            }
            for iface_id in &s.implements {
                let Some(iface) = self.reg.interfaces.get(iface_id) else {
                    problems.push((
                        s.id.clone(),
                        format!("implements unknown interface `{iface_id}`"),
                    ));
                    continue;
                };
                if !self.visible(&s.package, iface_id) {
                    problems.push((
                        s.id.clone(),
                        format!("interface `{iface_id}`: add `{}` to depends", iface.package),
                    ));
                }
                for need in &iface.fields {
                    match s.field_for(need) {
                        None if need.optional => {}
                        None => problems.push((
                            s.id.clone(),
                            format!("interface `{iface_id}` needs field `{}`", need.id),
                        )),
                        Some(f) if f.def.type_id != need.type_id => problems.push((
                            s.id.clone(),
                            format!(
                                "interface `{iface_id}` needs field `{}` of type `{}`, not `{}`",
                                need.id, need.type_id, f.def.type_id
                            ),
                        )),
                        Some(_) => {}
                    }
                }
            }
            problems.extend(self.check_field_roles(s));
        }
        for (id, m) in problems {
            self.fail(&id, m);
        }
    }

    /// A field's `role` names an optional field of an interface the schema implements,
    /// one no other field of the schema has or plays (docs/068).
    fn check_field_roles(&self, s: &Schema) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for f in &s.fields {
            let Some(role) = &f.def.options.role else {
                continue;
            };
            let known = s
                .implements
                .iter()
                .filter_map(|i| self.reg.interfaces.get(i))
                .flat_map(|i| &i.fields)
                .any(|x| x.optional && &x.id == role);
            let taken = s
                .fields
                .iter()
                .filter(|x| x.id() == role || x.def.options.role.as_ref() == Some(role))
                .count();
            if !known {
                out.push((
                    s.id.clone(),
                    format!(
                        "field `{}`: role `{role}` is no optional field of its interfaces",
                        f.id()
                    ),
                ));
            } else if taken > 1 {
                out.push((
                    s.id.clone(),
                    format!("field `{}`: role `{role}` is taken twice", f.id()),
                ));
            }
        }
        out
    }

    fn check_datasets(&mut self) {
        let mut problems = Vec::new();
        for d in self.reg.datasets.values() {
            let Some(schema) = self.reg.schemas.get(&d.schema) else {
                problems.push((d.id.clone(), format!("unknown schema `{}`", d.schema)));
                continue;
            };
            if !self.visible(&d.package, &d.schema) {
                problems.push((
                    d.id.clone(),
                    format!("schema `{}`: add `{}` to depends", d.schema, schema.package),
                ));
            }
            if d.records.is_empty() {
                problems.push((d.id.clone(), "no records".to_string()));
            }
            for (n, record) in d.records.iter().enumerate() {
                let at = format!("record {}", n + 1);
                for key in record.keys() {
                    match schema.field(key) {
                        None => {
                            problems.push((d.id.clone(), format!("{at}: unknown field `{key}`")))
                        }
                        Some(f) if f.ty.target().is_some() => problems.push((
                            d.id.clone(),
                            format!("{at}: reference field `{key}` cannot be set in a dataset"),
                        )),
                        Some(_) => {}
                    }
                }
                for f in &schema.fields {
                    let value = record.get(f.id()).cloned().unwrap_or_default();
                    match f.to_columns(&value) {
                        Err(e) => problems.push((
                            d.id.clone(),
                            format!("{at}, field `{}`: {}", f.id(), e.message),
                        )),
                        Ok(None) if f.def.required => problems.push((
                            d.id.clone(),
                            format!("{at}: field `{}` is required", f.id()),
                        )),
                        Ok(_) => {}
                    }
                }
            }
        }
        for (id, m) in problems {
            self.fail(&id, m);
        }
    }
}

/// Options of an interface field belong to choices only, each ID once.
fn interface_options(f: &InterfaceField) -> Option<String> {
    if f.options.is_empty() {
        return None;
    }
    if !matches!(f.type_id.as_str(), "core.choice" | "core.multi") {
        return Some("options belong to choice fields".into());
    }
    let dup = f
        .options
        .iter()
        .enumerate()
        .find(|(n, o)| f.options[..*n].iter().any(|x| x.id == o.id));
    dup.map(|(_, o)| format!("option `{}` is listed twice", o.id))
}
