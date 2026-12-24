//! Metrics (`metrics/*.toml`, docs/023): each file is read on its own, then checked
//! against the fields of what it requires.

use std::path::Path;

use super::display::one_target;
use super::loader::{read_toml, Loader};
use super::manifest::MetricFile;
use crate::commands::goals::{metric_of_option, GOAL};
use crate::metrics::def::{MetricDef, Period, FIELD_SERIES};
use crate::metrics::fields::problems;

impl Loader {
    pub(super) fn load_metric(
        &mut self,
        package: &str,
        id: &str,
        path: &Path,
    ) -> Result<(), String> {
        let f: MetricFile = read_toml(path)?;
        Self::expect_id(&f.id, id)?;
        if id == FIELD_SERIES {
            return Err(format!(
                "`{FIELD_SERIES}` is the general field series of the code"
            ));
        }
        self.check_i18n(path, "title", &f.title);
        self.reg.metrics.insert(
            id.to_string(),
            MetricDef {
                id: id.to_string(),
                package: package.to_string(),
                title: f.title,
                requires: one_target(f.requires)?,
                value: f.value,
                by: f.by,
                filters: f.filters,
                sign: f.sign,
                within: f.within,
                split: f.split,
                date: f.date,
            },
        );
        Ok(())
    }

    /// A goal's metric is chosen among metrics of the catalog, its period among periods.
    pub(super) fn check_goals(&mut self) {
        let mut found = Vec::new();
        for schema in self.reg.schemas.values().filter(|s| s.fits(GOAL)) {
            let options = |id: &str| {
                schema
                    .field(id)
                    .and_then(|f| f.def.options.options.clone())
                    .unwrap_or_default()
            };
            for o in options("metric") {
                let metric = metric_of_option(&schema.id, &o.id);
                if !self.reg.metrics.contains_key(&metric) {
                    found.push((schema.id.clone(), format!("metric: no metric `{metric}`")));
                }
            }
            for o in options("period") {
                if Period::ALL.iter().all(|p| p.name() != o.id) {
                    found.push((
                        schema.id.clone(),
                        format!(
                            "period: `{}` is not day, week, month, quarter or year",
                            o.id
                        ),
                    ));
                }
            }
        }
        for (id, e) in found {
            self.fail(&id, e);
        }
    }

    pub(super) fn check_metrics(&mut self) {
        let mut found = Vec::new();
        for m in self.reg.metrics.values() {
            if let Some(e) = self.check_target(&m.package, &m.requires) {
                found.push((m.id.clone(), e));
                continue;
            }
            match self.reg.fields_of(&m.requires) {
                Some(fields) => {
                    found.extend(problems(m, &fields).into_iter().map(|e| (m.id.clone(), e)))
                }
                None => found.push((m.id.clone(), format!("`{}` is unknown", m.requires))),
            }
        }
        for (id, e) in found {
            self.fail(&id, e);
        }
    }
}
