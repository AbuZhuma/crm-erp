//! Checks of loaded rules (docs/021) and of the steps of actions (docs/023): targets
//! exist and are visible, the fields named are there, values fit their fields, steps of
//! processes exist and lead the target.

use super::loader::Loader;
use crate::fields::Field;
use crate::packages::Registry;
use crate::process::rule::{Action, OnEvent, RecordRef, Rule, RuleTarget, Trigger, Value};
use crate::views::Fields;

/// What steps may read: their targets, the record they are about (its target and
/// fields; none for a schedule or a table's button) and an action's dialog.
pub(super) struct StepScope<'a> {
    pub package: &'a str,
    pub targets: &'a [RuleTarget],
    pub record: Option<(&'a str, &'a Fields)>,
    pub input: Option<&'a Fields>,
}

impl StepScope<'_> {
    fn target(&self, key: &str) -> Option<&RuleTarget> {
        self.targets.iter().find(|t| t.key == key)
    }

    fn record_field(&self, f: &str) -> Option<&Field> {
        self.record.and_then(|(_, fields)| fields.get(f))
    }

    fn input_field(&self, f: &str) -> Option<&Field> {
        self.input.and_then(|fields| fields.get(f))
    }
}

const TEXT_TYPES: &[&str] = &["core.text", "core.long_text"];

/// Can a process requiring `process` lead collections bound to a target requiring
/// `target`?
fn leads(reg: &Registry, target: &str, process: &str) -> bool {
    target == process || reg.fits(target, process)
}

/// May a value go into the field?
fn value_problem(dest: &Field, v: &Value, scope: &StepScope) -> Option<String> {
    let ty = dest.def.type_id.as_str();
    let id = &dest.def.id;
    if scope.input.is_none() && !v.inputs().is_empty() {
        return Some(format!("`{id}`: @input is for actions"));
    }
    if scope.record.is_none() && v.needs_record() {
        return Some(format!("`{id}`: there is no record here"));
    }
    let same_type = |name: &str, s: &Field| {
        (s.def.type_id != dest.def.type_id).then(|| {
            format!(
                "`{id}` is {ty}, `{name}` is {}: the types differ",
                s.def.type_id
            )
        })
    };
    match v {
        Value::Const(c) => match dest.canonical(c) {
            Ok(x) if x.is_null() && dest.def.required => Some(format!("`{id}` is required")),
            Ok(_) => None,
            Err(e) => Some(format!("`{id}`: {}", e.message)),
        },
        Value::Now if ty != "core.datetime" => Some(format!("`{id}`: @now is for a date and time")),
        Value::Today if ty != "core.date" => Some(format!("`{id}`: @today is for a date")),
        Value::Me if ty != "core.member" => Some(format!("`{id}`: @me is for a member field")),
        Value::Member(_) if scope.input.is_none() => {
            Some(format!("`{id}`: @member is for actions"))
        }
        Value::Member(_) if ty != "core.member" => {
            Some(format!("`{id}`: @member is for a member field"))
        }
        Value::Member(f) => match scope.record_field(f) {
            None => Some(format!("`{id}`: the record has no field `{f}`")),
            Some(s) if s.def.type_id != "core.text" => Some(format!(
                "`{id}`: @member.{f} reads a login from a text field"
            )),
            Some(_) => None,
        },
        Value::RecordId if ty != "core.ref" => {
            Some(format!("`{id}`: @record.id is for a reference field"))
        }
        Value::Field(f) => match scope.record_field(f) {
            None => Some(format!("`{id}`: the record has no field `{f}`")),
            Some(s) => same_type(f, s),
        },
        Value::Input(f) => match scope.input_field(f) {
            None => Some(format!("`{id}`: the dialog has no field `{f}`")),
            Some(s) => same_type(f, s),
        },
        Value::Text(_) if !TEXT_TYPES.contains(&ty) => {
            Some(format!("`{id}`: a text with {{…}} is for a text field"))
        }
        Value::Text(_) => text_problem(v, scope).map(|m| format!("`{id}`: {m}")),
        _ => None,
    }
}

