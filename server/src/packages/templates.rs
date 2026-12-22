//! Section templates (`templates/*.toml`): collections made from schemas, and pages with
//! views over them. Applying one is a single command (docs/015), so every part is checked
//! here, at start: a template that loads can always be applied.

use std::path::Path;

use super::loader::{read_toml, Loader};
use super::manifest::TemplateFile;
use super::registry::{package_of, Template};
use crate::fields::name_ok;
use crate::packages::Registry;
use crate::process::rule::RuleTarget;
use crate::views::{PageBlock, MAX_BLOCKS};

const MAX_TEMPLATE_COLLECTIONS: usize = 20;
const MAX_TEMPLATE_PAGES: usize = 20;

impl Loader {
    pub(super) fn load_template(
        &mut self,
        package: &str,
        id: &str,
        path: &Path,
    ) -> Result<(), String> {
        let f: TemplateFile = read_toml(path)?;
        Self::expect_id(&f.id, id)?;
        self.check_i18n(path, "title", &f.title);
        // A section of widgets has no tables of its own, only pages (docs/023).
        if f.collections.len() > MAX_TEMPLATE_COLLECTIONS {
            return Err(format!("at most {MAX_TEMPLATE_COLLECTIONS} collections"));
        }
        if f.collections.is_empty() && f.pages.is_empty() {
            return Err("a template without collections needs a page".into());
        }
        if f.pages.len() > MAX_TEMPLATE_PAGES {
            return Err(format!("at most {MAX_TEMPLATE_PAGES} pages"));
        }
        for (n, c) in f.collections.iter().enumerate() {
            if !name_ok(&c.key) {
                return Err(format!("collection key `{}`: a-z, 0-9 and _", c.key));
            }
            if f.collections[..n].iter().any(|x| x.key == c.key) {
                return Err(format!("collection key `{}` is used twice", c.key));
            }
            self.check_i18n(path, &format!("collection `{}`: name", c.key), &c.name);
        }
        for (n, p) in f.pages.iter().enumerate() {
            self.check_i18n(path, &format!("page {}: name", n + 1), &p.name);
            if p.blocks.len() > MAX_BLOCKS {
                return Err(format!("page {}: at most {MAX_BLOCKS} blocks", n + 1));
            }
        }
        self.reg.templates.insert(
            id.to_string(),
            Template {
                id: id.to_string(),
                package: package.to_string(),
                title: f.title,
                collections: f.collections,
                pages: f.pages,
                rules: f.rules,
            },
        );
        Ok(())
    }

    /// Detail `id` exists and package `from` may use it. `Err(None)`: the detail's file
    /// could not be read, which is already reported, so the check stops quietly.
    pub(super) fn uses(
        &self,
        from: &str,
        id: &str,
        exists: bool,
        what: &str,
    ) -> Result<(), Option<String>> {
        if !exists && self.broken.contains(id) {
            Err(None)
        } else if !exists {
            Err(Some(format!("unknown {what} `{id}`")))
        } else if !self.visible(from, id) {
            Err(Some(format!(
                "{what} `{id}`: add `{}` to depends",
                package_of(id)
            )))
        } else {
            Ok(())
        }
    }

