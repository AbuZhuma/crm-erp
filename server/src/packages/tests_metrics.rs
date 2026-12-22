//! Metrics and widgets in package files: each test breaks one thing.

use super::tests::{schema_with, Fixture};

const FIELDS: &str = r#"id = "price"
type = "core.money"
title = { ru = "Цена", en = "Price" }

[[fields]]
id = "day"
type = "core.date"
title = { ru = "День", en = "Day" }

[[fields]]
id = "kind"
type = "core.choice"
title = { ru = "Вид", en = "Kind" }
options = [{ id = "in", title = { ru = "Приход", en = "In" } }, { id = "out", title = { ru = "Расход", en = "Out" } }]"#;

const METRIC: &str = r#"id = "a.total"
title = { ru = "Итог", en = "Total" }
requires = ["a.item"]
value = { op = "sum", field = "price" }
by = { field = "day", period = "month" }
sign = { field = "kind", minus = ["out"] }
"#;

const WIDGET: &str = r#"id = "a.chart"
kind = "core.chart"
title = { ru = "График", en = "Chart" }

[[targets]]
key = "items"
requires = ["a.item"]

[[series]]
metric = "a.total"
target = "items"

[[lines]]
value = "100.5"
title = { ru = "Цель", en = "Goal" }
"#;

fn fixture(name: &str) -> Fixture {
    let f = Fixture::new(name);
    f.write("a/schemas/item.toml", &schema_with(FIELDS));
    f.write("a/metrics/total.toml", METRIC);
    f.wiki("a", "total");
    f.write("a/widgets/chart.toml", WIDGET);
    f.wiki("a", "chart");
    f
}

#[test]
fn a_metric_and_a_widget_load() {
    assert_eq!(fixture("metric-ok").errors(), Vec::<String>::new());
}

#[test]
fn a_metric_reads_fields_that_fit() {
    let cases = [
        (
            r#"value = { op = "sum", field = "price" }"#,
            r#"value = { op = "sum", field = "day" }"#,
            "not a number",
        ),
        (
            r#"value = { op = "sum", field = "price" }"#,
            r#"value = { op = "sum" }"#,
            "needs a field",
        ),
        (
            r#"value = { op = "sum", field = "price" }
by = { field = "day", period = "month" }
sign = { field = "kind", minus = ["out"] }"#,
            r#"value = { op = "count", field = "price" }"#,
            "take no field",
        ),
        (
            r#"by = { field = "day", period = "month" }"#,
            r#"by = { field = "day" }"#,
            "add a period",
        ),
        (
            r#"by = { field = "day", period = "month" }"#,
            r#"by = { field = "price" }"#,
            "not a date, choice or reference field",
        ),
        (
            r#"minus = ["out"]"#,
            r#"minus = ["gone"]"#,
            "no option `gone`",
        ),
    ];
    for (from, to, needle) in cases {
        let f = fixture(&format!("metric-{}", needle.len()));
        f.write("a/metrics/total.toml", &METRIC.replace(from, to));
        f.expect(needle);
    }
}

#[test]
fn a_widget_is_checked_by_its_kind() {
    let cases = [
        (
            r#"kind = "core.chart""#,
            r#"kind = "core.pie""#,
            "unknown kind",
        ),
        (
            r#"kind = "core.chart""#,
            r#"kind = "core.number""#,
            "on charts only",
        ),
        (
            r#"metric = "a.total""#,
            r#"metric = "a.gone""#,
            "unknown metric",
        ),
        (
            r#"target = "items""#,
            r#"target = "other""#,
            "no target `other`",
        ),
        (r#"value = "100.5""#, r#"value = "lots""#, "not a number"),
    ];
    for (from, to, needle) in cases {
        let f = fixture(&format!("widget-{}", needle.len()));
        f.write("a/widgets/chart.toml", &WIDGET.replace(from, to));
        f.expect(needle);
    }
}

#[test]
fn a_countdown_needs_a_date_and_any_table_fits_the_field_chart() {
    let f = fixture("countdown");
    let countdown = r#"id = "a.soon"
kind = "core.countdown"
title = { ru = "Скоро", en = "Soon" }

[[targets]]
key = "items"
requires = ["a.item"]

[source]
target = "items"
date = "name"
"#;
    f.write("a/widgets/soon.toml", countdown);
    f.wiki("a", "soon");
    f.expect("needs `date`, a date field");
    f.write(
        "a/widgets/soon.toml",
        &countdown.replace(r#"date = "name""#, r#"date = "day""#),
    );
    f.write("a/widgets/field.toml", "id = \"a.field\"\nkind = \"core.chart\"\ntitle = { ru = \"Поле\", en = \"Field\" }\n\n[[targets]]\nkey = \"t\"\nrequires = [\"*\"]\n\n[[series]]\nmetric = \"core.field_series\"\ntarget = \"t\"\n");
    f.wiki("a", "field");
    assert_eq!(f.errors(), Vec::<String>::new());
}
