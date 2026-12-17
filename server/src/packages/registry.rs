//! Everything loaded from `packages/`, checked and ready: the single source of truth about
//! what details exist. Built once at start and shared read-only.

use serde_json::{Map, Value as Json};
use std::collections::BTreeMap;
use std::sync::Arc;

use super::manifest::InterfaceField;
use crate::fields::{Field, I18n};

#[derive(Default)]
pub struct Registry {
    pub packages: BTreeMap<String, Package>,
    pub interfaces: BTreeMap<String, Interface>,
    pub schemas: BTreeMap<String, Arc<Schema>>,
    pub datasets: BTreeMap<String, Dataset>,
    pub roles: BTreeMap<String, Role>,
    /// Wiki text by detail ID; a package's own text is under the package ID.
    pub wiki: BTreeMap<String, I18n>,
}

pub struct Package {
    pub id: String,
    pub version: String,
    pub title: I18n,
    pub description: I18n,
    pub depends: Vec<String>,
}

pub struct Interface {
    pub id: String,
    pub package: String,
    pub title: I18n,
    pub fields: Vec<InterfaceField>,
}

pub struct Schema {
    pub id: String,
    pub package: String,
    pub title: I18n,
    pub implements: Vec<String>,
    pub fields: Vec<Field>,
    /// `d_<package>__<name>`.
    pub table: String,
}

pub struct Dataset {
    pub id: String,
    pub package: String,
    pub title: I18n,
    pub schema: String,
    pub records: Vec<Map<String, Json>>,
}

/// A named set of permissions that a workspace can give to members and positions.
pub struct Role {
    pub id: String,
    pub package: String,
    pub title: I18n,
    pub permissions: Vec<String>,
}

/// `notes.note` → `d_notes__note`. Names never contain `__`, so the mapping is one to one.
pub fn table_name(schema_id: &str) -> String {
    format!("d_{}", schema_id.replacen('.', "__", 1))
}

/// `notes.note` → `notes`.
pub fn package_of(detail_id: &str) -> &str {
    detail_id.split('.').next().unwrap_or(detail_id)
}

impl Schema {
    pub fn field(&self, id: &str) -> Option<&Field> {
        self.fields.iter().find(|f| f.id() == id)
    }

    /// A reference with this target accepts records of this schema.
    pub fn fits(&self, target: &str) -> bool {
        self.id == target || self.implements.iter().any(|i| i == target)
    }
}

impl Registry {
    pub fn schema(&self, id: &str) -> Option<&Arc<Schema>> {
        self.schemas.get(id)
    }

    /// Schemas that a reference to `target` (a schema or an interface) accepts.
    pub fn schemas_fitting(&self, target: &str) -> Vec<&Arc<Schema>> {
        self.schemas.values().filter(|s| s.fits(target)).collect()
    }

    /// What a schema needs from others: the targets of its references.
    pub fn requires(&self, schema: &Schema) -> Vec<String> {
        let mut out: Vec<String> = schema
            .fields
            .iter()
            .filter_map(|f| f.ty.target().map(str::to_string))
            .filter(|t| t != &schema.id)
            .collect();
        out.sort();
        out.dedup();
        out
    }

    pub fn title(&self, detail_id: &str) -> Option<&I18n> {
        if let Some(p) = self.packages.get(detail_id) {
            return Some(&p.title);
        }
        if let Some(i) = self.interfaces.get(detail_id) {
            return Some(&i.title);
        }
        if let Some(s) = self.schemas.get(detail_id) {
            return Some(&s.title);
        }
        if let Some(r) = self.roles.get(detail_id) {
            return Some(&r.title);
        }
        self.datasets.get(detail_id).map(|d| &d.title)
    }

    /// Roles of the packages → their permissions, for the access rules.
    pub fn role_permissions(&self) -> BTreeMap<String, Vec<String>> {
        self.roles
            .values()
            .map(|r| (r.id.clone(), r.permissions.clone()))
            .collect()
    }
}
