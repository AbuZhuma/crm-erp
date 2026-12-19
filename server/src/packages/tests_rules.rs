//! Rule files: a valid one loads, each mistake is one clear problem.

use super::tests::{schema_with, Fixture};

const STATUS: &str = r#"id = "status"
type = "core.choice"
title = { ru = "Статус", en = "Status" }
options = [
  { id = "open", title = { ru = "Открыт", en = "Open" } },
  { id = "done", title = { ru = "Готово", en = "Done" } },
]"#;

const FLOW: &str = r#"id = "a.flow"
title = { ru = "Ход", en = "Flow" }
requires = ["a.item"]
field = "status"
initial = "open"

[[states]]
id = "open"

[[states]]
id = "done"
final = true

[[transitions]]
id = "finish"
title = { ru = "Закончить", en = "Finish" }
from = ["open"]
to = "done"
"#;

const LOG: &str = r#"id = "a.log"
title = { ru = "Запись", en = "Log" }

[[fields]]
id = "item"
type = "core.ref"
title = { ru = "Предмет", en = "Item" }
target = "a.item"

[[fields]]
id = "note"
type = "core.text"
title = { ru = "Текст", en = "Note" }

[[fields]]
id = "day"
type = "core.date"
title = { ru = "День", en = "Day" }
"#;

const RULE: &str = r#"id = "a.close"
title = { ru = "Закрыть", en = "Close" }

[on]
event = "record.created"
target = "logs"

[[targets]]
key = "logs"
requires = ["a.log"]

[[targets]]
key = "items"
requires = ["a.item"]

[[do]]
transition = { process = "a.flow", id = "finish" }
record = "@record.item"

[[do]]
create = "logs"
fields = { note = "Closed {record.note}", day = "@today", item = "@record.item" }
"#;

fn with_rule(name: &str, rule: &str) -> Fixture {
    let f = Fixture::new(name);
    f.write("a/schemas/item.toml", &schema_with(STATUS));
    f.write("a/schemas/log.toml", LOG);
    f.write("a/processes/flow.toml", FLOW);
    f.write("a/rules/close.toml", rule);
    for w in ["log", "flow", "close"] {
        f.wiki("a", w);
    }
    f
}

#[test]
fn a_valid_rule_loads() {
    assert_eq!(with_rule("rule-ok", RULE).errors(), Vec::<String>::new());
}

#[test]
fn rule_mistakes_are_named() {
    let cases: &[(&str, &str, &str, &str)] = &[
        ("event", "record.created", "record.moved", "is not one of"),
        (
            "on-target",
            "target = \"logs\"",
            "target = \"nope\"",
            "on.target: no target `nope`",
        ),
        (
            "process",
            "process = \"a.flow\"",
            "process = \"a.nope\"",
            "unknown process `a.nope`",
        ),
        (
            "step",
            "id = \"finish\"",
            "id = \"nope\"",
            "has no step `nope`",
        ),
        (
            "not-ref",
            "record = \"@record.item\"",
            "record = \"@record.note\"",
            "not a reference field",
        ),
        (
            "create-field",
            "note = \"Closed",
            "nope = \"Closed",
            "unknown field `nope`",
        ),
        (
            "now",
            "day = \"@today\"",
            "day = \"@now\"",
            "@now is for a date and time",
        ),
        (
            "text-field",
            "{record.note}",
            "{record.nope}",
            "the record has no field `nope`",
        ),
        (
            "types",
            "item = \"@record.item\"",
            "item = \"@record.note\"",
            "the types differ",
        ),
        (
            "unknown-key",
            "record = \"@record.item\"",
            "record = \"@record.item\"\nwhat = 1",
            "unknown key `what`",
        ),
        (
            "changed",
            "target = \"logs\"",
            "target = \"logs\"\nchanged = [\"note\"]",
            "on.changed is for record.updated only",
        ),
        (
            "comment",
            "record = \"@record.item\"",
            "record = \"@record.item\"\ncomment = \"x\"",
            "takes no comment",
        ),
        (
            "both",
            "[on]",
            "schedule = { every = \"day\", at = \"09:00\" }\n\n[on]",
            "either [on] or schedule",
        ),
        (
            "target-requires",
            "requires = [\"a.log\"]",
            "requires = [\"a.nope\"]",
            "target `logs`: requires unknown `a.nope`",
        ),
        (
            "where",
            "target = \"logs\"",
            "target = \"logs\"\nwhere = [{ field = \"nope\", op = \"eq\", value = \"x\" }]",
            "on.where",
        ),
    ];
    for (name, from, to, needle) in cases {
        assert!(RULE.contains(from), "{name}");
        let errors = with_rule(&format!("rule-{name}"), &RULE.replacen(from, to, 1)).errors();
        assert!(
            errors.iter().any(|e| e.contains(needle)),
            "{name}: expected {needle:?}, got {errors:#?}"
        );
    }
}

#[test]
fn a_scheduled_rule_has_no_record() {
    let daily = r#"id = "a.close"
title = { ru = "Каждый день", en = "Daily" }
schedule = { every = "weekday", at = "09:00" }

[[targets]]
key = "logs"
requires = ["a.log"]

[[do]]
create = "logs"
fields = { note = "Day {today}", day = "@today" }
"#;
    assert_eq!(
        with_rule("rule-daily", daily).errors(),
        Vec::<String>::new()
    );
    let errors = with_rule(
        "rule-daily-record",
        &daily.replace("Day {today}", "{record.note}"),
    )
    .errors();
    assert!(
        errors
            .iter()
            .any(|e| e.contains("a scheduled rule has no record")),
        "{errors:#?}"
    );
    let errors = with_rule("rule-daily-bad", &daily.replace("09:00", "9am")).errors();
    assert!(
        errors.iter().any(|e| e.contains("schedule: at")),
        "{errors:#?}"
    );
}

#[test]
fn templates_bind_every_target() {
    let f = with_rule("rule-template", RULE);
    let template = |targets: &str| {
        format!(
            r#"id = "a.set"
title = {{ ru = "Набор", en = "Set" }}

[[collections]]
key = "items"
schema = "a.item"
name = {{ ru = "Предметы", en = "Items" }}
processes = ["a.flow"]

[[collections]]
key = "logs"
schema = "a.log"
name = {{ ru = "Записи", en = "Logs" }}

[[rules]]
rule = "a.close"
targets = {{ {targets} }}
"#
        )
    };
    f.write(
        "a/templates/set.toml",
        &template("logs = \"logs\", items = \"items\""),
    );
    f.wiki("a", "set");
    assert_eq!(f.errors(), Vec::<String>::new());
    f.write("a/templates/set.toml", &template("logs = \"logs\""));
    f.expect("target `items` is not bound");
    f.write(
        "a/templates/set.toml",
        &template("logs = \"items\", items = \"items\""),
    );
    f.expect("target `logs` needs `a.log`");
}
