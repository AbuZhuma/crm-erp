//! Ready workspaces (`spaces/*.toml`, docs/023): section templates in order, applied in
//! one command. And widgets in templates, whose targets may be tables of sections made
//! from other templates: «Обзор» looks at the mocks of «ОРТ».

use std::path::Path;

use super::loader::{read_toml, Loader};
use super::manifest::SpaceFile;
use super::registry::{Space, Template};
use super::widgets::decimal_ok;
use crate::metrics::widget::{WidgetBlock, MAX_WIDTH};
use crate::metrics::ANY;
use crate::views::PageBlock;

const MAX_SPACE_SECTIONS: usize = 20;

/// Where a widget target of a template points: a key of the template itself, or a key of
/// the section made from another template.
pub enum Bound<'a> {
    Own(&'a str),
    Other { template: &'a str, key: &'a str },
}

pub fn bound(value: &str) -> Bound<'_> {
    match value.split_once('/') {
        Some((template, key)) => Bound::Other { template, key },
        None => Bound::Own(value),
    }
}

impl Loader {
    pub(super) fn load_space(
        &mut self,
        package: &str,
        id: &str,
        path: &Path,
    ) -> Result<(), String> {
        let f: SpaceFile = read_toml(path)?;
        Self::expect_id(&f.id, id)?;
        self.check_i18n(path, "title", &f.title);
        self.check_i18n(path, "description", &f.description);
        if f.sections.is_empty() || f.sections.len() > MAX_SPACE_SECTIONS {
            return Err(format!("sections: 1 to {MAX_SPACE_SECTIONS}"));
        }
        if let Some((n, id)) = f
            .sections
            .iter()
            .enumerate()
            .find(|(n, id)| f.sections[..*n].contains(id))
        {
            return Err(format!("section {}: `{id}` is already in the list", n + 1));
        }
        self.reg.spaces.insert(
            id.to_string(),
            Space {
                id: id.to_string(),
                package: package.to_string(),
                title: f.title,
                description: f.description,
                sections: f.sections,
            },
        );
        Ok(())
    }

    /// Each template exists, and one that looks at another's tables comes after it.
    pub(super) fn check_spaces(&mut self) {
        let mut problems = Vec::new();
        for s in self.reg.spaces.values() {
            for (n, id) in s.sections.iter().enumerate() {
                let t = self.reg.templates.get(id);
                if let Err(Some(m)) = self.uses(&s.package, id, t.is_some(), "template") {
                    problems.push((s.id.clone(), m));
                    continue;
                }
                let Some(t) = t else { continue };
                for other in looks_at(t) {
                    if !s.sections[..n].iter().any(|x| x == other) {
                        problems.push((
                            s.id.clone(),
                            format!("`{id}` looks at tables of `{other}`: put `{other}` before it"),
                        ));
                    }
                }
            }
        }
        for (id, m) in problems {
            self.fail(&id, m);
        }
    }

    /// A widget block of a template: the widget exists, every target is bound to a table
    /// that fits it, its own settings make sense.
    pub(super) fn template_widget_problems(&self, t: &Template, b: &WidgetBlock) -> Vec<String> {
        let Some(id) = b.widget.as_deref().filter(|_| b.def.is_none()) else {
            return vec!["a template names a widget: `widget`, no `def`".into()];
        };
        let w = self.reg.widgets.get(id);
        match self.uses(&t.package, id, w.is_some(), "widget") {
            Err(Some(m)) => return vec![m],
            Err(None) => return Vec::new(),
            Ok(()) => {}
        }
        let Some(w) = w else { return Vec::new() };
        let mut out = Vec::new();
        if !(1..=MAX_WIDTH).contains(&b.width) {
            out.push(format!("width: 1 to {MAX_WIDTH}"));
        }
        if b.lines.len() > w.lines.len() || b.lines.iter().any(|v| !decimal_ok(v)) {
            out.push(format!("lines: up to {} numbers", w.lines.len()));
        }
        if b.field.is_some() || w.uses_field_series() {
            out.push("a chosen field is set in the builder, not in a template".into());
        }
        for target in &w.targets {
            let Some(value) = b.targets.get(&target.key) else {
                out.push(format!("target `{}` is not bound", target.key));
                continue;
            };
            let (owner, key) = match bound(value) {
                Bound::Own(key) => (Some(t), key),
                Bound::Other { template, key } => {
                    let other = self.reg.templates.get(template);
                    if let Err(Some(m)) =
                        self.uses(&t.package, template, other.is_some(), "template")
                    {
                        out.push(format!("target `{}`: {m}", target.key));
                        continue;
                    }
                    (other, key)
                }
            };
            let Some(c) = owner.and_then(|o| o.collections.iter().find(|c| c.key == key)) else {
                out.push(format!("target `{}`: no collection `{value}`", target.key));
                continue;
            };
            if target.requires != ANY && !self.reg.fits(&c.schema, &target.requires) {
                out.push(format!(
                    "target `{}` needs `{}`; `{value}` is `{}`",
                    target.key, target.requires, c.schema
                ));
            }
        }
        if let Some(extra) = b.targets.keys().find(|k| w.target(k).is_none()) {
            out.push(format!("there is no target `{extra}`"));
        }
        out
    }
}

/// Other templates whose tables the widgets of a template look at.
pub fn looks_at(t: &Template) -> Vec<&str> {
    let mut out: Vec<&str> = t
        .pages
        .iter()
        .flat_map(|p| &p.blocks)
        .filter_map(|b| match b {
            PageBlock::Widget(w) => Some(w),
            PageBlock::View(_) => None,
        })
        .flat_map(|w| w.targets.values())
        .filter_map(|v| match bound(v) {
            Bound::Other { template, .. } => Some(template),
            Bound::Own(_) => None,
        })
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}
