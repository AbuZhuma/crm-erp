//! Reading `packages/` from disk: one folder per package, one file per detail. This file
//! checks each file on its own (form, names, IDs); `validate.rs` then checks how the
//! details fit together. All problems are collected, so one run shows every one of them.

use serde::de::DeserializeOwned;
use serde_json::{Map, Value as Json};
use std::fs;
use std::path::Path;
use std::sync::Arc;

use super::manifest::{DatasetFile, InterfaceFile, PackageFile, SchemaFile};
use super::registry::{table_name, Dataset, Interface, Package, Registry, Schema};
use crate::fields::{name_ok, Field, FieldDef, I18n};

/// Kinds of details planned in docs/004 that later stages will load.
const MAX_FIELDS: usize = 200;
const PACKAGE_ID_MAX: usize = 20;

pub struct Loader {
    pub errors: Vec<String>,
    pub reg: Registry,
    /// Wiki texts as found, by language and file name, checked in `validate.rs`.
    pub wiki_files: Vec<(String, String, String, String)>,
    /// Details whose file could not be read: their other problems are not reported.
    pub broken: std::collections::BTreeSet<String>,
}

/// TOML into JSON, refusing TOML dates: in package files dates are quoted strings.
pub fn toml_to_json(v: toml::Value) -> Result<Json, String> {
    Ok(match v {
        toml::Value::String(s) => Json::String(s),
        toml::Value::Integer(i) => Json::from(i),
        toml::Value::Float(f) => serde_json::Number::from_f64(f)
            .map(Json::Number)
            .ok_or("not a finite number")?,
        toml::Value::Boolean(b) => Json::Bool(b),
        toml::Value::Datetime(d) => return Err(format!("write the date {d} in quotes")),
        toml::Value::Array(a) => {
            Json::Array(a.into_iter().map(toml_to_json).collect::<Result<_, _>>()?)
        }
        toml::Value::Table(t) => Json::Object(table_to_json(t)?),
    })
}

pub fn table_to_json(t: toml::Table) -> Result<Map<String, Json>, String> {
    t.into_iter()
        .map(|(k, v)| Ok((k, toml_to_json(v)?)))
        .collect()
}

pub(super) fn read_toml<T: DeserializeOwned>(path: &Path) -> Result<T, String> {
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    toml::from_str(&text).map_err(|e| e.to_string())
}

/// A file as JSON, as an own detail keeps it (docs/076).
pub(super) fn read_json(path: &Path) -> Result<Json, String> {
    toml_to_json(read_toml::<toml::Value>(path)?)
}

pub(super) fn version_ok(v: &str) -> bool {
    let parts: Vec<&str> = v.split('.').collect();
    parts.len() == 3
        && parts.iter().all(|p| {
            !p.is_empty()
                && p.bytes().all(|b| b.is_ascii_digit())
                && (p.len() == 1 || !p.starts_with('0'))
        })
}

pub(super) fn sorted_entries(dir: &Path) -> Result<Vec<fs::DirEntry>, String> {
    let mut entries = fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    entries.sort_by_key(|e| e.file_name());
    Ok(entries)
}

impl Loader {
    pub fn new() -> Self {
        Loader {
            errors: Vec::new(),
            reg: Registry::default(),
            wiki_files: Vec::new(),
            broken: Default::default(),
        }
    }

    pub(super) fn error(&mut self, path: &Path, message: impl std::fmt::Display) {
        self.errors.push(format!("{}: {message}", path.display()));
    }

    pub fn load_dir(&mut self, dir: &Path) {
        let entries = match sorted_entries(dir) {
            Ok(e) => e,
            Err(e) => return self.errors.push(e),
        };
        for entry in entries {
            let path = entry.path();
            if path.is_dir() {
                self.load_package(&path);
            } else {
                self.error(&path, "only package folders belong here");
            }
        }
    }

    fn load_package(&mut self, dir: &Path) {
        let name = dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_string();
        let manifest_path = dir.join("package.toml");
        let manifest: PackageFile = match read_toml(&manifest_path) {
            Ok(m) => m,
            Err(e) => return self.error(&manifest_path, e),
        };
        if manifest.id != name {
            return self.error(
                &manifest_path,
                format!("id `{}` must match the folder name `{name}`", manifest.id),
            );
        }
        if !name_ok(&name) || name.len() > PACKAGE_ID_MAX {
            return self.error(
                dir,
                format!("package id: a-z, 0-9 and _, at most {PACKAGE_ID_MAX} characters"),
            );
        }
        if !version_ok(&manifest.version) {
            self.error(
                &manifest_path,
                format!("version `{}` is not like 1.0.0", manifest.version),
            );
        }
        self.check_i18n(&manifest_path, "title", &manifest.title);
        self.check_i18n(&manifest_path, "description", &manifest.description);

        let entries = match sorted_entries(dir) {
            Ok(e) => e,
            Err(e) => return self.errors.push(e),
        };
        for entry in entries {
            let path = entry.path();
            let kind = entry.file_name().to_string_lossy().to_string();
            match kind.as_str() {
                "package.toml" => {}
                "src" if path.is_dir() => {}
                "interfaces" | "schemas" | "datasets" | "roles" | "views" | "forms"
                | "templates" | "processes" | "rules" | "actions" | "metrics" | "widgets"
                | "spaces"
                    if path.is_dir() =>
                {
                    self.load_kind(&name, &kind, &path)
                }
                "wiki" if path.is_dir() => self.load_wiki(&name, &path),
                _ => self.error(&path, "unknown file or folder in a package"),
            }
        }
        self.reg.packages.insert(
            name.clone(),
            Package {
                id: name,
                version: manifest.version,
                title: manifest.title,
                description: manifest.description,
                depends: manifest.depends,
            },
        );
    }