/// The fields a text reads exist.
fn text_problem(v: &Value, scope: &StepScope) -> Option<String> {
    if let Some(f) = v
        .reads()
        .into_iter()
        .find(|f| scope.record_field(f).is_none())
    {
        return Some(format!("the record has no field `{f}`"));
    }
    v.inputs()
        .into_iter()
        .find(|f| scope.input_field(f).is_none())
        .map(|f| format!("the dialog has no field `{f}`"))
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
        let out = self.target_problems(&r.package, &r.targets);
        if !out.is_empty() {
            return out;
        }
        let watched = match &r.trigger {
            Trigger::On(on) => match self.on_problems(r, on) {
                Ok(found) => Some(found),
                Err(m) => return vec![m],
            },
            Trigger::Schedule(_) => None,
        };
        let scope = StepScope {
            package: &r.package,
            targets: &r.targets,
            record: watched.as_ref().map(|(t, f)| (t.as_str(), f)),
            input: None,
        };
        self.steps_problems(&scope, &r.actions)
    }

    /// Every target exists and the package may use it.
    pub(super) fn target_problems(&self, package: &str, targets: &[RuleTarget]) -> Vec<String> {
        targets
            .iter()
            .filter_map(|t| {
                self.check_target(package, &t.requires)
                    .map(|m| format!("target `{}`: {m}", t.key))
            })
            .collect()
    }

    /// What is wrong with the steps of `do`, each named by its number.
    pub(super) fn steps_problems(&self, scope: &StepScope, actions: &[Action]) -> Vec<String> {
        let mut out = Vec::new();
        for n in 0..actions.len() {
            out.extend(
                self.action_problems(scope, &actions[..=n])
                    .into_iter()
                    .map(|m| format!("do #{}: {m}", n + 1)),
            );
        }
        out
    }

    /// The watched target and its fields, or what is wrong with `[on]`.
    fn on_problems(&self, r: &Rule, on: &OnEvent) -> Result<(String, Fields), String> {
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
            let p = self.process(&r.package, pid, &t.requires)?;
            if let Some(step) = &on.transition {
                if p.transition(step).is_none() {
                    return Err(format!("on.transition: `{pid}` has no step `{step}`"));
                }
            }
        }
        Ok((t.requires.clone(), fields))
    }

    fn process<'a>(
        &'a self,
        package: &str,
        id: &str,
        target: &str,
    ) -> Result<&'a crate::process::Process, String> {
        let p = self
            .reg
            .processes
            .get(id)
            .ok_or_else(|| format!("unknown process `{id}`"))?;
        if !self.visible(package, id) {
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
    /// `before`: the steps before this one, for `@created.<step>`.
    fn record_target(
        &self,
        scope: &StepScope,
        record: &RecordRef,
        before: &[Action],
    ) -> Result<String, String> {
        let (name, field) = match record {
            RecordRef::Trigger => {
                return scope
                    .record
                    .map(|(t, _)| t.to_string())
                    .ok_or_else(|| "@record: there is no record here".to_string())
            }
            RecordRef::Field(f) => (format!("@record.{f}"), scope.record_field(f)),
            RecordRef::Input(f) => (format!("@input.{f}"), scope.input_field(f)),
            RecordRef::Created(n) => {
                return match before.get(n - 1) {
                    Some(Action::Create { target, .. }) => scope
                        .target(target)
                        .map(|t| t.requires.clone())
                        .ok_or_else(|| format!("create: no target `{target}`")),
                    _ => Err(format!("@created.{n}: step #{n} is not an earlier create")),
                }
            }
        };
        let field = field.ok_or_else(|| format!("{name}: there is no such field"))?;
        let to = match (&field.def.type_id[..], &field.def.options.target) {
            ("core.ref", Some(to)) => to,
            _ => return Err(format!("{name}: not a reference field")),
        };
        scope
            .targets
            .iter()
            .find(|t| {
                &t.requires == to
                    || self.reg.fits(&t.requires, to)
                    || self.reg.fits(to, &t.requires)
            })
            .map(|t| t.requires.clone())
            .ok_or_else(|| format!("{name} points to `{to}`: add a target for it"))
    }

    /// Problems of the last of `steps`; the others are the steps before it.
    fn action_problems(&self, scope: &StepScope, steps: &[Action]) -> Vec<String> {
        let (a, before) = steps.split_last().expect("at least one step");
        let target = match a {
            Action::Create { target, .. } => match scope.target(target) {
                Some(t) => Ok(t.requires.clone()),
                None => Err(format!("create: no target `{target}`")),
            },
            Action::Update { record, .. } | Action::Transition { record, .. } => {
                self.record_target(scope, record, before)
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
                    match fields.get(id) {
                        Some(dest) => out.extend(value_problem(dest, v, scope)),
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
            } => self.transition_problems(scope, &target, process, transition, comment.as_ref()),
        }
    }

    fn transition_problems(
        &self,
        scope: &StepScope,
        target: &str,
        process: &str,
        transition: &str,
        comment: Option<&Value>,
    ) -> Vec<String> {
        let p = match self.process(scope.package, process, target) {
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
        if let Some(m) = comment.and_then(|c| text_problem(c, scope)) {
            out.push(format!("comment: {m}"));
        }
        out
    }
}
