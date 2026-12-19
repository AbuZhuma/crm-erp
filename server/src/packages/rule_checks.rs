//! Checks of loaded rules (docs/021): targets exist and are visible, the fields named are
//! there, values fit their fields, steps of processes exist and lead the target.

use super::loader::Loader;
use crate::fields::Field;
use crate::packages::Registry;
use crate::process::rule::{Action, OnEvent, RecordRef, Rule, Trigger, Value};
use crate::views::Fields;

const TEXT_TYPES: &[&str] = &["core.text", "core.long_text"];

/// Can a process requiring `process` lead collections bound to a target requiring
/// `target`?
fn leads(reg: &Registry, target: &str, process: &str) -> bool {
    target == process || reg.fits(target, process)
}

/// May a value go into the field? `src`: fields of the record that set the rule off.
fn value_problem(dest: &Field, v: &Value, src: Option<&Fields>) -> Option<String> {
    let ty = dest.def.type_id.as_str();
    let id = &dest.def.id;
    let source = |f: &str| src.and_then(|s| s.get(f));
    match v {
        Value::Const(c) => match dest.canonical(c) {
            Ok(x) if x.is_null() && dest.def.required => Some(format!("`{id}` is required")),
            Ok(_) => None,
            Err(e) => Some(format!("`{id}`: {}", e.message)),
        },
        Value::Now if ty != "core.datetime" => Some(format!("`{id}`: @now is for a date and time")),
        Value::Today if ty != "core.date" => Some(format!("`{id}`: @today is for a date")),
        Value::RecordId if ty != "core.ref" => {
            Some(format!("`{id}`: @record.id is for a reference field"))
        }
        Value::Field(f) => match source(f) {
            None => Some(format!("`{id}`: the record has no field `{f}`")),
            Some(s) if s.def.type_id != dest.def.type_id => Some(format!(
                "`{id}` is {ty}, `{f}` is {}: the types differ",
                s.def.type_id
            )),
            Some(_) => None,
        },
        Value::Text(_) if !TEXT_TYPES.contains(&ty) => {
            Some(format!("`{id}`: a text with {{…}} is for a text field"))
        }
        Value::Text(_) => v
            .reads()
            .into_iter()
            .find(|f| source(f).is_none())
            .map(|f| format!("`{id}`: the record has no field `{f}`")),
        _ => None,
    }
}

impl Loader {
    pub(super) fn check_rules(&mut self) {
        let mut problems = Vec::new();
        for r in self.reg.rules.values() {
            for m in self.rule_problems(r) {
                problems.push((r.id.clone(), m));
            }
        }
        for (id, m) in problems {
            self.fail(&id, m);
        }
    }

    fn rule_problems(&self, r: &Rule) -> Vec<String> {
        let mut out: Vec<String> = r
            .targets
            .iter()
            .filter_map(|t| {
                self.check_target(&r.package, &t.requires)
                    .map(|m| format!("target `{}`: {m}", t.key))
            })
            .collect();
        if !out.is_empty() {
            return out;
        }
        let trigger = match &r.trigger {
            Trigger::On(on) => match self.on_problems(r, on) {
                Ok(fields) => Some(fields),
                Err(m) => return vec![m],
            },
            Trigger::Schedule(_) => None,
        };
        for (n, a) in r.actions.iter().enumerate() {
            out.extend(
                self.action_problems(r, a, trigger.as_ref())
                    .into_iter()
                    .map(|m| format!("do #{}: {m}", n + 1)),
            );
        }
        out
    }

    /// The fields of the watched target, or what is wrong with `[on]`.
    fn on_problems(&self, r: &Rule, on: &OnEvent) -> Result<Fields, String> {
        let t = r
            .target(&on.target)
            .ok_or_else(|| format!("on.target: no target `{}`", on.target))?;
        let fields = self
            .reg
            .fields_of(&t.requires)
            .ok_or_else(|| format!("on.target: `{}` is unknown", t.requires))?;
        if let Some(f) = on.changed.iter().find(|f| fields.get(f).is_none()) {
            return Err(format!("on.changed: unknown field `{f}`"));
        }
        fields
            .check_filters(&on.filters)
            .map_err(|e| format!("on.where: {e}"))?;
        if let Some(pid) = &on.process {
            let p = self.process(r, pid, &t.requires)?;
            if let Some(step) = &on.transition {
                if p.transition(step).is_none() {
                    return Err(format!("on.transition: `{pid}` has no step `{step}`"));
                }
            }
        }
        Ok(fields)
    }

