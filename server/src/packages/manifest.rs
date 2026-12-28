//! What package files look like on disk. Every struct refuses unknown keys, so a typo in
//! a file is an error, not a silently ignored setting.

use serde::Deserialize;

use crate::fields::{Choice, I18n};
use crate::views::{Filter, Group, Sort};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackageFile {
    pub id: String,
    pub version: String,
    pub title: I18n,
    pub description: I18n,
    #[serde(default)]
    pub depends: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InterfaceFile {
    pub id: String,
    pub title: I18n,
    pub fields: Vec<InterfaceField>,
}

/// A field an implementing schema must have: same ID (or a field taking it as its
/// `role`), same type. An optional one may be missing (docs/068).
#[derive(Deserialize, Clone, Debug, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct InterfaceField {
    pub id: String,
    #[serde(rename = "type")]
    pub type_id: String,
    pub title: I18n,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub optional: bool,
    /// Choices the code knows, and those a field made from the interface starts with.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<Choice>,
    /// The choices are only where a field made from the interface starts: the code reads
    /// what they mean (`closed`), not their IDs, so a table may have choices of its own
    /// (docs/076).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub starting_options: bool,
    /// A reference: what a field made from the interface points to, an interface
    /// usually. Schemas implementing it may point to a narrower table.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SchemaFile {
    pub id: String,
    pub title: I18n,
    #[serde(default)]
    pub implements: Vec<String>,
    /// Parsed by [`crate::fields::FieldDef::from_json`]: options depend on the type.
    pub fields: Vec<toml::Table>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DatasetFile {
    pub id: String,
    pub title: I18n,
    pub schema: String,
    pub records: Vec<toml::Table>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoleFile {
    pub id: String,
    pub title: I18n,
    /// Permission atoms (docs/013), e.g. `records.read`.
    pub permissions: Vec<String>,
}

/// `views/<name>.toml`: how to show records of one schema or interface.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ViewFile {
    pub id: String,
    pub title: I18n,
    /// A view kind: `core.table`, `core.cards`.
    pub kind: String,
    /// The one schema or interface whose records it shows.
    pub requires: Vec<String>,
    pub columns: Vec<String>,
    pub sort: Option<Sort>,
    #[serde(default)]
    pub filters: Vec<Filter>,
    /// Cards only: a choice field shown as the card's status.
    pub badge: Option<String>,
    /// Its own CSV format.
    pub export: Option<crate::views::ExportFormat>,
}

/// `forms/<name>.toml`: fields of one schema or interface in titled groups.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FormFile {
    pub id: String,
    pub title: I18n,
    pub requires: Vec<String>,
    pub groups: Vec<Group>,
}

/// `templates/<name>.toml`: a ready section: collections, then pages with views on them.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateFile {
    pub id: String,
    pub title: I18n,
    #[serde(default)]
    pub collections: Vec<TemplateCollection>,
    #[serde(default)]
    pub pages: Vec<TemplatePage>,
    /// Rules turned on when the template is applied, with targets bound to its collections.
    #[serde(default)]
    pub rules: Vec<TemplateRule>,
}

#[derive(Deserialize, serde::Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct TemplateRule {
    pub rule: String,
    /// Target key of the rule → key of a collection of the template.
    pub targets: std::collections::BTreeMap<String, String>,
}

/// A collection a template makes; blocks name it by `key`.
#[derive(Deserialize, serde::Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct TemplateCollection {
    pub key: String,
    pub schema: String,
    pub name: I18n,
    #[serde(default)]
    pub datasets: Vec<String>,
    /// Processes attached to the collection when the template is applied.
    #[serde(default)]
    pub processes: Vec<String>,
    /// Actions attached to it, their own targets bound to collections of the template.
    #[serde(default)]
    pub actions: Vec<TemplateAction>,
}

#[derive(Deserialize, serde::Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct TemplateAction {
    pub action: String,
    /// Target key of the action → key of a collection of the template.
    #[serde(default)]
    pub targets: std::collections::BTreeMap<String, String>,
}

#[derive(Deserialize, serde::Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct TemplatePage {
    pub name: I18n,
    /// Views over collections of the template, or widgets. A widget's target is a key of
    /// the template, or `<template>/<key>`: a collection of the section made from another
    /// template (docs/023).
    #[serde(default)]
    pub blocks: Vec<crate::views::PageBlock>,
}

/// `spaces/<name>.toml`: a ready workspace, its section templates in order (docs/023).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpaceFile {
    pub id: String,
    pub title: I18n,
    pub description: I18n,
    pub sections: Vec<String>,
}

