//! Processes (docs/021): the states a record goes through and the steps between them.
//! The state is a choice field of the record itself, so lists, filters, cards, offline
//! copies and real time need nothing new; the journal keeps the history of steps.
//!
//! This module is plain data and rules without the database: what a state allows, what a
//! step needs. Package files are read into it by `packages/processes.rs`; commands use it.

pub mod action;
pub mod rule;
pub mod schedule;
pub mod values;

use serde::{Serialize, Serializer};
use serde_json::{Map, Value as Json};

use crate::fields::I18n;
use crate::views::Filter;

/// Every permission atom of a step starts so: `process.<process>.<step>`.
pub const ATOM_PREFIX: &str = "process.";
/// The atom of every step of every process.
pub const ALL_STEPS: &str = "process.*";

#[derive(Serialize, Clone, Debug)]
pub struct Process {
    pub id: String,
    pub package: String,
    pub title: I18n,
    /// The one schema or interface whose records it leads.
    pub requires: String,
    /// The choice field holding the state.
    pub field: String,
    pub initial: String,
    pub states: Vec<State>,
    pub transitions: Vec<Transition>,
}

#[derive(Serialize, Clone, Debug)]
pub struct State {
    pub id: String,
    pub edit: Edit,
    #[serde(rename = "final")]
    pub is_final: bool,
}

/// What may be changed by hand while a record is in a state.
#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    All,
    Nothing,
    /// Only these schema fields; user fields not.
    Only(Vec<String>),
}

impl Serialize for Edit {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Edit::All => s.serialize_bool(true),
            Edit::Nothing => s.serialize_bool(false),
            Edit::Only(list) => list.serialize(s),
        }
    }
}

impl Edit {
    pub fn allows_field(&self, field: &str) -> bool {
        match self {
            Edit::All => true,
            Edit::Nothing => false,
            Edit::Only(list) => list.iter().any(|f| f == field),
        }
    }

    /// User fields (`extra`) follow the state only as a whole.
    pub fn allows_extra(&self) -> bool {
        *self == Edit::All
    }

    pub fn allows_delete(&self) -> bool {
        *self == Edit::All
    }
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Comment {
    None,
    Optional,
    Required,
}

impl Comment {
    pub fn parse(s: Option<&str>) -> Result<Comment, String> {
        match s {
            None | Some("none") => Ok(Comment::None),
            Some("optional") => Ok(Comment::Optional),
            Some("required") => Ok(Comment::Required),
            Some(other) => Err(format!(
                "comment `{other}`: write none, optional or required"
            )),
        }
    }
}

#[derive(Serialize, Clone, Debug)]
pub struct Transition {
    pub id: String,
    pub title: I18n,
    pub from: Vec<String>,
    pub to: String,
    pub needs: Vec<String>,
    pub when: Vec<Filter>,
    /// Values the step writes: canonical values, or `@today` / `@now`.
    pub set: Map<String, Json>,
    pub comment: Comment,
    /// As written in the file; `after_ms` is what it means.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    #[serde(skip)]
    pub after_ms: Option<i64>,
}

impl Transition {
    /// Taken by the server when its time comes, not by a person.
    pub fn is_timed(&self) -> bool {
        self.after_ms.is_some()
    }
}

impl Process {
    pub fn state(&self, id: &str) -> Option<&State> {
        self.states.iter().find(|s| s.id == id)
    }

    pub fn transition(&self, id: &str) -> Option<&Transition> {
        self.transitions.iter().find(|t| t.id == id)
    }

    /// The permission to take a step.
    pub fn atom(&self, step: &str) -> String {
        format!("{ATOM_PREFIX}{}.{step}", self.id)
    }

    /// The permission to take every step of this process.
    pub fn all_atom(&self) -> String {
        format!("{ATOM_PREFIX}{}.*", self.id)
    }

    /// What may be edited by hand in `state`; an unknown or empty state edits freely.
    pub fn edit_in(&self, state: Option<&str>) -> &Edit {
        state
            .and_then(|s| self.state(s))
            .map_or(&Edit::All, |s| &s.edit)
    }
}

/// `process.<process>.<step>` → (process, step); the step may be `*`.
pub fn split_atom(atom: &str) -> Option<(&str, &str)> {
    atom.strip_prefix(ATOM_PREFIX)?
        .rsplit_once('.')
        .filter(|(p, s)| p.contains('.') && !s.is_empty())
}

/// The atoms that give `atom`: itself, for a step also its process's and every step, for
/// an action also every action (docs/023).
pub fn granting(atom: &str) -> Vec<String> {
    let mut out = vec![atom.to_string()];
    if let Some((process, step)) = split_atom(atom) {
        if step != "*" {
            out.push(format!("{ATOM_PREFIX}{process}.*"));
        }
        out.push(ALL_STEPS.to_string());
    } else if atom.starts_with(action::ATOM_PREFIX) && atom != action::ALL_ACTIONS {
        out.push(action::ALL_ACTIONS.to_string());
    }
    out
}

/// Does a grant of `given` give `atom`?
pub fn covers(given: &str, atom: &str) -> bool {
    given == atom || granting(atom).iter().any(|g| g == given)
}

/// `30d`, `12h`, `45m` → milliseconds; from one minute to a year.
pub fn parse_after(s: &str) -> Result<i64, String> {
    let bad = || format!("after `{s}`: write a number with m, h or d, like 30d");
    let (n, unit) = s.split_at(s.len().saturating_sub(1));
    let n: i64 = n.parse().map_err(|_| bad())?;
    let ms = match unit {
        "m" => 60_000,
        "h" => 3_600_000,
        "d" => 86_400_000,
        _ => return Err(bad()),
    } * n;
    if !(60_000..=366 * 86_400_000).contains(&ms) {
        return Err(format!("after `{s}`: from 1m to 366d"));
    }
    Ok(ms)
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_rules;
