//! Data packages (docs/079): records of a section's tables, and of the workspace's tables
//! by interface, with a form asked at install. The answers move the plan to its start,
//! fit it before the exam, scale the day to the hours given and lay the topics anew.
//! The core knows the kinds of questions and of actions, never a package.

mod answers;
mod apply;
mod author;
mod check;
mod install;
mod layout;
mod moves;
mod snap;
mod targets;
mod tracks;
mod weeks;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value as Json};

use crate::commands::transfer::format::FieldSig;
use crate::fields::{I18n, Title};

pub use author::{carry_plan, content_for, publishable, set_plan, show};
pub use install::{install, preview, DataChoice, Place, PreviewInput};
pub use snap::take;

/// Records a package holds at most.
pub const MAX_RECORDS: usize = 2000;

/// What a data package holds.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pack {
    pub tables: Vec<Table>,
    /// Set by the author: how the form changes the data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<Plan>,
}

/// A table of the package: of the section, fitted by its fields, or of the workspace,
/// found by `interface` outside the section.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Table {
    /// The table's ID where the package was made; the plan names tables by it.
    pub key: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interface: Option<String>,
    /// Interfaces the table implemented, with the field playing each part.
    #[serde(default)]
    pub implements: Vec<String>,
    #[serde(default)]
    pub roles: BTreeMap<String, String>,
    pub fields: Vec<FieldSig>,
    /// Field titles, for the package's page.
    #[serde(default)]
    pub titles: BTreeMap<String, Title>,
    pub records: Vec<Rec>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rec {
    pub id: String,
    pub fields: Map<String, Json>,
}

impl Table {
    /// The field playing part `need` of an interface the table implemented.
    pub fn role(&self, iface: &str, need: &str) -> Option<&str> {
        if !self.implements.iter().any(|i| i == iface) {
            return None;
        }
        self.roles
            .get(&format!("{iface}.{need}"))
            .map(String::as_str)
    }

    pub fn has_field(&self, id: &str) -> bool {
        self.fields.iter().any(|f| f.id == id)
    }

    pub fn type_of(&self, id: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|f| f.id == id)
            .map(|f| f.type_id.as_str())
    }
}

/// The author's settings.
#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    /// The section build the data is for; its page lists the package.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section_build: Option<String>,
    /// The Monday the sample's week 1 starts on.
    pub start: String,
    /// The sample's weeks: one part «from the start» and parts «to the exam».
    #[serde(default)]
    pub segments: Vec<Segment>,
    /// Topics that do not fit go to the reserve in this order of a field's values.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reserve: Option<Reserve>,
    /// Integer fields holding week numbers besides those of the interfaces.
    #[serde(default)]
    pub week_fields: Vec<TableField>,
    /// Records whose dates are real ones (a registration), not of the plan: they stay.
    #[serde(default)]
    pub fixed: Vec<String>,
    #[serde(default)]
    pub form: Vec<Question>,
}

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// Takes all the time between the start and the parts to the exam.
    Start,
    /// Keeps its length and ends before the exam's week.
    Exam,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Segment {
    pub from: i64,
    pub to: i64,
    pub mode: Mode,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reserve {
    pub field: String,
    pub order: Vec<String>,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq, Debug)]
#[serde(deny_unknown_fields)]
pub struct TableField {
    pub table: String,
    pub field: String,
}

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Date,
    Number,
    Choice,
    Multi,
    Bool,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    pub id: String,
    pub label: I18n,
}

/// A question of the form and what its answer does.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Question {
    pub id: String,
    pub kind: Kind,
    pub label: I18n,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<I18n>,
    /// A date may be `next_monday`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<Json>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<Choice>,
    pub action: Action,
}

/// A place in the package a value goes to: a field of one record, or of all the table's.
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub table: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub record: Option<String>,
    pub field: String,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
#[serde(tag = "do", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    /// Week 1 starts on the Monday of this date.
    Start,
    /// The exam: the parts «to the exam» end the week before its week; written to `sets`.
    Deadline {
        #[serde(default)]
        sets: Vec<Target>,
    },
    /// Hours a day: the minutes of every slot scale from `base`, the sample's hours.
    Hours { base: f64 },
    /// Records whose field holds one of `values` stay only if that value is chosen;
    /// `records` stay only if something is chosen (or «yes»).
    Include {
        #[serde(default)]
        tables: Vec<TableField>,
        #[serde(default)]
        values: Vec<String>,
        #[serde(default)]
        records: Vec<String>,
    },
    /// When the answer is one of `when`, the topics of `tracks` go to the reserve and
    /// their slots give their minutes to the other slots of their weeks.
    SkipTrack {
        when: Vec<String>,
        tracks: Vec<String>,
    },
    /// The answer written to a field; `map` turns an answer into another value.
    Set {
        target: Target,
        #[serde(default)]
        map: BTreeMap<String, Json>,
    },
}
