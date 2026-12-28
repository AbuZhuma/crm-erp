//! Everything loaded from `packages/`, checked and ready: the single source of truth about
//! what details exist. Built once at start and shared read-only.

use serde_json::{Map, Value as Json};
use std::collections::BTreeMap;
use std::sync::Arc;

use super::manifest::{InterfaceField, TemplateCollection, TemplatePage, TemplateRule};
use crate::db::collections::Collection;
use crate::fields::{loose, Field, I18n};
use crate::metrics::def::MetricDef;
use crate::metrics::widget::WidgetDef;
use crate::metrics::ANY;
use crate::process::action::ActionDef;
use crate::process::rule::Rule;
use crate::process::Process;
use crate::views::{Fields, Filter, Group, Sort};

#[derive(Default)]
pub struct Registry {
    pub packages: BTreeMap<String, Package>,
    pub interfaces: BTreeMap<String, Interface>,
    pub schemas: BTreeMap<String, Arc<Schema>>,
    pub datasets: BTreeMap<String, Dataset>,
    pub roles: BTreeMap<String, Role>,
    pub views: BTreeMap<String, View>,
    pub forms: BTreeMap<String, Form>,
    pub templates: BTreeMap<String, Template>,
    pub processes: BTreeMap<String, Process>,
    pub rules: BTreeMap<String, Rule>,
    pub actions: BTreeMap<String, ActionDef>,
    pub metrics: BTreeMap<String, MetricDef>,
    pub widgets: BTreeMap<String, WidgetDef>,
    pub spaces: BTreeMap<String, Space>,
    /// Wiki text by detail ID; a package's own text is under the package ID.
    pub wiki: BTreeMap<String, I18n>,
    /// Each process, action and rule file as JSON, by ID: what a workspace keeps as its
    /// own detail when it leaves the packages (docs/076).
    pub files: BTreeMap<String, Json>,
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

/// How to show records of one schema or interface (`requires`).
#[derive(serde::Serialize)]
pub struct View {
    pub id: String,
    pub package: String,
    pub title: I18n,
    /// The view kind, `core.table` or `core.cards`.
    pub view_kind: String,
    pub requires: String,
    pub columns: Vec<String>,
    pub sort: Option<Sort>,
    pub filters: Vec<Filter>,
    pub badge: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub export: Option<crate::views::ExportFormat>,
}

/// A layout of the fields of one schema or interface.
#[derive(serde::Serialize)]
pub struct Form {
    pub id: String,
    pub package: String,
    pub title: I18n,
    pub requires: String,
    pub groups: Vec<Group>,
}

/// A ready section; applying it makes an ordinary section (docs/015).
#[derive(serde::Serialize)]
pub struct Template {
    pub id: String,
    pub package: String,
    pub title: I18n,
    pub collections: Vec<TemplateCollection>,
    pub pages: Vec<TemplatePage>,
    pub rules: Vec<TemplateRule>,
}

/// A ready workspace: section templates applied in order, in one command.
#[derive(serde::Serialize)]
pub struct Space {
    pub id: String,
    pub package: String,
    pub title: I18n,
    pub description: I18n,
    pub sections: Vec<String>,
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

    /// A reference with this target accepts records of this schema. [`ANY`] is every
    /// schema; only widget targets may name it.
    pub fn fits(&self, target: &str) -> bool {
        self.id == target || target == ANY || self.implements.iter().any(|i| i == target)
    }

    /// The field that answers an interface field: the one with its code, else the one
    /// taking it as its role (docs/068).
    pub fn field_for(&self, need: &InterfaceField) -> Option<&Field> {
        self.field(&need.id).or_else(|| {
            self.fields
                .iter()
                .find(|f| f.def.options.role.as_deref() == Some(need.id.as_str()))
        })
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
        if let Some(v) = self.views.get(detail_id) {
            return Some(&v.title);
        }
        if let Some(f) = self.forms.get(detail_id) {
            return Some(&f.title);
        }
        if let Some(t) = self.templates.get(detail_id) {
            return Some(&t.title);
        }
        if let Some(p) = self.processes.get(detail_id) {
            return Some(&p.title);
        }
        if let Some(a) = self.actions.get(detail_id) {
            return Some(&a.title);
        }
        if let Some(r) = self.rules.get(detail_id) {
            return Some(&r.title);
        }
        if let Some(m) = self.metrics.get(detail_id) {
            return Some(&m.title);
        }
        if let Some(w) = self.widgets.get(detail_id) {
            return Some(&w.title);
        }
        if let Some(s) = self.spaces.get(detail_id) {
            return Some(&s.title);
        }
        self.datasets.get(detail_id).map(|d| &d.title)
    }

    /// Does a collection of `schema` satisfy `target` (a schema or an interface)? An own
    /// table (docs/056) implements nothing: only its own ID and [`ANY`] fit it.
    /// Does a schema fit `target`? An own table's interfaces live with its collection, so
    /// by its ID alone it fits only itself: ask [`Registry::fits_collection`] for those.
    pub fn fits(&self, schema: &str, target: &str) -> bool {
        if super::own::is_own(schema) {
            return schema == target || target == ANY;
        }
        self.schemas.get(schema).is_some_and(|s| s.fits(target))
    }

    /// Does a collection fit `target`: its schema, or its own structure with the
    /// interfaces it declares (docs/068)?
    pub fn fits_collection(&self, c: &Collection, target: &str) -> bool {
        match &c.own {
            Some(own) => {
                c.schema_id == target || target == ANY || own.implements.iter().any(|i| i == target)
            }
            None => self.fits(&c.schema_id, target),
        }
    }

    /// Fields that views and forms requiring `target` may name: a schema's own fields, or
    /// an interface's fields known by type only.
    pub fn fields_of(&self, target: &str) -> Option<Fields> {
        if let Some(s) = self.schemas.get(target) {
            let list = s
                .fields
                .iter()
                .filter_map(|f| Field::new(f.def.clone()).ok())
                .collect();
            return Some(Fields { list, exact: true });
        }
        let i = self.interfaces.get(target)?;
        let list = i
            .fields
            .iter()
            .filter_map(|f| loose(&f.id, &f.type_id).ok())
            .collect();
        Some(Fields { list, exact: false })
    }

    /// What a template needs from the workspace: reference targets of its schemas that
    /// its own schemas do not give.
    pub fn template_requires(&self, t: &Template) -> Vec<String> {
        let own: Vec<&Arc<Schema>> = t
            .collections
            .iter()
            .filter_map(|c| self.schemas.get(&c.schema))
            .collect();
        let mut out: Vec<String> = own
            .iter()
            .flat_map(|s| self.requires(s))
            .filter(|target| !own.iter().any(|s| s.fits(target)))
            .collect();
        out.sort();
        out.dedup();
        out
    }

    /// Processes that can lead records of `schema`.
    pub fn processes_for(&self, schema: &str) -> Vec<&Process> {
        self.processes
            .values()
            .filter(|p| self.fits(schema, &p.requires))
            .collect()
    }

    /// Roles of the packages → their permissions, for the access rules.
    pub fn role_permissions(&self) -> BTreeMap<String, Vec<String>> {
        self.roles
            .values()
            .map(|r| (r.id.clone(), r.permissions.clone()))
            .collect()
    }
}
