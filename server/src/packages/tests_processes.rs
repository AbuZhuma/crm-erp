//! Process files: a valid one loads, each mistake is one clear problem.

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
edit = false
final = true

[[transitions]]
id = "finish"
title = { ru = "Закончить", en = "Finish" }
from = ["open"]
to = "done"
needs = ["name"]
"#;

fn with_flow(name: &str, flow: &str) -> Fixture {
    let f = Fixture::new(name);
    f.write("a/schemas/item.toml", &schema_with(STATUS));
    f.write("a/processes/flow.toml", flow);
    f.wiki("a", "flow");
    f
}

#[test]
fn a_valid_process_loads() {
    let f = with_flow("process-ok", FLOW);
    assert_eq!(f.errors(), Vec::<String>::new());
}

#[test]
fn process_mistakes_are_named() {
    let cases: &[(&str, &str, &str)] = &[
        ("field", r#"field = "status""#, r#"field = "name""#),
        ("unknown-field", r#"field = "status""#, r#"field = "nope""#),
        ("initial", r#"initial = "open""#, r#"initial = "nope""#),
        ("to", r#"to = "done""#, r#"to = "nope""#),
        ("self", r#"to = "done""#, r#"to = "open""#),
        ("needs", r#"needs = ["name"]"#, r#"needs = ["status"]"#),
        ("comment", r#"needs = ["name"]"#, r#"comment = "maybe""#),
        ("set", r#"needs = ["name"]"#, r#"set = { name = "@today" }"#),
        ("after", r#"needs = ["name"]"#, r#"after = "3w""#),
        ("final", "final = true\n", ""),
        ("edit", "edit = false\n", "edit = [\"nope\"]\n"),
    ];
    let expected = [
        "must be a choice field",
        "unknown field `nope`",
        "initial `nope` is not a state",
        "unknown state `nope`",
        "goes from `open` to itself",
        "holds the state",
        "write none, optional or required",
        "`@today` is not known here",
        "after `3w`",
        "has no step out",
        "unknown field `nope`",
    ];
    for ((name, from, to), needle) in cases.iter().zip(expected) {
        assert!(FLOW.contains(from), "{name}");
        let f = with_flow(&format!("process-{name}"), &FLOW.replacen(from, to, 1));
        let errors = f.errors();
        assert!(
            errors.iter().any(|e| e.contains(needle)),
            "{name}: expected {needle:?}, got {errors:#?}"
        );
    }
}

#[test]
fn states_are_the_options_and_all_reachable() {
    let extra = FLOW.replace(
        "[[transitions]]",
        "[[states]]\nid = \"lost\"\nfinal = true\n\n[[transitions]]",
    );
    let errors = with_flow("process-options", &extra).errors();
    assert!(
        errors
            .iter()
            .any(|e| e.contains("states must be the options of `status`")),
        "{errors:#?}"
    );
    let f = Fixture::new("process-reach");
    f.write(
        "a/schemas/item.toml",
        &schema_with(&STATUS.replace(
            "  { id = \"done\"",
            "  { id = \"lost\", title = { ru = \"П\", en = \"L\" } },\n  { id = \"done\"",
        )),
    );
    f.write("a/processes/flow.toml", &extra);
    f.wiki("a", "flow");
    f.expect("state `lost` cannot be reached");
}

#[test]
fn timed_steps_leave_one_state_without_a_comment() {
    let two = FLOW
        .replace("from = [\"open\"]", "from = [\"open\", \"done\"]")
        .replace("needs = [\"name\"]", "after = \"1d\"");
    let errors = with_flow("process-timed", &two).errors();
    assert!(
        errors.iter().any(|e| e.contains("leaves one state")),
        "{errors:#?}"
    );
    let commented = FLOW.replace(
        "needs = [\"name\"]",
        "after = \"1d\"\ncomment = \"required\"",
    );
    with_flow("process-timed-comment", &commented).expect("no comment");
}

#[test]
fn roles_name_steps_of_known_processes() {
    let f = with_flow("process-role", FLOW);
    let role = |p: &str| {
        format!("id = \"a.boss\"\ntitle = {{ ru = \"Б\", en = \"B\" }}\npermissions = [\"{p}\"]\n")
    };
    f.write("a/roles/boss.toml", &role("process.a.flow.finish"));
    f.wiki("a", "boss");
    assert_eq!(f.errors(), Vec::<String>::new());
    for ok in ["process.a.flow.*", "process.*"] {
        f.write("a/roles/boss.toml", &role(ok));
        assert_eq!(f.errors(), Vec::<String>::new(), "{ok}");
    }
    f.write("a/roles/boss.toml", &role("process.a.flow.nope"));
    f.expect("unknown permission `process.a.flow.nope`");
}
