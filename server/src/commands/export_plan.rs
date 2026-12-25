//! Plan and fact of duties as a table (docs/027): by direction, the total, the missed
//! and what is left for today, over the page's range as the block shows it.

use std::collections::HashMap;

use rusqlite::Connection;

use super::access::Access;
use super::export_labels::Fields;
use super::export_table::{Cell, Table};
use super::today_plan;
use super::{Caller, Env};
use crate::error::ApiError;
use crate::i18n::Strings;

/// Days the plan of duties is counted over at most, as on the screen.
const PLAN_DAYS: u64 = 400;

/// Plan and fact of duties by direction over the page's range, at most 400 days up to its
/// end; without one, this week.
#[allow(clippy::too_many_arguments)]
pub fn plan_table(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    a: &Access,
    params: &[(String, String)],
    title: String,
    s: &Strings,
    lang: &str,
) -> Result<Table, ApiError> {
    let day = |k: &str| {
        params
            .iter()
            .find(|(n, _)| n == k)
            .and_then(|(_, v)| super::widget_blocks::parse_day(v))
    };
    let all = params.iter().any(|(k, v)| k == "range" && v == "all");
    let mut asked = Vec::new();
    if let (Some(to), false) = (day("to"), all) {
        let earliest = to - chrono::Days::new(PLAN_DAYS - 1);
        let from = day("from").filter(|f| *f > earliest).unwrap_or(earliest);
        asked.push(("from".to_string(), from.to_string()));
        asked.push(("to".to_string(), to.to_string()));
    }
    let p = today_plan::plan(conn, env, caller, &a.ws.id, &asked)?;
    let mut tables: HashMap<String, Fields> = HashMap::new();
    let mut by_title = None;
    let mut rows = Vec::new();
    for g in &p.groups {
        if !tables.contains_key(&g.collection) {
            let f = Fields::load(conn, env, &a.ws.id, &g.collection)?;
            tables.insert(g.collection.clone(), f);
        }
        let fields = &tables[&g.collection];
        by_title.get_or_insert_with(|| fields.title(&p.by, lang));
        let name = match &g.key {
            Some(k) => fields.options(&p.by, lang).remove(k).unwrap_or(k.clone()),
            None => s.export_no_group.to_string(),
        };
        rows.push(plan_row(name, g.count.planned, g.count.done));
    }
    rows.push(plan_row(
        s.export_total.into(),
        p.total.planned,
        p.total.done,
    ));
    let pair = |name: &str, n: u32| vec![Cell::Text(name.into()), Cell::Number(n.to_string())];
    rows.push(pair(s.export_missed, p.missed_count));
    rows.push(pair(s.export_pending, p.pending));
    let head = vec![
        by_title.unwrap_or_else(|| p.by.clone()),
        s.export_planned.into(),
        s.export_done.into(),
        s.export_done_pct.into(),
    ];
    Ok(Table {
        title,
        range: Some((p.from.clone(), p.to.clone())),
        head,
        rows,
        notes: Vec::new(),
    })
}

fn plan_row(name: String, planned: u32, done: u32) -> Vec<Cell> {
    // Tenths of a percent, rounded half up.
    let pct = (planned > 0).then(|| {
        let tenths = (u64::from(done) * 2000 + u64::from(planned)) / (2 * u64::from(planned));
        format!("{}.{}", tenths / 10, tenths % 10)
    });
    vec![
        Cell::Text(name),
        Cell::Number(planned.to_string()),
        Cell::Number(done.to_string()),
        pct.map_or(Cell::Empty, Cell::Number),
    ]
}

#[cfg(test)]
mod tests {
    use super::plan_row;
    use super::Cell;

    #[test]
    fn percent_of_plan_in_tenths() {
        let pct = |p, d| match &plan_row(String::new(), p, d)[3] {
            Cell::Number(n) => n.clone(),
            _ => "-".into(),
        };
        assert_eq!(pct(3, 1), "33.3");
        assert_eq!(pct(3, 2), "66.7");
        assert_eq!(pct(8, 1), "12.5");
        assert_eq!(pct(2, 2), "100.0");
        assert_eq!(pct(0, 0), "-");
    }
}