    pub(super) fn check_i18n(&mut self, path: &Path, what: &str, t: &I18n) {
        if t.ru.trim().is_empty() || t.en.trim().is_empty() {
            self.error(path, format!("{what} needs non-empty `ru` and `en`"));
        }
    }

    fn load_kind(&mut self, package: &str, kind: &str, dir: &Path) {
        let entries = match sorted_entries(dir) {
            Ok(e) => e,
            Err(e) => return self.errors.push(e),
        };
        for entry in entries {
            let path = entry.path();
            let file = entry.file_name().to_string_lossy().to_string();
            let Some(name) = file.strip_suffix(".toml").filter(|n| name_ok(n)) else {
                self.error(
                    &path,
                    "expected <name>.toml with a-z, 0-9 and _ in the name",
                );
                continue;
            };
            let id = format!("{package}.{name}");
            let result = match kind {
                "interfaces" => self.load_interface(package, &id, &path),
                "schemas" => self.load_schema(package, &id, &path),
                "roles" => self.load_role(package, &id, &path),
                "views" => self.load_view(package, &id, &path),
                "forms" => self.load_form(package, &id, &path),
                "templates" => self.load_template(package, &id, &path),
                "processes" => self.load_process(package, &id, &path),
                "rules" => self.load_rule(package, &id, &path),
                "actions" => self.load_action(package, &id, &path),
                "metrics" => self.load_metric(package, &id, &path),
                "widgets" => self.load_widget(package, &id, &path),
                "spaces" => self.load_space(package, &id, &path),
                _ => self.load_dataset(package, &id, &path),
            };
            if let Err(e) = result {
                self.broken.insert(id);
                self.error(&path, e);
            }
        }
    }

    pub(super) fn expect_id(found: &str, id: &str) -> Result<(), String> {
        if found == id {
            Ok(())
        } else {
            Err(format!(
                "id `{found}` must be `{id}` (package and file name)"
            ))
        }
    }

    fn load_interface(&mut self, package: &str, id: &str, path: &Path) -> Result<(), String> {
        let f: InterfaceFile = read_toml(path)?;
        Self::expect_id(&f.id, id)?;
        self.check_i18n(path, "title", &f.title);
        if f.fields.is_empty() {
            return Err("an interface needs at least one field".into());
        }
        for field in &f.fields {
            self.check_i18n(path, &format!("fields.{}.title", field.id), &field.title);
        }
        self.reg.interfaces.insert(
            id.to_string(),
            Interface {
                id: id.to_string(),
                package: package.to_string(),
                title: f.title,
                fields: f.fields,
            },
        );
        Ok(())
    }

    fn load_schema(&mut self, package: &str, id: &str, path: &Path) -> Result<(), String> {
        let f: SchemaFile = read_toml(path)?;
        Self::expect_id(&f.id, id)?;
        self.check_i18n(path, "title", &f.title);
        if f.fields.is_empty() || f.fields.len() > MAX_FIELDS {
            return Err(format!("a schema needs 1..={MAX_FIELDS} fields"));
        }
        let mut fields: Vec<Field> = Vec::new();
        for table in f.fields {
            let def = FieldDef::from_json(table_to_json(table)?, true)?;
            def.title
                .check_both()
                .map_err(|e| format!("field `{}`: {e}", def.id))?;
            for opt in def.options.options.iter().flatten() {
                opt.title
                    .check_both()
                    .map_err(|e| format!("field `{}`, option `{}`: {e}", def.id, opt.id))?;
            }
            if fields.iter().any(|x| x.id() == def.id) {
                return Err(format!("field `{}` is listed twice", def.id));
            }
            fields.push(Field::new(def)?);
        }
        self.reg.schemas.insert(
            id.to_string(),
            Arc::new(Schema {
                id: id.to_string(),
                package: package.to_string(),
                title: f.title,
                implements: f.implements,
                fields,
                table: table_name(id),
            }),
        );
        Ok(())
    }

    fn load_dataset(&mut self, package: &str, id: &str, path: &Path) -> Result<(), String> {
        let f: DatasetFile = read_toml(path)?;
        Self::expect_id(&f.id, id)?;
        self.check_i18n(path, "title", &f.title);
        let records = f
            .records
            .into_iter()
            .map(table_to_json)
            .collect::<Result<Vec<_>, _>>()?;
        self.reg.datasets.insert(
            id.to_string(),
            Dataset {
                id: id.to_string(),
                package: package.to_string(),
                title: f.title,
                schema: f.schema,
                records,
            },
        );
        Ok(())
    }
}
