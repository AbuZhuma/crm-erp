//! Rules (`rules/*.toml`, docs/021): each file is read on its own here, then checked
//! (`rule_checks`) against its targets, their fields and the processes it steps.

use serde_json::Value as Json;
use std::collections::BTreeMap;
use std::path::Path;

use super::display::one_target;
use super::loader::{read_json, read_toml, table_to_json, toml_to_json, Loader};
use super::manifest::{OnFile, RuleFile, ScheduleFile};
use super::processes::unique;
use crate::process::rule::Value;
use crate::process::rule::{Action, EventKind, OnEvent, RecordRef, Rule, RuleTarget, Trigger};
use crate::process::schedule::Schedule;

pub(super) const MAX_TARGETS: usize = 10;
pub(super) const MAX_ACTIONS: usize = 10;

fn on_event(f: OnFile) -> Result<OnEvent, String> {
    let event = EventKind::parse(&f.event).ok_or_else(|| {
        format!(
            "on.event: `{}` is not one of record.created, record.updated, record.deleted, \
             process.transitioned",
            f.event
        )
    })?;
    if !f.changed.is_empty() && event != EventKind::Updated {
        return Err("on.changed is for record.updated only".into());
    }
    if (f.process.is_some() || f.transition.is_some()) && event != EventKind::Transitioned {
        return Err("on.process and on.transition are for process.transitioned only".into());
    }
    if f.transition.is_some() && f.process.is_none() {
        return Err("on.transition needs on.process".into());
    }
    Ok(OnEvent {
        event,
        target: f.target,
        changed: f.changed,
        filters: f.filters,
        process: f.process,
        transition: f.transition,
    })
}

fn schedule(f: ScheduleFile) -> Result<Schedule, String> {
    Schedule::parse(&f.every, &f.at, &f.days, f.day, f.interval)
        .map_err(|e| format!("schedule: {e}"))
}

/// `@record`, `@record.<field>` or, in actions, `@input.<field>`.
fn record_ref(v: Option<toml::Value>) -> Result<RecordRef, String> {
    let text = match v {
        Some(toml::Value::String(s)) => s,
        _ => return Err("`record`: \"@record\" or \"@record.<field>\"".into()),
    };
    if text == "@record" {
        return Ok(RecordRef::Trigger);
    }
    if let Some(n) = text.strip_prefix("@created.") {
        return n
            .parse()
            .ok()
            .filter(|n| *n > 0)
            .map(RecordRef::Created)
            .ok_or_else(|| format!("`{text}`: \"@created.<number of a create step>\""));
    }
    match (text.strip_prefix("@record."), text.strip_prefix("@input.")) {
        (Some(f), _) if !f.is_empty() && f != "id" => Ok(RecordRef::Field(f.to_string())),
        (_, Some(f)) if !f.is_empty() => Ok(RecordRef::Input(f.to_string())),
        _ => Err(format!(
            "`{text}`: \"@record\", \"@record.<reference field>\", \"@input.<reference field>\" or \"@created.<step>\""
        )),
    }
}

fn values(v: Option<toml::Value>) -> Result<BTreeMap<String, Value>, String> {
    let table = match v {
        Some(toml::Value::Table(t)) => t,
        None => return Ok(BTreeMap::new()),
        _ => return Err("`fields`: a table of field = value".into()),
    };
    table_to_json(table)?
        .into_iter()
        .map(|(k, v)| {
            Value::parse(&v)
                .map(|v| (k.clone(), v))
                .map_err(|e| format!("{k}: {e}"))
        })
        .collect()
}

/// One step of `do`: its kind is the key it has.
pub(super) fn action(mut t: toml::Table) -> Result<Action, String> {
    let take = |t: &mut toml::Table, k: &str| t.remove(k);
    let action = if let Some(target) = take(&mut t, "create") {
        let toml::Value::String(target) = target else {
            return Err("`create`: the key of a target".into());
        };
        Action::Create {
            target,
            fields: values(take(&mut t, "fields"))?,
        }
    } else if let Some(record) = take(&mut t, "update") {
        Action::Update {
            record: record_ref(Some(record))?,
            fields: values(take(&mut t, "fields"))?,
        }
    } else if let Some(step) = take(&mut t, "transition") {
        let step = toml_to_json(step)?;
        let part = |k: &str| step.get(k).and_then(Json::as_str).map(str::to_string);
        let (Some(process), Some(transition)) = (part("process"), part("id")) else {
            return Err("`transition`: { process = \"…\", id = \"…\" }".into());
        };
        let comment = match take(&mut t, "comment") {
            Some(c) => Some(Value::parse(&toml_to_json(c)?).map_err(|e| format!("comment: {e}"))?),
            None => None,
        };
        Action::Transition {
            record: record_ref(take(&mut t, "record"))?,
            process,
            transition,
            comment,
        }
    } else {
        return Err("a step of `do` is `create`, `update` or `transition`".into());
    };
    match t.keys().next() {
        Some(k) => Err(format!("unknown key `{k}` in a step of `do`")),
        None => Ok(action),
    }
}

/// A rule as read from its file; its targets, fields and processes are checked apart.
pub(crate) fn from_file(package: &str, f: RuleFile) -> Result<Rule, String> {
    let trigger = match (f.on, f.schedule) {
        (Some(on), None) => Trigger::On(on_event(on)?),
        (None, Some(s)) => Trigger::Schedule(schedule(s)?),
        _ => return Err("a rule has either [on] or schedule".into()),
    };
    if f.targets.is_empty() || f.targets.len() > MAX_TARGETS {
        return Err(format!("targets: 1 to {MAX_TARGETS}"));
    }
    unique("target", f.targets.iter().map(|t| &t.key))?;
    if f.actions.is_empty() || f.actions.len() > MAX_ACTIONS {
        return Err(format!("do: 1 to {MAX_ACTIONS} steps"));
    }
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
    let actions = f
        .actions
        .into_iter()
        .enumerate()
        .map(|(n, a)| action(a).map_err(|e| format!("do #{}: {e}", n + 1)))
        .collect::<Result<_, _>>()?;
    Ok(Rule {
        id: f.id,
        package: package.to_string(),
        title: f.title,
        trigger,
        targets,
        actions,
    })
}

impl Loader {
    pub(super) fn load_rule(&mut self, package: &str, id: &str, path: &Path) -> Result<(), String> {
        let f: RuleFile = read_toml(path)?;
        Self::expect_id(&f.id, id)?;
        self.check_i18n(path, "title", &f.title);
        let r = from_file(package, f)?;
        self.reg.rules.insert(id.to_string(), r);
        self.reg.files.insert(id.to_string(), read_json(path)?);
        Ok(())
    }
}
