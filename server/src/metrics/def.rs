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
}

impl Agg {
    /// Aggregates that read a number field.
    pub fn needs_field(self) -> bool {
        !matches!(self, Agg::Count | Agg::Streak)
    }
}

#[derive(Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Period {
    Day,
    Week,
    Month,
}

impl Period {
    pub fn name(self) -> &'static str {
        match self {
            Period::Day => "day",
            Period::Week => "week",
            Period::Month => "month",
        }
    }
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ValueSpec {
    pub op: Agg,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
}

/// A series: by period of a date field, or by the options of a choice field.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct By {
    pub field: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub period: Option<Period>,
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
}

/// What a block chooses for the field series.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct FieldSeries {
    /// A number or money field; none counts records.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    /// A date or date-time field, or `created_at`.
    pub date: String,
    pub op: Agg,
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
            by: Some(By {
                field: fs.date.clone(),
                period: Some(period),
            }),
            filters: Vec::new(),
            sign: None,
            within: None,
        }
    }

    /// The period of its series, if it is a series in time.
    pub fn period(&self) -> Option<Period> {
        self.by.as_ref().and_then(|b| b.period)
    }
}
