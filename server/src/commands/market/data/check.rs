//! The author's plan checked against the package (docs/079, part 6): every table, field
//! and record it names is there, each action fits its question's kind, the weeks are in
//! parts that follow each other.

use std::collections::HashSet;

use chrono::Datelike;

use super::answers::{check_one, parse_date, NEXT_MONDAY};
use super::weeks::{monday, week_of};
use super::{Action, Kind, Mode, Pack, Plan, Question, TableField, Target};
use crate::error::ApiError;
use crate::fields::name_ok;

fn bad(at: impl Into<String>, message: impl Into<String>) -> ApiError {
    ApiError::invalid("invalid_plan", message).field(format!("plan.{}", at.into()))
}

struct Ctx<'a> {
    pack: &'a Pack,
}

impl Ctx<'_> {
    fn field(&self, at: &str, table: &str, field: &str) -> Result<&str, ApiError> {
        let t = self
            .pack
            .tables
            .iter()
            .find(|t| t.key == table)
            .ok_or_else(|| bad(at, format!("the package has no table {table}")))?;
        t.type_of(field)
            .ok_or_else(|| bad(at, format!("the table «{}» has no field {field}", t.name)))
    }

    fn record(&self, at: &str, id: &str) -> Result<(), ApiError> {
        let there = self
            .pack
            .tables
            .iter()
            .flat_map(|t| &t.records)
            .any(|r| r.id == id);
        if there {
            Ok(())
        } else {
            Err(bad(at, format!("the package has no record {id}")))
        }
    }

    fn target(&self, at: &str, t: &Target) -> Result<&str, ApiError> {
        let ty = self.field(at, &t.table, &t.field)?;
        if let Some(r) = &t.record {
            let t = self.pack.tables.iter().find(|x| x.key == t.table);
            if !t.is_some_and(|t| t.records.iter().any(|x| x.id == *r)) {
                return Err(bad(at, format!("the table has no record {r}")));
            }
        }
        Ok(ty)
    }

    fn table_field(&self, at: &str, tf: &TableField) -> Result<&str, ApiError> {
        self.field(at, &tf.table, &tf.field)
    }
}

pub fn check(pack: &Pack, plan: &Plan) -> Result<(), ApiError> {
    let cx = Ctx { pack };
    let start = parse_date(&plan.start).ok_or_else(|| bad("start", "a date YYYY-MM-DD"))?;
    if start.weekday().num_days_from_monday() != 0 {
        return Err(bad("start", "week 1 starts on a Monday"));
    }
    segments(plan)?;
    if let Some(r) = &plan.reserve {
        if !pack.tables.iter().any(|t| t.has_field(&r.field)) || r.order.is_empty() {
            return Err(bad(
                "reserve",
                "a field of the topics and the order of its values",
            ));
        }
    }
    for (n, tf) in plan.week_fields.iter().enumerate() {
        if cx.table_field(&format!("week_fields.{n}"), tf)? != "core.integer" {
            return Err(bad(format!("week_fields.{n}"), "week numbers are integers"));
        }
    }
    for (n, id) in plan.fixed.iter().enumerate() {
        cx.record(&format!("fixed.{n}"), id)?;
    }
    form(&cx, plan)
}

fn segments(plan: &Plan) -> Result<(), ApiError> {
    let mut next = 1;
    for (n, s) in plan.segments.iter().enumerate() {
        let at = format!("segments.{n}");
        if s.from != next || s.to < s.from {
            return Err(bad(
                at,
                format!("parts follow each other from week 1; this one starts at {next}"),
            ));
        }
        if (n == 0) != (s.mode == Mode::Start) {
            return Err(bad(
                at,
                "the first part is the one from the start, the others go to the exam",
            ));
        }
        next = s.to + 1;
    }
    let exams = plan.segments.iter().any(|s| s.mode == Mode::Exam);
    let sample_exam = plan.form.iter().find_map(|q| match q.action {
        Action::Deadline { .. } => q.default.as_ref()?.as_str().and_then(parse_date),
        _ => None,
    });
    if !exams {
        return Ok(());
    }
    let Some(sample_exam) = sample_exam else {
        return Err(bad(
            "segments",
            "parts to the exam need a question «exam date» with the sample's date as its default",
        ));
    };
    // The plan moves the parts to the exam by the weeks the exam moves: the sample's exam
    // must be the week right after them, or the plan would keep a gap before it.
    let base = parse_date(&plan.start).map(monday);
    if base.is_some_and(|b| week_of(sample_exam, b) != next) {
        return Err(bad(
            "segments",
            format!(
                "the sample's exam date falls in week {next} of the plan, right after its parts"
            ),
        ));
    }
    Ok(())
}

