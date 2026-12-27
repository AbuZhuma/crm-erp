//! Wiki texts of packages (docs/004): read from `wiki/ru` and `wiki/en`, then checked so
//! every package, detail, field type and engine part has a text in both languages.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use super::loader::{sorted_entries, Loader};
use super::registry::package_of;
use crate::fields::{I18n, TYPES};
use crate::metrics::widget::WIDGET_KINDS;
use crate::views::VIEW_KINDS;
use crate::wiki::ENGINE;

impl Loader {
    /// `wiki/ru/<name>.md` and `wiki/en/<name>.md`; `index.md` describes the package.
    pub(super) fn load_wiki(&mut self, package: &str, dir: &Path) {
        let Ok(langs) = sorted_entries(dir) else {
            return self.error(dir, "cannot read");
        };
        for lang_entry in langs {
            let lang = lang_entry.file_name().to_string_lossy().to_string();
            let lang_dir = lang_entry.path();
            if !matches!(lang.as_str(), "ru" | "en") || !lang_dir.is_dir() {
                self.error(&lang_dir, "only wiki/ru and wiki/en belong here");
                continue;
            }
            let Ok(files) = sorted_entries(&lang_dir) else {
                self.error(&lang_dir, "cannot read");
                continue;
            };
            for file in files {
                let path = file.path();
                let name = file.file_name().to_string_lossy().to_string();
                let Some(stem) = name.strip_suffix(".md") else {
                    self.error(&path, "expected a .md file");
                    continue;
                };
                match fs::read_to_string(&path) {
                    Ok(text) if text.trim().is_empty() => self.error(&path, "empty wiki text"),
                    Ok(text) => self.wiki_files.push((
                        package.to_string(),
                        lang.clone(),
                        stem.to_string(),
                        text,
                    )),
                    Err(e) => self.error(&path, e),
                }
            }
        }
    }

    /// Every package, detail and field type has a text in both languages; no text without
    /// a detail.
    pub(super) fn check_wiki(&mut self) {
        let mut texts: BTreeMap<String, (Option<String>, Option<String>)> = BTreeMap::new();
        let mut problems = Vec::new();
        for (package, lang, stem, text) in std::mem::take(&mut self.wiki_files) {
            let id = if stem == "index" {
                package.clone()
            } else {
                format!("{package}.{stem}")
            };
            let entry = texts.entry(id).or_default();
            if lang == "ru" {
                entry.0 = Some(text);
            } else {
                entry.1 = Some(text);
            }
        }
        let mut needed: Vec<String> = self.reg.packages.keys().cloned().collect();
        needed.extend(self.reg.interfaces.keys().cloned());
        needed.extend(self.reg.schemas.keys().cloned());
        needed.extend(self.reg.datasets.keys().cloned());
        needed.extend(self.reg.roles.keys().cloned());
        needed.extend(self.reg.views.keys().cloned());
        needed.extend(self.reg.forms.keys().cloned());
        needed.extend(self.reg.templates.keys().cloned());
        needed.extend(self.reg.processes.keys().cloned());
        needed.extend(self.reg.rules.keys().cloned());
        needed.extend(self.reg.actions.keys().cloned());
        needed.extend(self.reg.metrics.keys().cloned());
        needed.extend(self.reg.widgets.keys().cloned());
        needed.extend(self.reg.spaces.keys().cloned());
        let code_kinds = TYPES
            .iter()
            .map(|(id, _)| *id)
            .chain(VIEW_KINDS.iter().copied())
            .chain(WIDGET_KINDS.iter().map(|(id, ..)| *id))
            .chain(ENGINE.iter().map(|(id, _)| *id));
        for id in code_kinds {
            if self.reg.packages.contains_key(package_of(id)) {
                needed.push(id.to_string());
            } else if package_of(id) == "core" {
                problems.push((
                    id.to_string(),
                    format!("needs the package `{}`", package_of(id)),
                ));
            }
        }
        for id in &needed {
            match texts.remove(id) {
                Some((Some(ru), Some(en))) => {
                    self.reg.wiki.insert(id.clone(), I18n { ru, en });
                }
                Some((ru, _)) => problems.push((
                    id.clone(),
                    format!(
                        "wiki text missing in {}",
                        if ru.is_none() { "ru" } else { "en" }
                    ),
                )),
                None => problems.push((
                    id.clone(),
                    "wiki text missing (wiki/ru and wiki/en)".to_string(),
                )),
            }
        }
        for orphan in texts.keys().filter(|id| !self.broken.contains(*id)) {
            problems.push((
                orphan.clone(),
                "wiki text for a detail that does not exist".to_string(),
            ));
        }
        for (id, m) in problems {
            self.fail(&id, m);
        }
    }
}