/// `processes/<name>.toml`: the states a record of one schema or interface goes through,
/// kept in one of its choice fields, and the steps between them (docs/021).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProcessFile {
    pub id: String,
    pub title: I18n,
    pub requires: Vec<String>,
    /// The choice field that holds the state; its options are the states.
    pub field: String,
    pub initial: String,
    pub states: Vec<StateFile>,
    pub transitions: Vec<TransitionFile>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StateFile {
    pub id: String,
    /// `true` (the default): edited as usual; `false`: read only; a list: only these fields.
    #[serde(default = "edit_all")]
    pub edit: toml::Value,
    #[serde(default, rename = "final")]
    pub is_final: bool,
}

fn edit_all() -> toml::Value {
    toml::Value::Boolean(true)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TransitionFile {
    pub id: String,
    pub title: I18n,
    pub from: Vec<String>,
    pub to: String,
    /// Fields that must have a value.
    #[serde(default)]
    pub needs: Vec<String>,
    /// Conditions on the record, as view filters.
    #[serde(default)]
    pub when: Vec<Filter>,
    /// Fields the step fills itself: a value, `@today` or `@now`.
    #[serde(default)]
    pub set: toml::Table,
    /// `none` (the default), `optional` or `required`.
    pub comment: Option<String>,
    /// Taken by itself after the record stayed this long in its state: `30d`, `12h`, `45m`.
    pub after: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuleFile {
    pub id: String,
    pub title: I18n,
    /// When something happens to a record; or else `schedule`.
    pub on: Option<OnFile>,
    pub schedule: Option<ScheduleFile>,
    #[serde(default)]
    pub targets: Vec<RuleTargetFile>,
    /// The steps, read one by one: each is `create`, `update` or `transition`.
    #[serde(default, rename = "do")]
    pub actions: Vec<toml::Table>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OnFile {
    pub event: String,
    pub target: String,
    #[serde(default)]
    pub changed: Vec<String>,
    #[serde(default, rename = "where")]
    pub filters: Vec<Filter>,
    pub process: Option<String>,
    pub transition: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScheduleFile {
    pub every: String,
    pub at: String,
    #[serde(default)]
    pub days: Vec<String>,
    pub day: Option<u32>,
    pub interval: Option<u32>,
}

/// `actions/<name>.toml`: a button over a record or a table (docs/023).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActionFile {
    pub id: String,
    pub title: I18n,
    /// `record` or `collection`.
    pub on: String,
    pub requires: Vec<String>,
    pub confirm: Option<I18n>,
    #[serde(default, rename = "where")]
    pub filters: Vec<Filter>,
    #[serde(default)]
    pub needs: Vec<String>,
    /// Fields of the dialog, written as schema fields.
    #[serde(default)]
    pub input: Vec<toml::Table>,
    #[serde(default)]
    pub targets: Vec<RuleTargetFile>,
    #[serde(default, rename = "do")]
    pub actions: Vec<toml::Table>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuleTargetFile {
    pub key: String,
    pub requires: Vec<String>,
}

/// `metrics/*.toml` (docs/023).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MetricFile {
    pub id: String,
    pub title: I18n,
    pub requires: Vec<String>,
    pub value: crate::metrics::def::ValueSpec,
    #[serde(default)]
    pub by: Option<crate::metrics::def::By>,
    #[serde(default, rename = "where")]
    pub filters: Vec<Filter>,
    #[serde(default)]
    pub sign: Option<crate::metrics::def::Sign>,
    #[serde(default)]
    pub within: Option<crate::metrics::def::Within>,
    #[serde(default)]
    pub split: Option<crate::metrics::def::Split>,
    #[serde(default)]
    pub date: Option<String>,
}

/// `widgets/*.toml` (docs/023).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WidgetFile {
    pub id: String,
    pub kind: String,
    pub title: I18n,
    #[serde(default)]
    pub targets: Vec<RuleTargetFile>,
    #[serde(default)]
    pub series: Vec<crate::metrics::widget::SeriesDef>,
    #[serde(default)]
    pub lines: Vec<crate::metrics::widget::Line>,
    #[serde(default)]
    pub source: Option<crate::metrics::widget::Source>,
    #[serde(default)]
    pub chart: crate::metrics::widget::ChartStyle,
    #[serde(default)]
    pub ratio: Option<crate::metrics::widget::Ratio>,
    #[serde(default)]
    pub transform: Option<crate::metrics::def::Transform>,
}