fn kinds(q: &Question, at: &str, allowed: &[Kind]) -> Result<(), ApiError> {
    if allowed.contains(&q.kind) {
        Ok(())
    } else {
        Err(bad(
            format!("{at}.kind"),
            "this action needs another kind of question",
        ))
    }
}

fn form(cx: &Ctx, plan: &Plan) -> Result<(), ApiError> {
    let mut ids = HashSet::new();
    let mut once = HashSet::new();
    for (n, q) in plan.form.iter().enumerate() {
        let at = format!("form.{n}");
        if !name_ok(&q.id) || !ids.insert(q.id.as_str()) {
            return Err(bad(
                format!("{at}.id"),
                "a-z, 0-9 and _, unique in the form",
            ));
        }
        if q.label.ru.trim().is_empty() || q.label.en.trim().is_empty() {
            return Err(bad(format!("{at}.label"), "both languages"));
        }
        let mut seen = HashSet::new();
        if q.options.iter().any(|o| !seen.insert(o.id.as_str())) {
            return Err(bad(format!("{at}.options"), "option IDs are unique"));
        }
        if matches!(q.kind, Kind::Choice | Kind::Multi) && q.options.is_empty() {
            return Err(bad(format!("{at}.options"), "a choice has options"));
        }
        if let Some(d) = &q.default {
            let relative = q.kind == Kind::Date && d.as_str() == Some(NEXT_MONDAY);
            if !relative {
                check_one(q, d)
                    .map_err(|_| bad(format!("{at}.default"), "the default is no valid answer"))?;
            }
        }
        action(cx, q, &at, &mut once)?;
    }
    Ok(())
}

fn action<'a>(
    cx: &Ctx,
    q: &'a Question,
    at: &str,
    once: &mut HashSet<&'a str>,
) -> Result<(), ApiError> {
    let single = |name: &'a str, once: &mut HashSet<&'a str>| {
        if once.insert(name) {
            Ok(())
        } else {
            Err(bad(
                format!("{at}.action"),
                format!("one question «{name}» at most"),
            ))
        }
    };
    match &q.action {
        Action::Start => {
            single("start", once)?;
            kinds(q, at, &[Kind::Date])
        }
        Action::Deadline { sets } => {
            single("deadline", once)?;
            kinds(q, at, &[Kind::Date])?;
            for (n, t) in sets.iter().enumerate() {
                if cx.target(&format!("{at}.action.sets.{n}"), t)? != "core.date" {
                    return Err(bad(
                        format!("{at}.action.sets.{n}"),
                        "the exam date goes to a date field",
                    ));
                }
            }
            Ok(())
        }
        Action::Hours { base } => {
            single("hours", once)?;
            kinds(q, at, &[Kind::Number])?;
            if *base > 0.0 {
                Ok(())
            } else {
                Err(bad(
                    format!("{at}.action.base"),
                    "the sample's hours a day, above zero",
                ))
            }
        }
        Action::Include {
            tables,
            values,
            records,
        } => {
            kinds(q, at, &[Kind::Bool, Kind::Choice, Kind::Multi])?;
            for (n, tf) in tables.iter().enumerate() {
                cx.table_field(&format!("{at}.action.tables.{n}"), tf)?;
            }
            if !tables.is_empty() && values.is_empty() {
                return Err(bad(
                    format!("{at}.action.values"),
                    "the values the question decides on",
                ));
            }
            for (n, id) in records.iter().enumerate() {
                cx.record(&format!("{at}.action.records.{n}"), id)?;
            }
            Ok(())
        }
        Action::SkipTrack { when, tracks } => {
            kinds(q, at, &[Kind::Choice, Kind::Multi])?;
            if when.is_empty()
                || tracks.is_empty()
                || when.iter().any(|w| !q.options.iter().any(|o| o.id == *w))
            {
                return Err(bad(
                    format!("{at}.action"),
                    "answers among the options and the tracks they skip",
                ));
            }
            Ok(())
        }
        Action::Set { target, map } => {
            cx.target(&format!("{at}.action.target"), target)?;
            if map.keys().any(|k| !q.options.iter().any(|o| o.id == *k)) {
                return Err(bad(
                    format!("{at}.action.map"),
                    "keys are options of the question",
                ));
            }
            Ok(())
        }
    }
}
