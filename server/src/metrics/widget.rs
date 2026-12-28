//! Widgets: a kind (code) and a file (settings), like views. A widget shows metrics of its
//! targets (number, chart, progress) or records of one target (countdown, list). On a
//! page it is a block that binds its targets to tables and may change its goals, period
//! and range.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::def::{FieldSeries, MetricSpec, Period, Transform, OWN};
use crate::fields::I18n;
use crate::process::rule::RuleTarget;
use crate::views::{Filter, Sort};

/// Where a kind of widget gets what it shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Data {
    /// Metrics of its targets.
    Metrics,
    /// Records of one target (`source`).
    Records,
    /// Its own API, finding its tables itself: «Сегодня» (docs/023). The interfaces are
    /// those of the tables it shows, so a block can leave some of them out.
    Own(&'static [&'static str]),
    /// Its own API over the one table its target is bound to: flashcards (docs/078).
    Target,
}

/// Kinds of widgets the code can draw, each with its module under `web/js/kinds/`, loaded
/// the first time a page shows one.
pub const WIDGET_KINDS: &[(&str, &str, Data)] = &[
    ("core.number", "number", Data::Metrics),
    ("core.chart", "chart", Data::Metrics),
    ("core.progress", "progress", Data::Metrics),
    ("core.calendar", "calendar", Data::Metrics),
    ("core.pivot", "pivot", Data::Metrics),
    ("core.share", "share", Data::Metrics),
    ("core.countdown", "countdown", Data::Records),
    ("core.list", "list", Data::Records),
    // The report builder (docs/036): it asks the metrics API itself, over any table.
    ("core.explorer", "explorer", Data::Own(&[])),
    ("core.day_header", "today-head", Data::Own(&["core.task"])),
    ("core.timeline", "today-tasks", Data::Own(&["core.task"])),
    ("core.checklist", "today-tasks", Data::Own(&["core.task"])),
    (
        "core.day_records",
        "today-dated",
        Data::Own(&["core.dated"]),
    ),
    (
        "core.ahead",
        "today-dated",
        Data::Own(&["core.deadline", "core.milestone"]),
    ),
    ("core.task_plan", "today-plan", Data::Own(&["core.task"])),
    (
        "core.day_plan",
        "course-day",
        Data::Own(&[
            "core.track_item",
            "core.period",
            "core.check",
            "core.task",
            "core.deadline",
        ]),
    ),
    ("core.flashcards", "flashcards", Data::Target),
    (
        "core.period_calendar",
        "course-calendar",
        Data::Own(&[
            "core.track_item",
            "core.period",
            "core.check",
            "core.deadline",
            "core.milestone",
        ]),
    ),
];

pub fn kind_module(kind: &str) -> Option<String> {
    WIDGET_KINDS
        .iter()
        .find(|(k, ..)| *k == kind)
        .map(|(_, m, _)| format!("js/kinds/{m}.js"))
}

pub fn data_of(kind: &str) -> Option<Data> {
    WIDGET_KINDS
        .iter()
        .find(|(k, ..)| *k == kind)
        .map(|(.., d)| *d)
}

/// Interfaces of the tables a kind finds itself; empty for the others.
pub fn reads(kind: &str) -> &'static [&'static str] {
    match data_of(kind) {
        Some(Data::Own(ifaces)) => ifaces,
        _ => &[],
    }
}

/// Kinds that show metrics; the others show records of their `source` or their own.
pub fn shows_metrics(kind: &str) -> bool {
    data_of(kind) == Some(Data::Metrics)
}

pub const MAX_SERIES: usize = 4;
pub const MAX_LINES: usize = 4;
pub const MAX_WIDTH: u8 = 4;
pub const MAX_TITLE: usize = 120;
/// The kind that reviews flashcards (docs/078).
pub const FLASHCARDS: &str = "core.flashcards";

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SeriesDef {
    pub metric: String,
    pub target: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<I18n>,
}

/// A goal line on a chart; a block may set its own value.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Line {
    pub value: String,
    pub title: I18n,
}

/// Records of one target, for a countdown or a list.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub target: String,
    /// The date a countdown counts to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    /// Columns of a list; a countdown shows the record's title.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub columns: Vec<String>,
    #[serde(rename = "where", default, skip_serializing_if = "Vec::is_empty")]
    pub filters: Vec<Filter>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sort: Option<Sort>,
    #[serde(default = "five")]
    pub limit: u32,
}

