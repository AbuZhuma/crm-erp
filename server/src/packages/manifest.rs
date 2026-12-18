//! What package files look like on disk. Every struct refuses unknown keys, so a typo in
//! a file is an error, not a silently ignored setting.

use serde::Deserialize;

use crate::fields::I18n;
use crate::views::{Block, Filter, Group, Sort};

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

/// A field an implementing schema must have: same ID, same type.
#[derive(Deserialize, Clone, Debug, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct InterfaceField {
    pub id: String,
    #[serde(rename = "type")]
    pub type_id: String,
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
    pub collections: Vec<TemplateCollection>,
    #[serde(default)]
    pub pages: Vec<TemplatePage>,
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
}

#[derive(Deserialize, serde::Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct TemplatePage {
    pub name: I18n,
    pub blocks: Vec<Block>,
}
