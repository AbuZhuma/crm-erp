//! What a page block shows, whether it keeps it whole or names a ready one, and the copy
//! that keeps a ready view, form or widget of a package in the block itself (docs/070).
//! Details of the core stay named: they are code, not ready things.

use crate::metrics::def::{MetricDef, MetricSpec, FIELD_SERIES};
use crate::metrics::widget::{WidgetBlock, WidgetDef, WidgetSpec};
use crate::packages::registry::package_of;
use crate::packages::Registry;
use crate::views::{Block, PageBlock, FORM_KIND, NOTEBOOK_KIND};

const CORE: &str = "core";

/// The widget a block shows, and the metrics its series name.
pub struct Shown {
    pub def: WidgetDef,
    /// Metrics the block keeps; `None` when it names a widget, whose metrics are files.
    own: Option<Vec<MetricDef>>,
}

impl Shown {
    pub fn of(reg: &Registry, b: &WidgetBlock) -> Option<Self> {
        if let Some(spec) = &b.def {
            return Some(Shown {
                def: spec.to_def(),
                own: Some(spec.metrics.iter().map(MetricSpec::to_def).collect()),
            });
        }
        let w = reg.widgets.get(b.widget.as_deref()?)?;
        Some(Shown {
            def: w.clone(),
            own: None,
        })
    }

    /// The metric a series names; the field series is the block's choice, not here.
    pub fn metric(&self, reg: &Registry, id: &str) -> Option<MetricDef> {
        match &self.own {
            Some(own) => own.iter().find(|m| m.id == id).cloned(),
            None => reg.metrics.get(id).cloned(),
        }
    }

    /// Every metric its series name, in their order.
    pub fn metrics(&self, reg: &Registry) -> Vec<MetricDef> {
        self.def
            .series
            .iter()
            .filter(|s| s.metric != FIELD_SERIES)
            .filter_map(|s| self.metric(reg, &s.metric))
            .collect()
    }
}

/// The block with what it names from packages copied into it.
pub fn keep(reg: &Registry, b: PageBlock) -> PageBlock {
    match b {
        PageBlock::View(v) => PageBlock::View(keep_view(reg, v)),
        PageBlock::Widget(w) => PageBlock::Widget(keep_widget(reg, w)),
    }
}

/// The view of the core of the same kind as a package's view.
fn core_view(view_kind: &str) -> Option<&'static str> {
    match view_kind {
        "core.table" => Some("core.any_table"),
        "core.cards" => Some("core.any_cards"),
        FORM_KIND => Some("core.any_form"),
        NOTEBOOK_KIND => Some("core.any_notebook"),
        _ => None,
    }
}

fn some_if<T>(list: &[T]) -> Option<Vec<T>>
where
    T: Clone,
{
    (!list.is_empty()).then(|| list.to_vec())
}

fn keep_view(reg: &Registry, mut b: Block) -> Block {
    let ready = reg.views.get(&b.view).filter(|v| v.package != CORE);
    if let Some((v, core)) = ready.and_then(|v| core_view(&v.view_kind).map(|c| (v, c))) {
        b.view = core.to_string();
        // The block's own settings stay over the view's, as they were shown.
        if v.view_kind != FORM_KIND {
            b.columns = b.columns.or_else(|| some_if(&v.columns));
            b.sort = b.sort.or_else(|| v.sort.clone());
            b.filters = b.filters.or_else(|| some_if(&v.filters));
            b.badge = b.badge.or_else(|| v.badge.clone());
            b.export = b.export.or_else(|| v.export.clone());
        }
    }
    if let Some(f) = b.form.as_deref().and_then(|id| reg.forms.get(id)) {
        b.groups = Some(f.groups.clone());
        b.form = None;
    }
    b
}

fn keep_widget(reg: &Registry, mut b: WidgetBlock) -> WidgetBlock {
    let Some(id) = b.widget.as_deref() else {
        return b;
    };
    if package_of(id) == CORE {
        return b;
    }
    let Some(w) = reg.widgets.get(id) else {
        return b;
    };
    let mut metrics: Vec<MetricSpec> = Vec::new();
    for s in w.series.iter().filter(|s| s.metric != FIELD_SERIES) {
        let Some(m) = reg.metrics.get(&s.metric) else {
            return b;
        };
        if !metrics.iter().any(|x| x.id == m.id) {
            metrics.push(MetricSpec::of(m));
        }
    }
    b.def = Some(Box::new(WidgetSpec::of(w, metrics)));
    b.widget = None;
    b
}

/// Does a widget the block keeps read this field of this table: in a metric of a series
/// bound to it, or in its list of records?
pub fn kept_reads(b: &WidgetBlock, coll_id: &str, field: &str) -> bool {
    let Some(spec) = &b.def else {
        return false;
    };
    let bound = |key: &str| b.targets.get(key).is_some_and(|c| c == coll_id);
    let in_metric = spec
        .series
        .iter()
        .filter(|s| bound(&s.target))
        .filter_map(|s| spec.metrics.iter().find(|m| m.id == s.metric))
        .any(|m| metric_reads(m, field));
    let in_source = spec.source.as_ref().is_some_and(|s| {
        bound(&s.target)
            && (s.columns.iter().any(|c| c == field)
                || s.date.as_deref() == Some(field)
                || s.sort.as_ref().is_some_and(|x| x.field == field)
                || s.filters.iter().any(|f| f.field == field))
    });
    in_metric || in_source
}

fn metric_reads(m: &MetricSpec, field: &str) -> bool {
    m.value.field.as_deref() == Some(field)
        || m.by.as_ref().is_some_and(|x| x.field == field)
        || m.filters.iter().any(|f| f.field == field)
        || m.sign.as_ref().is_some_and(|x| x.field == field)
        || m.within.as_ref().is_some_and(|x| x.field == field)
        || m.split.as_ref().is_some_and(|x| x.field == field)
        || m.date.as_deref() == Some(field)
}
