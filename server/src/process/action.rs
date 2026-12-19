//! Actions (docs/023): a named operation behind a button, over one record or over a
//! table. It may ask for a few fields in a dialog, then does the same steps as a rule
//! (create, update, take a step of a process) in one command of the member who pressed.
//! Plain data here; files are read by `packages/actions.rs`, actions are run by
//! `commands/actions.rs`.

use serde::Serialize;

use super::rule::{Action as Step, RuleTarget};
use crate::fields::{Field, FieldDef, I18n};
use crate::views::{Fields, Filter};

/// The target every action has: the table its button is on.
pub const SELF_TARGET: &str = "self";
/// Every permission atom of an action starts so: `action.<action>`.
pub const ATOM_PREFIX: &str = "action.";
/// The atom of every action.
pub const ALL_ACTIONS: &str = "action.*";

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum On {
    /// Over one record: a button in its panel, and over selected rows.
    Record,
    /// Over the table: a button in its head.
    Collection,
}

#[derive(Serialize, Clone, Debug)]
pub struct ActionDef {
    pub id: String,
    pub package: String,
    pub title: I18n,
    pub on: On,
    /// The schema or interface of the table the button is on.
    pub requires: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confirm: Option<I18n>,
    /// For `on = "record"`: which records it is for.
    #[serde(rename = "where", skip_serializing_if = "Vec::is_empty")]
    pub filters: Vec<Filter>,
    /// For `on = "record"`: fields the record must have filled.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub needs: Vec<String>,
    /// The fields of its dialog.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub input: Vec<FieldDef>,
    /// Other tables it works on, bound when it is attached; `self` is always there.
    pub targets: Vec<RuleTarget>,
    #[serde(rename = "do")]
    pub steps: Vec<Step>,
}

impl ActionDef {
    pub fn atom(&self) -> String {
        format!("{ATOM_PREFIX}{}", self.id)
    }

    /// `self` and its own targets: what its steps may name.
    pub fn all_targets(&self) -> Vec<RuleTarget> {
        let own = RuleTarget {
            key: SELF_TARGET.to_string(),
            requires: self.requires.clone(),
        };
        std::iter::once(own)
            .chain(self.targets.iter().cloned())
            .collect()
    }

    /// The dialog's fields, built (they were checked when the file was read).
    pub fn input_fields(&self) -> Fields {
        Fields {
            list: self
                .input
                .iter()
                .cloned()
                .filter_map(|d| Field::new(d).ok())
                .collect(),
            exact: true,
        }
    }
}
