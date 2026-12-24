//! Widgets (`widgets/*.toml`, docs/023): a kind and its settings. Metric widgets name
//! metrics over their targets; countdowns and lists name the records of one target.

use std::path::Path;

use super::display::one_target;
use super::loader::{read_toml, Loader};
use super::manifest::WidgetFile;
use super::processes::unique;
use crate::metrics::def::FIELD_SERIES;
use crate::metrics::fields::date_kind;
use crate::metrics::widget::{
    data_of, shows_metrics, Data, Source, WidgetDef, MAX_LINES, MAX_SERIES, WIDGET_KINDS,
};
use crate::metrics::ANY;
use crate::process::rule::RuleTarget;

const MAX_TARGETS: usize = 4;
const MAX_LIST: u32 = 20;
const MAX_LIST_COLUMNS: usize = 6;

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
        if !WIDGET_KINDS.iter().any(|(k, ..)| *k == w.kind) {
            let known: Vec<&str> = WIDGET_KINDS.iter().map(|(k, ..)| *k).collect();
            return vec![format!(
                "unknown kind `{}`; known: {}",
                w.kind,
                known.join(", ")
            )];
        }
        let mut out: Vec<String> = w
            .targets
            .iter()
            .filter(|t| t.requires != ANY)
            .filter_map(|t| {
                self.check_target(&w.package, &t.requires)
                    .map(|m| format!("target `{}`: {m}", t.key))
            })
            .collect();
        if !out.is_empty() {
            return out;
        }
        if !self.visible(&w.package, &w.kind) {
            out.push(format!(
                "kind `{}`: add `{}` to depends",
                w.kind,
                super::registry::package_of(&w.kind)
            ));
        }
        if shows_metrics(&w.kind) {
            out.extend(self.series_problems(w));
        } else if data_of(&w.kind) == Some(Data::Records) {
            match &w.source {
                Some(s) => out.extend(self.source_problems(w, s)),
                None => out.push(format!("`{}` shows records: give [source]", w.kind)),
            }
        }
        if w.transform.is_some() && w.kind != "core.chart" {
            out.push("transform: for charts".into());
        }
        if w.lines.len() > MAX_LINES || (!w.lines.is_empty() && w.kind != "core.chart") {
            out.push(format!("lines: up to {MAX_LINES}, on charts only"));
        }
        out.extend(
            w.lines
                .iter()
                .filter(|l| !decimal_ok(&l.value))
                .map(|l| format!("lines: `{}` is not a number", l.value)),
        );
        out
    }

    fn series_problems(&self, w: &WidgetDef) -> Vec<String> {
        let mut out = Vec::new();
        let want = match (w.kind.as_str(), w.ratio) {
            (_, Some(_)) => 2..=2,
            ("core.number" | "core.calendar" | "core.share" | "core.pivot", _) => 1..=1,
            ("core.progress", _) => 2..=2,
            _ => 1..=MAX_SERIES,
        };
        if w.ratio.is_some() && !matches!(w.kind.as_str(), "core.number" | "core.chart") {
            out.push("ratio: for numbers and charts".into());
        }
        if !want.contains(&w.series.len()) {
            out.push(format!(
                "series: {} to {} for `{}`",
                want.start(),
                want.end(),
                w.kind
            ));
        }
        if w.source.is_some() {
            out.push("source is for countdowns and lists".into());
        }
        for (n, s) in w.series.iter().enumerate() {
            let at = format!("series #{}", n + 1);
            let Some(t) = w.target(&s.target) else {
                out.push(format!("{at}: no target `{}`", s.target));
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

    fn source_problems(&self, w: &WidgetDef, s: &Source) -> Vec<String> {
        let mut out = Vec::new();
        if !w.series.is_empty() {
            out.push("series are for numbers, charts and progress".into());
        }
        let Some(t) = w.target(&s.target) else {
            return vec![format!("source: no target `{}`", s.target)];
        };
        let Some(fields) = self.reg.fields_of(&t.requires) else {
            return vec![format!("source: `{}` has no known fields", t.requires)];
        };
        if !(1..=MAX_LIST).contains(&s.limit) {
            out.push(format!("source: limit 1 to {MAX_LIST}"));
        }
        if let Err(e) = fields.check_filters(&s.filters) {
            out.push(format!("source: where: {e}"));
        }
        if let Some(sort) = &s.sort {
            if let Err(e) = fields.check_sort(sort) {
                out.push(format!("source: {e}"));
            }
        }
        if w.kind == "core.countdown" {
            match &s.date {
                Some(d) if date_kind(&fields, d).is_some() => {}
                _ => out.push("source: a countdown needs `date`, a date field".into()),
            }
        } else if s.columns.is_empty() || s.columns.len() > MAX_LIST_COLUMNS {
            out.push(format!("source: columns 1 to {MAX_LIST_COLUMNS}"));
        } else if let Err(e) = fields.check_columns(&s.columns) {
            out.push(format!("source: {e}"));
        }
        out
    }
}
