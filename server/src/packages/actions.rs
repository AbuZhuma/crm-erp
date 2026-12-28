//! Actions (`actions/*.toml`, docs/023): each file is read on its own, then checked with
//! the same step checks as rules (`rule_checks`), with the table the button is on as
//! `self`, the record as `@record` and the dialog as `@input`.

use std::path::Path;

use super::display::one_target;
use super::loader::{read_json, read_toml, table_to_json, Loader};
use super::manifest::ActionFile;
use super::processes::unique;
use super::rule_checks::{steps_problems, target_problems, StepScope};
use super::rules::{action, MAX_ACTIONS, MAX_TARGETS};
use super::world::World;
use crate::fields::FieldDef;
use crate::process::action::{ActionDef, On, SELF_TARGET};
use crate::process::rule::{Action, RuleTarget};

const MAX_INPUT: usize = 20;

fn on(s: &str) -> Result<On, String> {
    match s {
        "record" => Ok(On::Record),
        "collection" => Ok(On::Collection),
        _ => Err(format!("on: `{s}` is not `record` or `collection`")),
    }
}

/// `create = "@self"` names the table the button is on.
fn self_target(mut a: Action) -> Action {
    if let Action::Create { target, .. } = &mut a {
        if target == "@self" {
            *target = SELF_TARGET.to_string();
        }
    }
    a
}

/// An action as read from its file; its fields and steps are checked apart.
pub(crate) fn from_file(package: &str, f: ActionFile) -> Result<ActionDef, String> {
    let on = on(&f.on)?;
    if on == On::Collection && (!f.filters.is_empty() || !f.needs.is_empty()) {
        return Err("where and needs are for `on = \"record\"`".into());
    }
    if f.input.len() > MAX_INPUT {
        return Err(format!("input: at most {MAX_INPUT} fields"));
    }
    let mut input: Vec<FieldDef> = Vec::new();
    for table in f.input {
        let def = FieldDef::from_json(table_to_json(table)?, false)?;
        def.title
            .check_both()
            .map_err(|e| format!("input `{}`: {e}", def.id))?;
        if input.iter().any(|x| x.id == def.id) {
            return Err(format!("input `{}` is listed twice", def.id));
        }
        input.push(def);
    }
    if f.targets.len() > MAX_TARGETS {
        return Err(format!("targets: at most {MAX_TARGETS}"));
    }
    if f.targets.iter().any(|t| t.key == SELF_TARGET) {
        return Err(format!(
            "target `{SELF_TARGET}` is the table of the button; pick another key"
        ));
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
    if f.actions.is_empty() || f.actions.len() > MAX_ACTIONS {
        return Err(format!("do: 1 to {MAX_ACTIONS} steps"));
    }
    let steps = f
        .actions
        .into_iter()
        .enumerate()
        .map(|(n, a)| {
            action(a)
                .map(self_target)
                .map_err(|e| format!("do #{}: {e}", n + 1))
        })
        .collect::<Result<_, _>>()?;
    Ok(ActionDef {
        id: f.id,
        package: package.to_string(),
        title: f.title,
        on,
        requires: one_target(f.requires)?,
        confirm: f.confirm,
        filters: f.filters,
        needs: f.needs,
        input,
        targets,
        steps,
    })
}

impl Loader {
    pub(super) fn load_action(
        &mut self,
        package: &str,
        id: &str,
        path: &Path,
    ) -> Result<(), String> {
        let f: ActionFile = read_toml(path)?;
        Self::expect_id(&f.id, id)?;
        self.check_i18n(path, "title", &f.title);
        if let Some(c) = &f.confirm {
            self.check_i18n(path, "confirm", c);
        }
        let a = from_file(package, f)?;
        self.reg.actions.insert(id.to_string(), a);
        self.reg.files.insert(id.to_string(), read_json(path)?);
        Ok(())
    }

    pub(super) fn check_actions(&mut self) {
        let mut problems = Vec::new();
        for a in self.reg.actions.values() {
            for m in action_def_problems(self, a) {
                problems.push((a.id.clone(), m));
            }
        }
        for (id, m) in problems {
            self.fail(&id, m);
        }
    }
}

pub(crate) fn action_def_problems(w: &dyn World, a: &ActionDef) -> Vec<String> {
    let targets = a.all_targets();
    let out = target_problems(w, &a.package, &targets);
    if !out.is_empty() {
        return out;
    }
    let Some(own) = w.fields_of(&a.requires) else {
        return vec![format!("`{}` is unknown", a.requires)];
    };
    if let Err(e) = own.check_filters(&a.filters) {
        return vec![format!("where: {e}")];
    }
    if let Some(f) = a.needs.iter().find(|f| own.get(f).is_none()) {
        return vec![format!("needs: unknown field `{f}`")];
    }
    let input = a.input_fields();
    let scope = StepScope {
        package: &a.package,
        targets: &targets,
        record: (a.on == On::Record).then_some((a.requires.as_str(), &own)),
        input: Some(&input),
    };
    steps_problems(w, &scope, &a.steps)
}
