//! Metrics and widgets (docs/023). A metric is one number or one series counted on the
//! server by one SQL query over a collection; a widget shows metrics or records on a
//! section page. Package files are read by `packages/metrics.rs` and `widgets.rs`,
//! metrics are counted by `commands/metrics.rs` with SQL from `db/metrics.rs`.

pub mod buckets;
pub mod cache;
pub mod def;
pub mod fields;
pub mod result;
pub mod transform;
pub mod widget;
pub mod widget_check;

/// A target every schema fits: the general field chart works on any table.
pub const ANY: &str = "*";
