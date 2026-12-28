//! Processes (`processes/*.toml`, docs/021): each file is read on its own here, then
//! checked (`process_checks`) against the schema or interface it leads. A process that
//! loads can always be attached to a collection of a fitting schema: its states are
//! exactly the options of its field there.

use std::collections::BTreeSet;
use std::path::Path;

use super::display::one_target;
use super::loader::{read_json, read_toml, table_to_json, Loader};
use super::manifest::{ProcessFile, StateFile, TransitionFile};
use crate::fields::name_ok;
use crate::process::{parse_after, Comment, Edit, Process, State, Transition};

const MAX_STATES: usize = 50;
const MAX_TRANSITIONS: usize = 100;

/// Read `edit = true | false | ["field", ...]`.
fn edit_of(v: toml::Value) -> Result<Edit, String> {
    match v {
        toml::Value::Boolean(true) => Ok(Edit::All),
        toml::Value::Boolean(false) => Ok(Edit::Nothing),
        toml::Value::Array(list) => list
            .into_iter()
            .map(|v| match v {
                toml::Value::String(s) => Ok(s),
                _ => Err("edit: a list of field IDs".to_string()),
            })
            .collect::<Result<Vec<_>, _>>()
            .map(Edit::Only),
        _ => Err("edit: true, false or a list of field IDs".into()),
    }
}

pub(super) fn unique<'a>(what: &str, ids: impl Iterator<Item = &'a String>) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    for id in ids {
        if !name_ok(id) {
            return Err(format!("{what} `{id}`: a-z, 0-9 and _"));
        }
        if !seen.insert(id) {
            return Err(format!("{what} `{id}` is listed twice"));
        }
    }
    Ok(())
}

fn state(f: StateFile) -> Result<State, String> {
    let edit = edit_of(f.edit).map_err(|e| format!("state `{}`: {e}", f.id))?;
    Ok(State {
        id: f.id,
        edit,
        is_final: f.is_final,
    })
}

fn transition(f: TransitionFile) -> Result<Transition, String> {
    let at = |e: String| format!("transition `{}`: {e}", f.id);
    let comment = Comment::parse(f.comment.as_deref()).map_err(at)?;
    let after_ms = f
        .after
        .as_deref()
        .map(parse_after)
        .transpose()
        .map_err(at)?;
    let set = table_to_json(f.set).map_err(at)?;
    Ok(Transition {
        id: f.id,
        title: f.title,
        from: f.from,
        to: f.to,
        needs: f.needs,
        when: f.when,
        set,
        comment,
        after: f.after,
        after_ms,
    })
}

/// A process as read from its file; `package` is where it comes from (`own` for one
/// made in a workspace, docs/058). Its fit with the schema is checked apart.
pub(crate) fn from_file(package: &str, f: ProcessFile) -> Result<Process, String> {
    let requires = one_target(f.requires)?;
    if f.states.is_empty() || f.states.len() > MAX_STATES {
        return Err(format!("states: 1 to {MAX_STATES}"));
    }
    if f.transitions.is_empty() || f.transitions.len() > MAX_TRANSITIONS {
        return Err(format!("transitions: 1 to {MAX_TRANSITIONS}"));
    }
    unique("state", f.states.iter().map(|s| &s.id))?;
    unique("transition", f.transitions.iter().map(|t| &t.id))?;
    let states = f.states.into_iter().map(state).collect::<Result<_, _>>()?;
    let transitions = f
        .transitions
        .into_iter()
        .map(transition)
        .collect::<Result<_, _>>()?;
    Ok(Process {
        id: f.id,
        package: package.to_string(),
        title: f.title,
        requires,
        field: f.field,
        initial: f.initial,
        states,
        transitions,
    })
}

impl Loader {
    pub(super) fn load_process(
        &mut self,
        package: &str,
        id: &str,
        path: &Path,
    ) -> Result<(), String> {
        let f: ProcessFile = read_toml(path)?;
        Self::expect_id(&f.id, id)?;
        self.check_i18n(path, "title", &f.title);
        for t in &f.transitions {
            self.check_i18n(path, &format!("transition `{}`: title", t.id), &t.title);
        }
        let p = from_file(package, f)?;
        self.reg.processes.insert(id.to_string(), p);
        self.reg.files.insert(id.to_string(), read_json(path)?);
        Ok(())
    }
}
