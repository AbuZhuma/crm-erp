//! Rules (docs/021): when something happens to a record, or on a schedule, do a few
//! steps: create a record, change one, take a step of a process. Plain data and the
//! substitution of values here; files are read by `packages/rules.rs`, rules are run by
//! `rules/`.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use super::schedule::Schedule;
pub use super::values::{Context, Value};
use crate::fields::I18n;
use crate::views::Filter;

#[derive(Serialize, Clone, Debug)]
pub struct Rule {
    pub id: String,
    pub package: String,
    pub title: I18n,
    pub trigger: Trigger,
    /// What the rule works on: each key is bound to a collection when it is turned on.
    pub targets: Vec<RuleTarget>,
    #[serde(rename = "do")]
    pub actions: Vec<Action>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct RuleTarget {
    pub key: String,
    /// A schema or an interface.
    pub requires: String,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Trigger {
    On(OnEvent),
    Schedule(Schedule),
}

#[derive(Serialize, Clone, Debug)]
pub struct OnEvent {
    pub event: EventKind,
    /// The target whose records are watched.
    pub target: String,
    /// For `record.updated`: at least one of these fields changed. Empty: any.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub changed: Vec<String>,
    #[serde(rename = "where", skip_serializing_if = "Vec::is_empty")]
    pub filters: Vec<Filter>,
    /// For `process.transitioned`: only steps of this process, or only this step.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub process: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transition: Option<String>,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventKind {
    #[serde(rename = "record.created")]
    Created,
    #[serde(rename = "record.updated")]
    Updated,
    #[serde(rename = "record.deleted")]
    Deleted,
    #[serde(rename = "process.transitioned")]
    Transitioned,
}

impl EventKind {
    pub const ALL: [EventKind; 4] = [
        EventKind::Created,
        EventKind::Updated,
        EventKind::Deleted,
        EventKind::Transitioned,
    ];

    pub fn name(self) -> &'static str {
        match self {
            EventKind::Created => "record.created",
            EventKind::Updated => "record.updated",
            EventKind::Deleted => "record.deleted",
            EventKind::Transitioned => "process.transitioned",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|e| e.name() == s)
    }

    /// The journal operation of a record that this event is.
    pub fn op(self) -> &'static str {
        match self {
            EventKind::Created => "create",
            EventKind::Updated => "update",
            EventKind::Deleted => "delete",
            EventKind::Transitioned => "transition",
        }
    }
}

/// Which record a step works on.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum RecordRef {
    /// The record that set the rule off: `@record`.
    Trigger,
    /// The record a reference field of it points to: `@record.<field>`.
    Field(String),
    /// The record a reference field of an action's dialog points to: `@input.<field>`.
    Input(String),
    /// The record an earlier `create` step of the same `do` made: `@created.<step>`, the
    /// step counted from 1. A transfer is two records made and posted in one command.
    Created(usize),
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "lowercase", tag = "kind")]
pub enum Action {
    Create {
        target: String,
        fields: BTreeMap<String, Value>,
    },
    /// The record must be in a collection bound to one of the rule's targets.
    Update {
        record: RecordRef,
        fields: BTreeMap<String, Value>,
    },
    Transition {
        record: RecordRef,
        process: String,
        transition: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        comment: Option<Value>,
    },
}

impl Rule {
    pub fn target(&self, key: &str) -> Option<&RuleTarget> {
        self.targets.iter().find(|t| t.key == key)
    }

    pub fn on(&self) -> Option<&OnEvent> {
        match &self.trigger {
            Trigger::On(e) => Some(e),
            Trigger::Schedule(_) => None,
        }
    }

    pub fn schedule(&self) -> Option<&Schedule> {
        match &self.trigger {
            Trigger::Schedule(s) => Some(s),
            Trigger::On(_) => None,
        }
    }
}
