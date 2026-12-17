//! What package files look like on disk. Every struct refuses unknown keys, so a typo in
//! a file is an error, not a silently ignored setting.

use serde::Deserialize;

use crate::fields::I18n;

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
