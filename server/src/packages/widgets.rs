//! Widgets (`widgets/*.toml`, docs/023): a kind and its settings. Metric widgets name
//! metrics over their targets; countdowns and lists name the records of one target.

use std::path::Path;

use super::display::one_target;
use super::loader::{read_toml, Loader};
use super::manifest::WidgetFile;
use super::processes::unique;
use crate::metrics::def::FIELD_SERIES;
use crate::metrics::widget::{data_of, shows_metrics, Data, Source, WidgetDef};
use crate::metrics::widget_check::{shape_problems, source_problems, MAX_TARGETS};
use crate::metrics::ANY;
use crate::process::rule::RuleTarget;

/// A goal line's value: a plain decimal.
pub fn decimal_ok(s: &str) -> bool {
    let digits = s.strip_prefix('-').unwrap_or(s);
    let (int, frac) = digits.split_once('.').unwrap_or((digits, "0"));
    !int.is_empty()
        && !frac.is_empty()
        && int.len() <= 15
        && frac.len() <= 6
        && int.bytes().chain(frac.bytes()).all(|b| b.is_ascii_digit())
}

impl Loader {
    pub(super) fn load_widget(
        &mut self,
        package: &str,
        id: &str,
        path: &Path,
    ) -> Result<(), String> {
        let f: WidgetFile = read_toml(path)?;
        Self::expect_id(&f.id, id)?;
        self.check_i18n(path, "title", &f.title);
        for l in &f.lines {
            self.check_i18n(path, "lines: title", &l.title);
        }
        for s in &f.series {
            if let Some(t) = &s.title {
                self.check_i18n(path, "series: title", t);
            }
        }
        if matches!(data_of(&f.kind), Some(Data::Own(_))) {
            if !f.targets.is_empty() || !f.series.is_empty() || f.source.is_some() {
                return Err(format!(
                    "`{}` finds its tables itself: no targets, series or source",
                    f.kind
                ));
            }
        } else if data_of(&f.kind) == Some(Data::Target) {
            if f.targets.len() != 1 || !f.series.is_empty() || f.source.is_some() {
                return Err(format!(
                    "`{}` works over one table: one target, no series or source",
                    f.kind
                ));
            }
        } else if f.targets.is_empty() || f.targets.len() > MAX_TARGETS {
            return Err(format!("targets: 1 to {MAX_TARGETS}"));
        }
        unique("target", f.targets.iter().map(|t| &t.key))?;
        let targets = f
            .targets
            .into_iter()
            .map(|t| {
                one_target(t.requires).map(|requires| RuleTarget {
                    key: t.key,
                    requires,
                })
            })
            .collect::<Result<_, _>>()?;
        self.reg.widgets.insert(
            id.to_string(),
            WidgetDef {
                id: id.to_string(),
                package: package.to_string(),
                title: f.title,
                kind: f.kind,
                targets,
                series: f.series,
                lines: f.lines,
                source: f.source,
                chart: f.chart,
                ratio: f.ratio,
                transform: f.transform,
            },
        );
        Ok(())
    }

    pub(super) fn check_widgets(&mut self) {
        let mut found = Vec::new();
        for w in self.reg.widgets.values() {
            for e in self.widget_problems(w) {
                found.push((w.id.clone(), e));
            }
        }
        for (id, e) in found {
            self.fail(&id, e);
        }
    }

    fn widget_problems(&self, w: &WidgetDef) -> Vec<String> {
        let mut out = shape_problems(w);
        if out.iter().any(|e| e.starts_with("unknown kind")) {
            return out;
        }
        let targets: Vec<String> = w
            .targets
            .iter()
            .filter(|t| t.requires != ANY)
            .filter_map(|t| {
                self.check_target(&w.package, &t.requires)
                    .map(|m| format!("target `{}`: {m}", t.key))
            })
            .collect();
        if !targets.is_empty() {
            return targets;
        }
        if !self.visible(&w.package, &w.kind) {
            out.push(format!(
                "kind `{}`: add `{}` to depends",
                w.kind,
                super::registry::package_of(&w.kind)
            ));
        }
        if shows_metrics(&w.kind) {
            out.extend(self.metric_problems(w));
        } else if let Some(s) = &w.source {
            out.extend(self.source_fields(w, s));
        }
        out
    }

    /// The metrics of the series exist, may be used and count the target's tables.
    fn metric_problems(&self, w: &WidgetDef) -> Vec<String> {
        let mut out = Vec::new();
        for (n, s) in w.series.iter().enumerate() {
            let at = format!("series #{}", n + 1);
            let Some(t) = w.target(&s.target) else {
                continue;
            };
            if s.metric == FIELD_SERIES {
                continue;
            }
            match self.reg.metrics.get(&s.metric) {
                None => out.push(format!("{at}: unknown metric `{}`", s.metric)),
                Some(_) if !self.visible(&w.package, &s.metric) => {
                    out.push(format!("{at}: `{}`: add its package to depends", s.metric))
                }
                Some(m)
                    if m.requires != t.requires
                        && !self
                            .reg
                            .schemas
                            .get(&t.requires)
                            .is_some_and(|x| x.fits(&m.requires)) =>
                {
                    out.push(format!(
                        "{at}: `{}` needs `{}`; target `{}` is `{}`",
                        m.id, m.requires, t.key, t.requires
                    ))
                }
                Some(_) => {}
            }
        }
        out
    }

    fn source_fields(&self, w: &WidgetDef, s: &Source) -> Vec<String> {
        let Some(t) = w.target(&s.target) else {
            return Vec::new();
        };
        match self.reg.fields_of(&t.requires) {
            Some(fields) => source_problems(&w.kind, s, &fields),
            None => vec![format!("source: `{}` has no known fields", t.requires)],
        }
    }
}
