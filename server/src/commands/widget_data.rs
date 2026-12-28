//! What a widget block on a page shows (docs/023, 027): each of its metrics counted over
//! the table its target is bound to, or why the member may not see that one; its goal
//! lines with the block's own values and the goals of its metrics; two series as one when
//! the widget is a ratio. The page's range of days applies unless the block has its own.

use rusqlite::Connection;
use serde_json::{json, Value as Json};

use super::access::{self, Access, Need};
use super::block_defs::Shown;
use super::goals;
use super::metrics::{ask_param, count, or_reason, tz_of, Ask};
use super::widget_blocks::parse_day;
use super::{Caller, Env};
use crate::db::pages;
use crate::error::ApiError;
use crate::metrics::def::{MetricDef, Period, FIELD_SERIES};
use crate::metrics::widget::{Ratio, WidgetBlock, WidgetDef, FLASHCARDS};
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

/// A block's metric and its answer (`result`, `goal`) or why it is not shown (`error`).
pub struct Item {
    pub def: Option<MetricDef>,
    pub json: Json,
}

/// A widget block of a page the member sees, and its widget.
pub fn find(
    conn: &Connection,
    env: &Env,
    a: &Access,
    page_id: &str,
    n: usize,
) -> Result<(pages::Page, WidgetBlock, Shown), ApiError> {
    let page = pages::get(conn, &a.ws.id, page_id)?
        .filter(|p| a.sees_section(&p.section_id))
        .ok_or_else(|| ApiError::not_found("page"))?;
    let Some(PageBlock::Widget(b)) = page.blocks.get(n).cloned() else {
        return Err(ApiError::not_found("block"));
    };
    let w = Shown::of(&env.reg, &b).ok_or_else(|| ApiError::not_found("widget"))?;
    Ok((page, b, w))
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
    let (_, b, w) = find(conn, env, &a, page_id, n)?;
    if w.def.kind == FLASHCARDS {
        return super::flashcards::queue(conn, env, caller, &a, &b);
    }
    let series: Vec<Json> = items(conn, env, caller, &a, &b, &w, params)?
        .into_iter()
        .map(|i| i.json)
        .collect();
    let id = b.widget.as_deref().unwrap_or(&w.def.id);
    Ok(json!({ "widget": id, "series": series, "lines": lines(&b, &w.def) }))
}

/// The goal lines of a block: its own values, else the widget's.
pub fn lines(b: &WidgetBlock, w: &WidgetDef) -> Vec<Json> {
    w.lines
        .iter()
        .enumerate()
        .map(|(i, l)| json!({ "value": b.lines.get(i).unwrap_or(&l.value), "title": l.title }))
        .collect()
}

/// Every metric of a block counted, with the goals of its metrics; one item when the
/// widget is a ratio.
pub fn items(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    a: &Access,
    b: &WidgetBlock,
    shown: &Shown,
    params: &[(String, String)],
) -> Result<Vec<Item>, ApiError> {
    let w = &shown.def;
    let ask = ask_of(b, w, params)?;
    let tz = tz_of(caller);
    let metric_ids: Vec<&str> = w.series.iter().map(|s| s.metric.as_str()).collect();
    let goals = goals::of_metrics(conn, env, caller, &a.ws.id, &metric_ids)?;
    let mut out = Vec::new();
    for s in &w.series {
        let coll = b.targets.get(&s.target).cloned().unwrap_or_default();
        let def = if s.metric == FIELD_SERIES {
            let Some(fs) = &b.field else {
                out.push(Item {
                    def: None,
                    json: json!({ "metric": s.metric, "target": s.target, "error": "invalid_block" }),
                });
                continue;
            };
            MetricDef::field_series(fs, ask.period.unwrap_or(Period::Day))
        } else {
            match shown.metric(&env.reg, &s.metric) {
                Some(m) => m,
                None => continue,
            }
        };
        let mut item = or_reason(count(conn, env, a, tz, &coll, &def, &ask))?;
        if let (Some(goal), Some(result)) = (goals.get(&s.metric), item.get("result")) {
            if let Some(v) = goals::for_counted(goal, result, def.value.op) {
                item["goal"] = json!(v);
            }
        }
        item["metric"] = json!(s.metric);
        item["target"] = json!(s.target);
        item["collection"] = json!(coll);
        out.push(Item {
            def: Some(def),
            json: item,
        });
    }
    if let Some(r) = w.ratio {
        let jsons: Vec<Json> = out.iter().map(|i| i.json.clone()).collect();
        let def = out.into_iter().next().and_then(|i| i.def);
        out = vec![Item {
            def,
            json: ratio_of(&jsons, r),
        }];
    }
    Ok(out)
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
