//! What a metric counts: an aggregate of a field (or of records), maybe in a series by
//! period of a date field or by the options of a choice field, over records that pass
//! its conditions.

use serde::{Deserialize, Serialize};

use super::ANY;
use crate::fields::I18n;
use crate::views::Filter;

/// The metric whose field, date and aggregate a block chooses (`core.field_series`).
pub const FIELD_SERIES: &str = "core.field_series";

#[derive(Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Agg {
    Count,
    Sum,
    Avg,
    Min,
    Max,
    /// The value of the latest record (by the series date, else by creation).
    Last,
    /// Days in a row up to today with at least one record.
    Streak,
    /// The sum divided by the days of the group (up to today): "1 h 20 min a day".
    #[serde(rename = "per_day")]
    PerDay,
    /// The largest sum of one day in the group: the best day.
    Best,
}

impl Agg {
    /// Aggregates that read a number field.
    pub fn needs_field(self) -> bool {
        !matches!(self, Agg::Count | Agg::Streak)
    }

    /// Aggregates counted from the sums of single days.
    pub fn by_days(self) -> bool {
        matches!(self, Agg::PerDay | Agg::Best)
    }

    /// Does a goal for a period grow with a longer one: a sum does, a score does not.
    pub fn adds_up(self) -> bool {
        matches!(self, Agg::Count | Agg::Sum)
    }
}

#[derive(Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Period {
    Day,
    Week,
    Month,
    Quarter,
    Year,
}

impl Period {
    pub const ALL: [Period; 5] = [
        Period::Day,
        Period::Week,
        Period::Month,
        Period::Quarter,
        Period::Year,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Period::Day => "day",
            Period::Week => "week",
            Period::Month => "month",
            Period::Quarter => "quarter",
            Period::Year => "year",
        }
    }
}

/// A part of a moment the records are grouped by: when one usually does something.
#[derive(Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Part {
    /// 1 (Monday) to 7 (Sunday).
    Weekday,
    /// 0 to 23, of a date-time only.
    Hour,
}

impl Part {
    pub fn name(self) -> &'static str {
        match self {
            Part::Weekday => "weekday",
            Part::Hour => "hour",
        }
    }

    /// The groups in their order.
    pub fn keys(self) -> Vec<String> {
        match self {
            Part::Weekday => (1..=7).map(|n| n.to_string()).collect(),
            Part::Hour => (0..24).map(|n| n.to_string()).collect(),
        }
    }
}

/// What a result shows apart from the counted values.
#[derive(Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Transform {
    /// Each point adds the ones before.
    Cumulative,
    /// Each point is the average of it and the six before.
    Avg7,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ValueSpec {
    pub op: Agg,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
}

/// A series: by period or part of a date field, or by the options of a choice field (or
/// the records a reference points to).
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct By {
    pub field: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub period: Option<Period>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<Part>,
}

/// The second breakdown: one series per option of a choice field or per record a
/// reference points to, "direction × week".
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Split {
    pub field: String,
}

/// Only records of the current period of a date field, in the member's zone: "expenses
/// by category this month".
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Within {
    pub field: String,
    pub period: Period,
}

/// A sum where records with these options of a choice field count negative.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Sign {
    pub field: String,
    pub minus: Vec<String>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct MetricDef {
    pub id: String,
    pub package: String,
    pub title: I18n,
    /// The schema or interface it counts over; [`ANY`] for the field series.
    pub requires: String,
    pub value: ValueSpec,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<By>,
    #[serde(rename = "where", skip_serializing_if = "Vec::is_empty")]
    pub filters: Vec<Filter>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sign: Option<Sign>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub within: Option<Within>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub split: Option<Split>,
    /// The date a chosen range of days applies to, when `by` is not a date.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
}

/// A metric kept in a widget block (docs/070): what a metric file says, without the
/// table it needs, since the block's target names one. `id` is what the block's series
/// and goals call it; a copied metric keeps the ID of its file.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MetricSpec {
    pub id: String,
    pub title: I18n,
    pub value: ValueSpec,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<By>,
    #[serde(rename = "where", default, skip_serializing_if = "Vec::is_empty")]
    pub filters: Vec<Filter>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sign: Option<Sign>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub within: Option<Within>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub split: Option<Split>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
}

impl MetricSpec {
    /// A metric of a file as a block keeps it.
    pub fn of(m: &MetricDef) -> Self {
        MetricSpec {
            id: m.id.clone(),
            title: m.title.clone(),
            value: m.value.clone(),
            by: m.by.clone(),
            filters: m.filters.clone(),
            sign: m.sign.clone(),
            within: m.within.clone(),
            split: m.split.clone(),
            date: m.date.clone(),
        }
    }

    /// The metric to count: over any table, its fields checked against the one counted.
    pub fn to_def(&self) -> MetricDef {
        MetricDef {
            id: self.id.clone(),
            package: OWN.to_string(),
            title: self.title.clone(),
            requires: ANY.to_string(),
            value: self.value.clone(),
            by: self.by.clone(),
            filters: self.filters.clone(),
            sign: self.sign.clone(),
            within: self.within.clone(),
            split: self.split.clone(),
            date: self.date.clone(),
        }
    }
}

/// The package of what a block keeps itself.
pub const OWN: &str = "own";

/// What a block chooses for the field series.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct FieldSeries {
    /// A number or money field; none counts records.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    /// A date or date-time field, or `created_at`: the series in time, and the field a
    /// range of days applies to.
    pub date: String,
    pub op: Agg,
    /// A choice or reference field to group by instead of periods of the date.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    /// A part of the date to group by instead of periods.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<Part>,
    /// The second breakdown, a choice or reference field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub split: Option<String>,
    #[serde(rename = "where", default, skip_serializing_if = "Vec::is_empty")]
    pub filters: Vec<Filter>,
}

impl MetricDef {
    /// The field series as a metric, from a block's choice.
    pub fn field_series(fs: &FieldSeries, period: Period) -> Self {
        MetricDef {
            id: FIELD_SERIES.to_string(),
            package: "core".to_string(),
            title: I18n {
                ru: "Ряд по полю".to_string(),
                en: "Field series".to_string(),
            },
            requires: ANY.to_string(),
            value: ValueSpec {
                op: fs.op,
                field: fs.field.clone(),
            },
            by: Some(match (&fs.by, fs.part) {
                (Some(field), _) => By {
                    field: field.clone(),
                    period: None,
                    part: None,
                },
                (None, Some(part)) => By {
                    field: fs.date.clone(),
                    period: None,
                    part: Some(part),
                },
                (None, None) => By {
                    field: fs.date.clone(),
                    period: Some(period),
                    part: None,
                },
            }),
            filters: fs.filters.clone(),
            sign: None,
            within: None,
            split: fs.split.clone().map(|field| Split { field }),
            date: Some(fs.date.clone()),
        }
    }

    /// The period of its series, if it is a series in time.
    pub fn period(&self) -> Option<Period> {
        self.by.as_ref().and_then(|b| b.period)
    }

    /// The date field a range of days applies to: the series' date, else its own.
    pub fn range_field(&self) -> Option<&str> {
        let by_date = self
            .by
            .as_ref()
            .filter(|b| b.period.is_some() || b.part.is_some());
        by_date
            .map(|b| b.field.as_str())
            .or(self.date.as_deref())
            .or(self.within.as_ref().map(|w| w.field.as_str()))
    }
}
