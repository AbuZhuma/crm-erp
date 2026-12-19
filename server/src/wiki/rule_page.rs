//! The wiki page of a rule: when it runs, what it works on, what it does.

use super::detail::{links, push};
use super::{link, plain, Link, Page};
use crate::i18n::Strings;
use crate::packages::Registry;
use crate::process::rule::{Action, RecordRef, Trigger};
use crate::process::schedule::Every;

fn record(r: &RecordRef) -> String {
    match r {
        RecordRef::Trigger => "@record".to_string(),
        RecordRef::Field(f) => format!("@record.{f}"),
    }
}

fn fields_note(fields: &std::collections::BTreeMap<String, crate::process::rule::Value>) -> String {
    fields.keys().cloned().collect::<Vec<_>>().join(", ")
}

pub fn rule(reg: &Registry, id: &str, t: &Strings, p: &mut Page) {
    let lang = t.code;
    let r = &reg.rules[id];
    let when = match &r.trigger {
        Trigger::On(on) => {
            let event = serde_json::to_value(on.event)
                .ok()
                .and_then(|v| v.as_str().map(str::to_string))
                .unwrap_or_default();
            let mut note = format!("{event} · {}", on.target);
            if let Some(pid) = &on.process {
                note += &format!(" · {pid}");
            }
            if let Some(step) = &on.transition {
                note += &format!(".{step}");
            }
            if !on.changed.is_empty() {
                note += &format!(" · {}", on.changed.join(", "));
            }
            note
        }
        Trigger::Schedule(s) => {
            let every = match &s.every {
                Every::Day => "day".to_string(),
                Every::Weekday => "weekday".to_string(),
                Every::Week { days } => format!("week: {}", days.join(", ")),
                Every::Month { day } => format!("month: {day}"),
            };
            let interval = if s.interval > 1 {
                format!(" × {}", s.interval)
            } else {
                String::new()
            };
            format!("{every}{interval} · {}", s.at)
        }
    };
    p.facts.push((t.wiki_when, plain(when)));
    let targets = r.targets.iter().map(|x| Link {
        note: format!("{} · {}", x.key, x.requires),
        ..link(reg, &x.requires, lang)
    });
    push(&mut p.lists, t.wiki_targets, targets.collect());
    let actions = r.actions.iter().map(|a| match a {
        Action::Create { target, fields } => {
            plain(format!("create → {target}: {}", fields_note(fields)))
        }
        Action::Update {
            record: rec,
            fields,
        } => plain(format!("update {}: {}", record(rec), fields_note(fields))),
        Action::Transition {
            record: rec,
            process,
            transition,
            ..
        } => Link {
            note: format!("{} · {process}.{transition}", record(rec)),
            ..link(reg, process, lang)
        },
    });
    push(&mut p.lists, t.wiki_actions, actions.collect());
    let templates = reg
        .templates
        .values()
        .filter(|x| x.rules.iter().any(|tr| tr.rule == r.id))
        .map(|x| &x.id);
    push(&mut p.lists, t.wiki_used_in, links(reg, templates, lang));
}