fn five() -> u32 {
    5
}

#[derive(Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum ChartStyle {
    #[default]
    Line,
    Bar,
    /// Bars of the series one on another: groups of a second breakdown.
    Stacked,
}

/// Two series as one: the first divided by the second, per point.
#[derive(Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Ratio {
    /// In percent: done of planned.
    Percent,
    /// As a number: mistakes per mock.
    Per,
}

#[derive(Serialize, Clone, Debug)]
pub struct WidgetDef {
    pub id: String,
    pub package: String,
    pub title: I18n,
    /// The file's `kind`; named apart from the catalog's `kind` of every detail, like a
    /// view's `view_kind`.
    #[serde(rename = "widget_kind")]
    pub kind: String,
    pub targets: Vec<RuleTarget>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub series: Vec<SeriesDef>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<Line>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
    pub chart: ChartStyle,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ratio: Option<Ratio>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transform: Option<Transform>,
}

impl WidgetDef {
    pub fn target(&self, key: &str) -> Option<&RuleTarget> {
        self.targets.iter().find(|t| t.key == key)
    }

    /// Does a series count the field series a block chooses?
    pub fn uses_field_series(&self) -> bool {
        self.series
            .iter()
            .any(|s| s.metric == super::def::FIELD_SERIES)
    }
}

fn two() -> u8 {
    2
}

/// A widget kept whole in its block (docs/070): what a widget file says, with the metrics
/// of its series. A series names one of `metrics`, or the field series the block chooses.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct WidgetSpec {
    pub kind: String,
    pub title: I18n,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub targets: Vec<RuleTarget>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub series: Vec<SeriesDef>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<Line>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
    #[serde(default)]
    pub chart: ChartStyle,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ratio: Option<Ratio>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transform: Option<Transform>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub metrics: Vec<MetricSpec>,
}

/// What a block keeps in place of a widget's file and the metrics it names.
pub const BLOCK_WIDGET: &str = "own.block";

impl WidgetSpec {
    /// A widget of a file as a block keeps it, with the metrics its series name.
    pub fn of(w: &WidgetDef, metrics: Vec<MetricSpec>) -> Self {
        WidgetSpec {
            kind: w.kind.clone(),
            title: w.title.clone(),
            targets: w.targets.clone(),
            series: w.series.clone(),
            lines: w.lines.clone(),
            source: w.source.clone(),
            chart: w.chart,
            ratio: w.ratio,
            transform: w.transform,
            metrics,
        }
    }

    pub fn to_def(&self) -> WidgetDef {
        WidgetDef {
            id: BLOCK_WIDGET.to_string(),
            package: OWN.to_string(),
            title: self.title.clone(),
            kind: self.kind.clone(),
            targets: self.targets.clone(),
            series: self.series.clone(),
            lines: self.lines.clone(),
            source: self.source.clone(),
            chart: self.chart,
            ratio: self.ratio,
            transform: self.transform,
        }
    }
}

/// A widget on a page: a widget of the catalog by ID, or one kept whole (`def`).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct WidgetBlock {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub widget: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub def: Option<Box<WidgetSpec>>,
    /// Its own title instead of the widget's: what a chosen field counts, in words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Target key → collection ID, anywhere in the workspace.
    pub targets: BTreeMap<String, String>,
    /// Columns of the widget grid it takes, 1 to 4.
    #[serde(default = "two")]
    pub width: u8,
    /// Own values of the widget's goal lines, in their order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<String>,
    /// Own period of series in time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub period: Option<Period>,
    /// Own range of dates, `YYYY-MM-DD`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    /// What the field series counts, for widgets that use it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<FieldSeries>,
    /// Tables a widget that finds its own leaves out.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skip: Vec<String>,
    /// Own style of a chart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chart: Option<ChartStyle>,
    /// Own running total or average of a series in time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transform: Option<Transform>,
    /// Flashcards: new cards a day (docs/078).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_per_day: Option<u16>,
    /// Flashcards: which records of the table are cards, fixed values only.
    #[serde(rename = "where", default, skip_serializing_if = "Vec::is_empty")]
    pub filters: Vec<Filter>,
}

impl WidgetBlock {
    /// Has the block its own range of days, so the page's range does not apply?
    pub fn pinned(&self) -> bool {
        self.from.is_some() || self.to.is_some()
    }
}
