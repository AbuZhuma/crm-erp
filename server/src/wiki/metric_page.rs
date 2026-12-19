//! The wiki pages of metrics, widgets and widget kinds (docs/023): what a metric counts
//! over what, what a widget shows, which widgets use a kind or a metric.

use super::detail::{links, push};
use super::{link, plain, Link, Page};
use crate::i18n::Strings;
use crate::packages::Registry;

fn name<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_value(v)
        .ok()
        .and_then(|j| j.as_str().map(str::to_string))
        .unwrap_or_default()
}

pub fn widget_kind(reg: &Registry, id: &str, t: &Strings, p: &mut Page) {
    let used = reg.widgets.values().filter(|w| w.kind == id).map(|w| &w.id);
    push(&mut p.lists, t.wiki_group_widget, links(reg, used, t.code));
}

pub fn metric(reg: &Registry, id: &str, t: &Strings, p: &mut Page) {
    let lang = t.code;
    let m = &reg.metrics[id];
    p.facts
        .push((t.wiki_kind_schema, link(reg, &m.requires, lang)));
    let value = match &m.value.field {
        Some(f) => format!("{} · {f}", name(&m.value.op)),
        None => name(&m.value.op),
    };
    p.facts.push((t.wiki_value, plain(value)));
    if let Some(by) = &m.by {
        let series = match by.period {
            Some(period) => format!("{} · {}", by.field, period.name()),
            None => by.field.clone(),
        };
        p.facts.push((t.wiki_series_by, plain(series)));
    }
    if let Some(sign) = &m.sign {
        p.facts.push((
            t.wiki_sign,
            plain(format!("{} · {}", sign.field, sign.minus.join(", "))),
        ));
    }
    let filters = m.filters.iter().map(|f| {
        plain(format!(
            "{} {} {}",
            f.field,
            f.op,
            f.value.as_deref().unwrap_or_default()
        ))
    });
    push(&mut p.lists, t.wiki_filters, filters.collect());
    let used = reg
        .widgets
        .values()
        .filter(|w| w.series.iter().any(|s| s.metric == id))
        .map(|w| &w.id);
    push(&mut p.lists, t.wiki_used_in, links(reg, used, lang));
}

pub fn widget(reg: &Registry, id: &str, t: &Strings, p: &mut Page) {
    let lang = t.code;
    let w = &reg.widgets[id];
    p.facts
        .push((t.wiki_kind_widget_kind, link(reg, &w.kind, lang)));
    let targets = w.targets.iter().map(|x| Link {
        note: format!("{} · {}", x.key, x.requires),
        ..link(reg, &x.requires, lang)
    });
    push(&mut p.lists, t.wiki_targets, targets.collect());
    let series = w.series.iter().map(|s| Link {
        note: s.target.clone(),
        ..link(reg, &s.metric, lang)
    });
    push(&mut p.lists, t.wiki_group_metric, series.collect());
    let goals = w
        .lines
        .iter()
        .map(|l| plain(format!("{} · {}", l.title.get(lang), l.value)));
    push(&mut p.lists, t.wiki_goals, goals.collect());
    if let Some(s) = &w.source {
        let mut what = vec![s.target.clone()];
        what.extend(s.date.clone());
        what.extend(s.columns.iter().cloned());
        p.facts.push((t.wiki_source, plain(what.join(" · "))));
    }
}
