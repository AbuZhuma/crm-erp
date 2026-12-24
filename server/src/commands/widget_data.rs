//! What a widget block on a page shows (docs/023, 027): each of its metrics counted over
//! the table its target is bound to, or why the member may not see that one; its goal
//! lines with the block's own values and the goals of its metrics; two series as one when
//! the widget is a ratio. The page's range of days applies unless the block has its own.

use rusqlite::Connection;
use serde_json::{json, Value as Json};

use super::access::{self, Need};
use super::goals;
use super::metrics::{ask_param, count, or_reason, tz_of, Ask};
use super::widget_blocks::parse_day;
use super::{Caller, Env};
use crate::db::pages;
use crate::error::ApiError;
use crate::metrics::def::{MetricDef, Period, FIELD_SERIES};
use crate::metrics::widget::{Ratio, WidgetBlock, WidgetDef};
use crate::views::PageBlock;

/// The question of a block: its own period and range, else the page's.
fn ask_of(b: &WidgetBlock, w: &WidgetDef, params: &[(String, String)]) -> Result<Ask, ApiError> {
    let mut page = Ask::default();
    for (k, v) in params {
        if !ask_param(&mut page, k, v)? || k == "compare" || k == "transform" {
            return Err(
                ApiError::bad_request("unknown_parameter", "unknown query parameter").field(k),
            );
        }
    }
    let mut ask = if b.pinned() {
        Ask {
            from: b.from.as_deref().and_then(parse_day),
            to: b.to.as_deref().and_then(parse_day),
            ..Ask::default()
        }
    } else {
        page.clone()
    };
    ask.period = b.period.or(page.period);
    ask.compare = w.kind == "core.number";
    ask.transform = b.transform.or(w.transform);
    Ok(ask)
}

/// `GET /pages/{id}/blocks/{n}/data?from&to&period&range=all`.
pub fn block(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws: &str,
    page_id: &str,
    n: usize,
    params: &[(String, String)],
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
    let ask = ask_of(b, w, params)?;
    let tz = tz_of(caller);
    let metric_ids: Vec<&str> = w.series.iter().map(|s| s.metric.as_str()).collect();
    let goals = goals::of_metrics(conn, env, caller, ws, &metric_ids)?;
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
            own = MetricDef::field_series(fs, ask.period.unwrap_or(Period::Day));
            &own
        } else {
            match env.reg.metrics.get(&s.metric) {
                Some(m) => m,
                None => continue,
            }
        };
        let mut item = or_reason(count(conn, env, &a, tz, &coll, def, &ask))?;
        if let (Some(goal), Some(result)) = (goals.get(&s.metric), item.get("result")) {
            if let Some(v) = goals::for_counted(goal, result, def.value.op) {
                item["goal"] = json!(v);
            }
        }
        item["metric"] = json!(s.metric);
        item["target"] = json!(s.target);
        item["collection"] = json!(coll);
        series.push(item);
    }
    if let Some(r) = w.ratio {
        series = vec![ratio_of(&series, r)];
    }
    let lines: Vec<Json> = w
        .lines
        .iter()
        .enumerate()
        .map(|(i, l)| json!({ "value": b.lines.get(i).unwrap_or(&l.value), "title": l.title }))
        .collect();
    Ok(json!({ "widget": w.id, "series": series, "lines": lines }))
}

/// The first series divided by the second, point by point; an error of either is its.
fn ratio_of(items: &[Json], r: Ratio) -> Json {
    let (Some(a), Some(b)) = (items.first(), items.get(1)) else {
        return json!({ "metric": "ratio", "error": "invalid_block" });
    };
    for item in [a, b] {
        if item.get("error").is_some() {
            return item.clone();
        }
    }
    let (ra, rb) = (&a["result"], &b["result"]);
    let scale_of = |c: &Json| u32::try_from(c["scale"].as_u64().unwrap_or(0)).unwrap_or(0);
    let (sa, sb) = (scale_of(ra), scale_of(rb));
    let (out_scale, factor) = match r {
        Ratio::Percent => (1, 1000),
        Ratio::Per => (2, 100),
    };
    let first = |c: &Json| {
        c["series"][0]["points"]
            .as_array()
            .cloned()
            .unwrap_or_default()
    };
    let (pa, pb) = (first(ra), first(rb));
    let points: Vec<Json> = pa
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let num = |p: &Json, s| {
                p["v"]
                    .as_str()
                    .and_then(|v| crate::fields::parse_decimal(v, s).ok())
            };
            let v = match (num(p, sa), pb.get(i).and_then(|q| num(q, sb))) {
                (Some(x), Some(y)) if y != 0 => {
                    let n = i128::from(x) * 10i128.pow(sb) * factor;
                    let d = i128::from(y) * 10i128.pow(sa);
                    let half = d.abs() / 2;
                    let q = (n + if (n < 0) == (d < 0) { half } else { -half }) / d;
                    i64::try_from(q)
                        .ok()
                        .map(|q| crate::fields::format_decimal(q, out_scale))
                }
                _ => None,
            };
            json!({ "x": p["x"], "v": v })
        })
        .collect();
    let mut result = ra.clone();
    result["metric"] = json!("ratio");
    result["unit"] = json!(match r {
        Ratio::Percent => "percent",
        Ratio::Per => "number",
    });
    result["scale"] = json!(out_scale);
    result["series"] = json!([{ "points": points }]);
    if let Some(o) = result.as_object_mut() {
        o.remove("previous");
    }
    json!({ "metric": a["metric"], "target": a["target"], "collection": a["collection"], "result": result })
}