    pub(super) fn check_templates(&mut self) {
        let mut problems = Vec::new();
        for t in self.reg.templates.values() {
            let mut fail = |at: &str, m: Option<String>| {
                if let Some(m) = m {
                    problems.push((t.id.clone(), format!("{at}: {m}")));
                }
            };
            for c in &t.collections {
                let at = format!("collection `{}`", c.key);
                let schema_known = self.reg.schemas.contains_key(&c.schema);
                if let Err(m) = self.uses(&t.package, &c.schema, schema_known, "schema") {
                    fail(&at, m);
                    continue;
                }
                for (n, pid) in c.processes.iter().enumerate() {
                    let p = self.reg.processes.get(pid);
                    if let Err(m) = self.uses(&t.package, pid, p.is_some(), "process") {
                        fail(&at, m);
                        continue;
                    }
                    let Some(p) = p else { continue };
                    if !self.reg.fits(&c.schema, &p.requires) {
                        let m =
                            format!("process `{pid}` leads `{}`, not `{}`", p.requires, c.schema);
                        fail(&at, Some(m));
                    }
                    let same_field = c.processes[..n]
                        .iter()
                        .filter_map(|o| self.reg.processes.get(o))
                        .any(|o| o.field == p.field);
                    if same_field || c.processes[..n].contains(pid) {
                        fail(
                            &at,
                            Some(format!("process `{pid}`: field `{}` is taken", p.field)),
                        );
                    }
                }
                for d in &c.datasets {
                    let ds = self.reg.datasets.get(d);
                    if let Err(m) = self.uses(&t.package, d, ds.is_some(), "dataset") {
                        fail(&at, m);
                    } else if ds.is_some_and(|ds| ds.schema != c.schema) {
                        fail(&at, Some(format!("dataset `{d}` is not of `{}`", c.schema)));
                    }
                }
            }
            for (n, page) in t.pages.iter().enumerate() {
                for (k, b) in page.blocks.iter().enumerate() {
                    let at = format!("page {}, block {}", n + 1, k + 1);
                    let b = match b {
                        PageBlock::View(b) => b,
                        PageBlock::Widget(w) => {
                            for m in self.template_widget_problems(t, w) {
                                fail(&at, Some(m));
                            }
                            continue;
                        }
                    };
                    let Some(c) = t.collections.iter().find(|c| c.key == b.collection) else {
                        fail(
                            &at,
                            Some(format!("unknown collection key `{}`", b.collection)),
                        );
                        continue;
                    };
                    let view = self.reg.views.get(&b.view);
                    if let Err(m) = self.uses(&t.package, &b.view, view.is_some(), "view") {
                        fail(&at, m);
                        continue;
                    }
                    if let Some(v) = view.filter(|v| !self.reg.fits(&c.schema, &v.requires)) {
                        let m = format!(
                            "view `{}` needs `{}`, collection `{}` is `{}`",
                            v.id, v.requires, c.key, c.schema
                        );
                        fail(&at, Some(m));
                        continue;
                    }
                    if let Some(form_id) = &b.form {
                        let form = self.reg.forms.get(form_id);
                        if let Err(m) = self.uses(&t.package, form_id, form.is_some(), "form") {
                            fail(&at, m);
                        } else if let Some(f) =
                            form.filter(|f| !self.reg.fits(&c.schema, &f.requires))
                        {
                            let m = format!(
                                "form `{}` needs `{}`, collection `{}` is `{}`",
                                f.id, f.requires, c.key, c.schema
                            );
                            fail(&at, Some(m));
                        }
                    }
                    if let Some(Err(e)) = self.reg.fields_of(&c.schema).map(|f| f.check_block(b)) {
                        fail(&at, Some(e));
                    }
                }
            }
        }
        for (id, m) in problems {
            self.fail(&id, m);
        }
    }
}

impl Loader {
    /// Rules a template turns on: each target bound to a collection of the template that
    /// fits it.
    pub(super) fn check_template_rules(&mut self) {
        let mut problems = Vec::new();
        for t in self.reg.templates.values() {
            for tr in &t.rules {
                let at = format!("rule `{}`", tr.rule);
                let rule = self.reg.rules.get(&tr.rule);
                match self.uses(&t.package, &tr.rule, rule.is_some(), "rule") {
                    Err(Some(m)) => problems.push((t.id.clone(), m)),
                    Err(None) => {}
                    Ok(()) => {
                        let Some(rule) = rule else { continue };
                        for m in template_targets(&self.reg, t, &rule.targets, &tr.targets) {
                            problems.push((t.id.clone(), format!("{at}: {m}")));
                        }
                    }
                }
            }
            for c in &t.collections {
                for ta in &c.actions {
                    let at = format!("collection `{}`, action `{}`", c.key, ta.action);
                    let d = self.reg.actions.get(&ta.action);
                    match self.uses(&t.package, &ta.action, d.is_some(), "action") {
                        Err(Some(m)) => problems.push((t.id.clone(), m)),
                        Err(None) => {}
                        Ok(()) => {
                            let Some(d) = d else { continue };
                            if !self.reg.fits(&c.schema, &d.requires) {
                                let m =
                                    format!("{at}: it is for `{}`, not `{}`", d.requires, c.schema);
                                problems.push((t.id.clone(), m));
                            }
                            for m in template_targets(&self.reg, t, &d.targets, &ta.targets) {
                                problems.push((t.id.clone(), format!("{at}: {m}")));
                            }
                        }
                    }
                }
            }
        }
        for (id, m) in problems {
            self.fail(&id, m);
        }
    }
}

fn template_targets(
    reg: &Registry,
    t: &Template,
    wanted: &[RuleTarget],
    bound: &std::collections::BTreeMap<String, String>,
) -> Vec<String> {
    let mut out = Vec::new();
    for target in wanted {
        let Some(key) = bound.get(&target.key) else {
            out.push(format!("target `{}` is not bound", target.key));
            continue;
        };
        match t.collections.iter().find(|c| &c.key == key) {
            None => out.push(format!("unknown collection key `{key}`")),
            Some(c) if !reg.fits(&c.schema, &target.requires) => out.push(format!(
                "target `{}` needs `{}`; `{key}` is `{}`",
                target.key, target.requires, c.schema
            )),
            Some(_) => {}
        }
    }
    if let Some(extra) = bound.keys().find(|k| !wanted.iter().any(|t| &t.key == *k)) {
        out.push(format!("there is no target `{extra}`"));
    }
    out
}
