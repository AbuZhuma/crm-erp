//! What a widget block on a page shows (docs/023): each of its metrics counted over the
//! table its target is bound to, or why the member may not see that one, and its goal
//! lines with the block's own values.

use rusqlite::Connection;
use serde_json::{json, Value as Json};

use super::access::{self, Need};
use super::metrics::{count, or_reason, tz_of, Ask};
use super::widget_blocks::parse_day;
use super::{Caller, Env};
use crate::db::pages;
use crate::error::ApiError;
use crate::metrics::def::{MetricDef, Period, FIELD_SERIES};
use crate::views::PageBlock;

pub fn block(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    page_id: &str,
    n: usize,
) -> Result<Json, ApiError> {
    let a = access::workspace(conn, env, caller, ws, Need::Read)?;
    let page = pages::get(conn, ws, page_id)?
        .filter(|p| a.sees_section(&p.section_id))
        .ok_or_else(|| ApiError::not_found("page"))?;
    let Some(PageBlock::Widget(b)) = page.blocks.get(n) else {
        return Err(ApiError::not_found("block"));
    };
    let w = env
        .reg
        .widgets
        .get(&b.widget)
        .ok_or_else(|| ApiError::not_found("widget"))?;
    let ask = Ask {
        period: b.period,
        from: b.from.as_deref().and_then(parse_day),
        to: b.to.as_deref().and_then(parse_day),
    };
    let tz = tz_of(caller);
    let mut series = Vec::new();
    for s in &w.series {
        let coll = b.targets.get(&s.target).cloned().unwrap_or_default();
        let own;
        let def = if s.metric == FIELD_SERIES {
            let Some(fs) = &b.field else {
                series.push(
                    json!({ "metric": s.metric, "target": s.target, "error": "invalid_block" }),
                );
                continue;
            };
            own = MetricDef::field_series(fs, b.period.unwrap_or(Period::Day));
            &own
        } else {
            match env.reg.metrics.get(&s.metric) {
                Some(m) => m,
                None => continue,
            }
        };
        let mut item = or_reason(count(conn, env, &a, tz, &coll, def, &ask))?;
        item["metric"] = json!(s.metric);
        item["target"] = json!(s.target);
        item["collection"] = json!(coll);
        series.push(item);
    }
    let lines: Vec<Json> = w
        .lines
        .iter()
        .enumerate()
        .map(|(i, l)| json!({ "value": b.lines.get(i).unwrap_or(&l.value), "title": l.title }))
        .collect();
    Ok(json!({ "widget": w.id, "series": series, "lines": lines }))
}
