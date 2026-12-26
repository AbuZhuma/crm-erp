//! Views (`views/*.toml`) and forms (`forms/*.toml`): read each file on its own, then
//! check what they name against the schema or interface they require.

use crate::metrics::ANY;
use std::path::Path;

use super::loader::{read_toml, Loader};
use super::manifest::{FormFile, ViewFile};
use super::registry::{package_of, Form, View};
use crate::fields::Title;
use crate::views::{FORM_KIND, SEPARATORS, VIEW_KINDS};

/// Views and forms serve the records of one collection, so they name one target.
pub(super) fn one_target(requires: Vec<String>) -> Result<String, String> {
    match <[String; 1]>::try_from(requires) {
        Ok([target]) => Ok(target),
        Err(_) => Err("`requires` names one schema or interface".into()),
    }
}

impl Loader {
    pub(super) fn load_view(&mut self, package: &str, id: &str, path: &Path) -> Result<(), String> {
        let f: ViewFile = read_toml(path)?;
        Self::expect_id(&f.id, id)?;
        self.check_i18n(path, "title", &f.title);
        if let Some(x) = &f.export {
            self.check_i18n(path, "export: title", &x.title);
        }
        let requires = one_target(f.requires)?;
        self.reg.views.insert(
            id.to_string(),
            View {
                id: id.to_string(),
                package: package.to_string(),
                title: f.title,
                view_kind: f.kind,
                requires,
                columns: f.columns,
                sort: f.sort,
                filters: f.filters,
                badge: f.badge,
                export: f.export,
            },
        );
        Ok(())
    }

    pub(super) fn load_form(&mut self, package: &str, id: &str, path: &Path) -> Result<(), String> {
        let f: FormFile = read_toml(path)?;
        Self::expect_id(&f.id, id)?;
        self.check_i18n(path, "title", &f.title);
        let requires = one_target(f.requires)?;
        for (n, g) in f.groups.iter().enumerate() {
            if !matches!(&g.title, Title::Both(_)) || g.title.check_both().is_err() {
                return Err(format!(
                    "group {}: title needs non-empty `ru` and `en`",
                    n + 1
                ));
            }
        }
        self.reg.forms.insert(
            id.to_string(),
            Form {
                id: id.to_string(),
                package: package.to_string(),
                title: f.title,
                requires,
                groups: f.groups,
            },
        );
        Ok(())
    }

    /// The target of a view or form exists and its package may be used from `package`.
    pub(super) fn check_target(&self, package: &str, target: &str) -> Option<String> {
        let known =
            self.reg.schemas.contains_key(target) || self.reg.interfaces.contains_key(target);
        if !known {
            Some(format!("requires unknown `{target}`"))
        } else if !self.visible(package, target) {
            Some(format!(
                "`{target}`: add `{}` to depends",
                package_of(target)
            ))
        } else {
            None
        }
    }

    pub(super) fn check_views(&mut self) {
        let mut problems = Vec::new();
        for v in self.reg.views.values() {
            let mut fail = |m: String| problems.push((v.id.clone(), m));
            if !VIEW_KINDS.contains(&v.view_kind.as_str()) {
                fail(format!(
                    "unknown view kind `{}`; known: {}",
                    v.view_kind,
                    VIEW_KINDS.join(", ")
                ));
            } else if !self.visible(&v.package, &v.view_kind) {
                fail(format!(
                    "view kind `{}`: add `{}` to depends",
                    v.view_kind,
                    package_of(&v.view_kind)
                ));
            }
            if v.view_kind == FORM_KIND && v.requires != ANY {
                fail(format!("a form view is the core's own, for `{ANY}`"));
                continue;
            }
            // A view of any table (docs/056) is the core's own and starts from every field.
            if v.requires == ANY {
                if v.package != "core" {
                    fail(format!("only core views may require `{ANY}`"));
                } else if !v.columns.is_empty()
                    || v.sort.is_some()
                    || !v.filters.is_empty()
                    || v.badge.is_some()
                    || v.export.is_some()
                {
                    fail(format!("a view of `{ANY}` names no fields"));
                }
                continue;
            }
            if let Some(m) = self.check_target(&v.package, &v.requires) {
                fail(m);
                continue;
            }
            let Some(fields) = self.reg.fields_of(&v.requires) else {
                continue;
            };
            let mut checks = vec![fields.check_columns(&v.columns)];
            checks.extend(v.sort.as_ref().map(|s| fields.check_sort(s)));
            checks.push(fields.check_list_filters(&v.filters));
            match (&v.badge, v.view_kind.as_str()) {
                (Some(_), kind) if kind != "core.cards" => {
                    checks.push(Err("`badge` is only for cards".into()))
                }
                (Some(b), _) => checks.push(fields.check_badge(b)),
                (None, _) => {}
            }
            if let Some(x) = &v.export {
                checks.push(
                    fields
                        .check_columns(&x.columns)
                        .map_err(|e| format!("export: {e}")),
                );
                if !SEPARATORS.contains(&x.separator.as_str()) {
                    checks.push(Err("export: separator is `,`, `;` or a tab".into()));
                }
            }
            for e in checks.into_iter().filter_map(Result::err) {
                fail(e);
            }
        }
        for (id, m) in problems {
            self.fail(&id, m);
        }
    }

    pub(super) fn check_forms(&mut self) {
        let mut problems = Vec::new();
        for f in self.reg.forms.values() {
            if let Some(m) = self.check_target(&f.package, &f.requires) {
                problems.push((f.id.clone(), m));
                continue;
            }
            if let Some(Err(e)) = self
                .reg
                .fields_of(&f.requires)
                .map(|fields| fields.check_groups(&f.groups))
            {
                problems.push((f.id.clone(), e));
            }
        }
        for (id, m) in problems {
            self.fail(&id, m);
        }
    }
}
