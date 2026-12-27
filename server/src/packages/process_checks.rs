//! Checks of loaded processes (docs/021) against the schemas they lead, and of package
//! roles' permissions, which may name steps of processes.

use serde_json::Value as Json;
use std::collections::BTreeSet;

use super::loader::Loader;
use super::registry::package_of;
use super::world::World;
use crate::access::atoms;
use crate::process::{Comment, Edit, Process, Transition};
use crate::views::Fields;

impl Loader {
    pub(super) fn check_processes(&mut self) {
        let mut problems = Vec::new();
        for p in self.reg.processes.values() {
            for m in process_problems(self, p) {
                problems.push((p.id.clone(), m));
            }
        }
        for (id, m) in problems {
            self.fail(&id, m);
        }
    }
}

/// What is wrong with a process: the field holding its state, its states and steps.
pub(crate) fn process_problems(w: &dyn World, p: &Process) -> Vec<String> {
    if let Some(m) = w.target_problem(&p.package, &p.requires) {
        return vec![m];
    }
    let Some(fields) = w.fields_of(&p.requires) else {
        return Vec::new();
    };
    let fields = &fields;
    let mut out = Vec::new();
    match fields.get(&p.field) {
        Some(f) if f.def.type_id == "core.choice" => {}
        Some(_) => out.push(format!("field `{}` must be a choice field", p.field)),
        None => out.push(format!("unknown field `{}`", p.field)),
    }
    out.extend(states_match_options(w, p));
    let known = |s: &str| p.state(s).is_some();
    if !known(&p.initial) {
        out.push(format!("initial `{}` is not a state", p.initial));
    }
    for s in &p.states {
        if let Edit::Only(list) = &s.edit {
            for f in list {
                out.extend(editable(fields, p, f).map(|m| format!("state `{}`: {m}", s.id)));
            }
        }
        let leaves = p.transitions.iter().any(|t| t.from.contains(&s.id));
        match (s.is_final, leaves) {
            (true, true) => out.push(format!("state `{}` is final but has steps out", s.id)),
            (false, false) => out.push(format!(
                "state `{}` has no step out; mark it `final = true`",
                s.id
            )),
            _ => {}
        }
    }
    for t in &p.transitions {
        out.extend(
            transition_problems(fields, p, t).map(|m| format!("transition `{}`: {m}", t.id)),
        );
    }
    out.extend(unreachable(p));
    out
}

/// The states are the options of the field, in every schema the process fits.
fn states_match_options(w: &dyn World, p: &Process) -> Option<String> {
    let states: BTreeSet<&str> = p.states.iter().map(|s| s.id.as_str()).collect();
    for schema in w.schemas_fitting(&p.requires) {
        let Some(field) = schema.field(&p.field) else {
            continue;
        };
        let options: BTreeSet<&str> = field
            .def
            .options
            .options
            .iter()
            .flatten()
            .map(|o| o.id.as_str())
            .collect();
        let fits = if w.all_options_are_states() {
            options == states
        } else {
            states.is_subset(&options)
        };
        if !fits {
            let list = |s: &BTreeSet<&str>| s.iter().copied().collect::<Vec<_>>().join(", ");
            return Some(format!(
                "states must be {} of `{}` in `{}`: {}",
                if w.all_options_are_states() {
                    "the options"
                } else {
                    "among the options"
                },
                p.field,
                schema.id,
                list(&options)
            ));
        }
    }
    None
}

/// A field a state lets edit, or a step needs or sets: exists and is not the state.
fn editable(fields: &Fields, p: &Process, id: &str) -> Option<String> {
    if id == p.field {
        Some(format!("`{id}` holds the state; only steps change it"))
    } else if fields.get(id).is_none() {
        Some(format!("unknown field `{id}`"))
    } else {
        None
    }
}

fn transition_problems<'a>(
    fields: &'a Fields,
    p: &'a Process,
    t: &'a Transition,
) -> impl Iterator<Item = String> + 'a {
    let mut out = Vec::new();
    if t.from.is_empty() {
        out.push("`from` names at least one state".to_string());
    }
    for s in t.from.iter().chain([&t.to]) {
        if p.state(s).is_none() {
            out.push(format!("unknown state `{s}`"));
        }
    }
    if t.from.contains(&t.to) {
        out.push(format!("goes from `{}` to itself", t.to));
    }
    if t.from
        .iter()
        .enumerate()
        .any(|(n, s)| t.from[..n].contains(s))
    {
        out.push("a state is listed twice in `from`".to_string());
    }
    for f in &t.needs {
        out.extend(editable(fields, p, f));
    }
    if let Err(e) = fields.check_filters(&t.when) {
        out.push(format!("when: {e}"));
    }
    for (id, value) in &t.set {
        match editable(fields, p, id) {
            Some(m) => out.push(m),
            None => out.extend(set_problem(fields, id, value)),
        }
    }
    if t.is_timed() {
        if t.from.len() != 1 {
            out.push("a step with `after` leaves one state".to_string());
        }
        if t.comment == Comment::Required {
            out.push("a step with `after` is taken by itself: no comment".to_string());
        }
    }
    out.into_iter()
}

/// A value a step writes: `@today` for a date, `@now` for a date and time, else a value
/// the field takes.
fn set_problem(fields: &Fields, id: &str, value: &Json) -> Option<String> {
    let field = fields.get(id)?;
    let ty = field.def.type_id.as_str();
    match value.as_str() {
        Some("@today") if ty == "core.date" => None,
        Some("@now") if ty == "core.datetime" => None,
        Some(s) if s.starts_with('@') => Some(format!(
            "set `{id}`: `{s}` is not known here (@today for a date, @now for a date and time)"
        )),
        _ => match field.canonical(value) {
            Ok(v) if v.is_null() && field.def.required => {
                Some(format!("set `{id}`: the field is required"))
            }
            Ok(_) => None,
            Err(e) => Some(format!("set `{id}`: {}", e.message)),
        },
    }
}

/// States no path of steps reaches from the initial one.
fn unreachable(p: &Process) -> Vec<String> {
    let mut reached: BTreeSet<&str> = BTreeSet::from([p.initial.as_str()]);
    loop {
        let before = reached.len();
        for t in &p.transitions {
            if t.from.iter().any(|f| reached.contains(f.as_str())) {
                reached.insert(&t.to);
            }
        }
        if reached.len() == before {
            break;
        }
    }
    p.states
        .iter()
        .filter(|s| !reached.contains(s.id.as_str()))
        .map(|s| format!("state `{}` cannot be reached from `{}`", s.id, p.initial))
        .collect()
}

impl Loader {
    /// Permissions of package roles: platform atoms, steps of loaded processes, and
    /// `process.*` / `process.<process>.*`. Checked after processes are read.
    pub(super) fn check_roles(&mut self) {
        let mut problems = Vec::new();
        for r in self.reg.roles.values() {
            for p in &r.permissions {
                if !atoms::known(&self.reg, p) {
                    problems.push((r.id.clone(), format!("unknown permission `{p}`")));
                } else if let Some((process, _)) = crate::process::split_atom(p) {
                    if !self.visible(&r.package, process) {
                        problems.push((
                            r.id.clone(),
                            format!("permission `{p}`: add `{}` to depends", package_of(process)),
                        ));
                    }
                }
            }
        }
        for (id, m) in problems {
            self.fail(&id, m);
        }
    }
}