    fn process<'a>(
        &'a self,
        r: &Rule,
        id: &str,
        target: &str,
    ) -> Result<&'a crate::process::Process, String> {
        let p = self
            .reg
            .processes
            .get(id)
            .ok_or_else(|| format!("unknown process `{id}`"))?;
        if !self.visible(&r.package, id) {
            return Err(format!(
                "`{id}`: add `{}` to depends",
                super::registry::package_of(id)
            ));
        }
        if !leads(&self.reg, target, &p.requires) {
            return Err(format!("`{id}` leads `{}`, not `{target}`", p.requires));
        }
        Ok(p)
    }

    /// The target whose records a step works on.
    fn record_target(
        &self,
        r: &Rule,
        record: &RecordRef,
        src: Option<&Fields>,
    ) -> Result<String, String> {
        let on = r
            .on()
            .ok_or("@record is for rules with [on], not schedule")?;
        let watched = r
            .target(&on.target)
            .map(|t| t.requires.clone())
            .ok_or("on.target is unknown")?;
        let RecordRef::Field(f) = record else {
            return Ok(watched);
        };
        let field = src
            .and_then(|s| s.get(f))
            .ok_or_else(|| format!("@record.{f}: the record has no field `{f}`"))?;
        let to = match (&field.def.type_id[..], &field.def.options.target) {
            ("core.ref", Some(to)) => to,
            _ => return Err(format!("@record.{f}: not a reference field")),
        };
        r.targets
            .iter()
            .find(|t| {
                &t.requires == to
                    || self.reg.fits(&t.requires, to)
                    || self.reg.fits(to, &t.requires)
            })
            .map(|t| t.requires.clone())
            .ok_or_else(|| format!("@record.{f} points to `{to}`: add a target for it"))
    }

    fn action_problems(&self, r: &Rule, a: &Action, src: Option<&Fields>) -> Vec<String> {
        let target = match a {
            Action::Create { target, .. } => match r.target(target) {
                Some(t) => Ok(t.requires.clone()),
                None => Err(format!("create: no target `{target}`")),
            },
            Action::Update { record, .. } | Action::Transition { record, .. } => {
                self.record_target(r, record, src)
            }
        };
        let target = match target {
            Ok(t) => t,
            Err(m) => return vec![m],
        };
        let Some(fields) = self.reg.fields_of(&target) else {
            return vec![format!("`{target}` is unknown")];
        };
        match a {
            Action::Create { fields: values, .. } | Action::Update { fields: values, .. } => {
                let mut out = Vec::new();
                if values.is_empty() && matches!(a, Action::Update { .. }) {
                    out.push("update: `fields` names what to change".to_string());
                }
                for (id, v) in values {
                    if r.schedule().is_some() && v.needs_record() {
                        out.push(format!("`{id}`: a scheduled rule has no record"));
                    }
                    match fields.get(id) {
                        Some(dest) => out.extend(value_problem(dest, v, src)),
                        None => out.push(format!("unknown field `{id}` in `{target}`")),
                    }
                }
                out
            }
            Action::Transition {
                process,
                transition,
                comment,
                ..
            } => self.transition_problems(r, &target, process, transition, comment.as_ref(), src),
        }
    }

    fn transition_problems(
        &self,
        r: &Rule,
        target: &str,
        process: &str,
        transition: &str,
        comment: Option<&Value>,
        src: Option<&Fields>,
    ) -> Vec<String> {
        let p = match self.process(r, process, target) {
            Ok(p) => p,
            Err(m) => return vec![m],
        };
        let Some(step) = p.transition(transition).filter(|s| !s.is_timed()) else {
            return vec![format!(
                "`{process}` has no step `{transition}` people take"
            )];
        };
        use crate::process::Comment;
        let mut out = Vec::new();
        match (step.comment, comment) {
            (Comment::Required, None) => out.push(format!("`{transition}` needs a comment")),
            (Comment::None, Some(_)) => out.push(format!("`{transition}` takes no comment")),
            _ => {}
        }
        match comment {
            Some(Value::Const(c)) if !c.is_string() => out.push("comment: a text".to_string()),
            Some(Value::Text(_)) | Some(Value::Const(_)) | None => {}
            Some(_) => out.push("comment: a text, maybe with {record.<field>}".to_string()),
        }
        if let Some(f) = comment
            .map(Value::reads)
            .unwrap_or_default()
            .into_iter()
            .find(|f| src.and_then(|s| s.get(f)).is_none())
        {
            out.push(format!("comment: the record has no field `{f}`"));
        }
        out
    }
}
