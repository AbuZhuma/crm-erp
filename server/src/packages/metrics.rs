//! Metrics (`metrics/*.toml`, docs/023): each file is read on its own, then checked
//! against the fields of what it requires.

use std::path::Path;

use super::display::one_target;
use super::loader::{read_toml, Loader};
use super::manifest::MetricFile;
use crate::metrics::def::{MetricDef, FIELD_SERIES};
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
            },
        );
        Ok(())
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
