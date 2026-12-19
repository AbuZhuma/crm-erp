use super::*;

#[test]
fn step_atoms_and_who_gives_them() {
    assert_eq!(
        split_atom("process.requests.approval.approve"),
        Some(("requests.approval", "approve"))
    );
    assert_eq!(
        split_atom("process.requests.approval.*"),
        Some(("requests.approval", "*"))
    );
    assert_eq!(split_atom("process.*"), None);
    assert_eq!(split_atom("records.read"), None);
    assert_eq!(
        granting("process.requests.approval.approve"),
        vec![
            "process.requests.approval.approve",
            "process.requests.approval.*",
            "process.*"
        ]
    );
    assert_eq!(granting("records.read"), vec!["records.read"]);
    assert!(covers("process.*", "process.a.b.c"));
    assert!(covers("process.a.b.*", "process.a.b.c"));
    assert!(!covers("process.a.x.*", "process.a.b.c"));
    assert!(!covers("process.*", "records.read"));
    assert!(covers("records.read", "records.read"));
}

#[test]
fn after_is_read_in_minutes_hours_days() {
    assert_eq!(parse_after("45m"), Ok(45 * 60_000));
    assert_eq!(parse_after("12h"), Ok(12 * 3_600_000));
    assert_eq!(parse_after("30d"), Ok(30 * 86_400_000));
    for bad in ["", "d", "30", "30w", "-1d", "0m", "400d", "1.5d"] {
        assert!(parse_after(bad).is_err(), "{bad}");
    }
}

#[test]
fn what_a_state_lets_edit() {
    let only = Edit::Only(vec!["purpose".into()]);
    assert!(only.allows_field("purpose"));
    assert!(!only.allows_field("amount"));
    assert!(!only.allows_extra());
    assert!(!only.allows_delete());
    assert!(Edit::All.allows_extra() && Edit::All.allows_delete());
    assert!(!Edit::Nothing.allows_field("purpose"));
    assert_eq!(
        serde_json::to_value(&only).unwrap(),
        serde_json::json!(["purpose"])
    );
    assert_eq!(
        serde_json::to_value(Edit::Nothing).unwrap(),
        serde_json::json!(false)
    );
}
