use super::number::{format_decimal, parse_decimal};
use super::*;
use serde_json::json;

fn field(type_id: &str, options: Json) -> Field {
    let mut map = options.as_object().cloned().unwrap_or_default();
    map.insert("id".into(), json!("f"));
    map.insert("type".into(), json!(type_id));
    map.insert("title".into(), json!({"ru": "Поле", "en": "Field"}));
    Field::new(FieldDef::from_json(map, true).expect("def")).expect("field")
}

fn def_error(type_id: &str, options: Json) -> String {
    let mut map = options.as_object().cloned().unwrap_or_default();
    map.insert("id".into(), json!("f"));
    map.insert("type".into(), json!(type_id));
    map.insert("title".into(), json!("F"));
    FieldDef::from_json(map, true).expect_err("must fail")
}

/// Write then read: the stored form of a value.
fn round(f: &Field, v: Json) -> Result<Json, String> {
    f.canonical(&v).map_err(|e| e.code.to_string())
}

#[test]
fn decimals_never_round() {
    assert_eq!(parse_decimal("12.5", 2), Ok(1250));
    assert_eq!(parse_decimal("-0.01", 2), Ok(-1));
    assert_eq!(parse_decimal("7", 0), Ok(7));
    assert!(
        parse_decimal("1.234", 2).is_err(),
        "more digits than the scale"
    );
    for bad in ["", "-", ".5", "5.", "1e3", "+1", "1,5", " 1", "1.2.3", "٣"] {
        assert!(parse_decimal(bad, 2).is_err(), "{bad:?}");
    }
    assert!(
        parse_decimal("92233720368547758.08", 2).is_err(),
        "overflow"
    );
    assert_eq!(parse_decimal("92233720368547758.07", 2), Ok(i64::MAX));
    assert_eq!(format_decimal(-1250, 2), "-12.50");
    assert_eq!(format_decimal(-5, 2), "-0.05");
    assert_eq!(format_decimal(i64::MIN, 2), "-92233720368547758.08");
}

#[test]
fn text_checks_length_lines_and_pattern() {
    let f = field("core.text", json!({"max_len": 3, "min_len": 2}));
    assert_eq!(
        round(&f, json!("абв")),
        Ok(json!("абв")),
        "characters, not bytes"
    );
    assert_eq!(round(&f, json!("абвг")), Err("too_long".into()));
    assert_eq!(round(&f, json!("a")), Err("too_short".into()));
    assert_eq!(round(&f, json!("a\nb")), Err("invalid_value".into()));
    assert_eq!(round(&f, json!(5)), Err("invalid_value".into()));
    assert_eq!(round(&f, json!("")), Ok(Json::Null), "empty is no value");
    let p = field("core.text", json!({"pattern": "[A-Z]{2}"}));
    assert!(round(&p, json!("AB")).is_ok());
    assert_eq!(
        round(&p, json!("ABC")),
        Err("pattern".into()),
        "whole value must match"
    );
    let long = field("core.long_text", json!({}));
    assert!(round(&long, json!("a\nb")).is_ok());
}

#[test]
fn numbers() {
    let i = field("core.integer", json!({"min": 0, "max": 10}));
    assert_eq!(round(&i, json!(10)), Ok(json!(10)));
    assert_eq!(round(&i, json!(11)), Err("too_large".into()));
    assert_eq!(round(&i, json!(-1)), Err("too_small".into()));
    assert_eq!(round(&i, json!(1.5)), Err("invalid_value".into()));
    assert_eq!(round(&i, json!("1")), Err("invalid_value".into()));
    let d = field(
        "core.decimal",
        json!({"scale": 2, "min": "0", "max": "100.00"}),
    );
    assert_eq!(round(&d, json!("12.5")), Ok(json!("12.50")));
    assert_eq!(round(&d, json!(3)), Ok(json!("3.00")));
    assert_eq!(
        round(&d, json!(1.5)),
        Err("invalid_value".into()),
        "no floats"
    );
    assert_eq!(round(&d, json!("100.01")), Err("too_large".into()));
    let s = field("core.duration", json!({}));
    assert_eq!(round(&s, json!(-1)), Err("too_small".into()));
}

#[test]
fn money() {
    let m = field("core.money", json!({"currencies": ["KGS", "USD"]}));
    assert_eq!(
        round(&m, json!({"amount": "10.5", "currency": "USD"})),
        Ok(json!({"amount": "10.50", "currency": "USD"}))
    );
    assert_eq!(
        round(&m, json!({"amount": "1", "currency": "EUR"})),
        Err("currency".into())
    );
    assert_eq!(
        round(&m, json!({"amount": "1"})),
        Err("invalid_value".into())
    );
    assert_eq!(
        round(&m, json!({"amount": "1", "currency": "KGS", "x": 1})),
        Err("invalid_value".into())
    );
    let one = field("core.money", json!({"currencies": ["KGS"]}));
    assert_eq!(
        round(&one, json!({"amount": "1"})),
        Ok(json!({"amount": "1.00", "currency": "KGS"}))
    );
    let any = field("core.money", json!({}));
    assert_eq!(
        round(&any, json!({"amount": "1", "currency": "ABC"})),
        Err("currency".into())
    );
    assert!(def_error("core.money", json!({"currencies": ["XYZ"]})).contains("ISO 4217"));
}

#[test]
fn dates() {
    let d = field("core.date", json!({"min": "2020-01-01"}));
    assert_eq!(round(&d, json!("2026-02-28")), Ok(json!("2026-02-28")));
    assert_eq!(round(&d, json!("2026-02-30")), Err("invalid_value".into()));
    assert_eq!(round(&d, json!("2026-2-3")), Err("invalid_value".into()));
    assert_eq!(round(&d, json!("2019-12-31")), Err("too_small".into()));
    let t = field("core.datetime", json!({}));
    assert_eq!(
        round(&t, json!("2026-12-17T12:00:00+06:00")),
        Ok(json!("2026-12-17T06:00:00.000Z"))
    );
    assert_eq!(
        round(&t, json!("2026-12-17 12:00")),
        Err("invalid_value".into())
    );
}

#[test]
fn choice_bool_and_ref() {
    let c = field(
        "core.choice",
        json!({"options": [{"id": "low", "title": "Low"}, {"id": "high", "title": "High"}]}),
    );
    assert_eq!(round(&c, json!("low")), Ok(json!("low")));
    assert_eq!(round(&c, json!("mid")), Err("unknown_option".into()));
    assert!(c.ty.filter("mid").is_err());
    assert!(def_error("core.choice", json!({"options": []})).contains("empty"));
    assert!(def_error(
        "core.choice",
        json!({"options": [{"id": "a", "title": "A"}, {"id": "a", "title": "B"}]})
    )
    .contains("twice"));
    let b = field("core.bool", json!({}));
    assert_eq!(round(&b, json!(false)), Ok(json!(false)));
    assert_eq!(round(&b, json!(0)), Err("invalid_value".into()));
    let r = field("core.ref", json!({"target": "notes.note"}));
    let id = uuid::Uuid::now_v7().to_string();
    assert_eq!(round(&r, json!(id)), Ok(json!(id)));
    assert_eq!(
        round(&r, json!(id.to_uppercase())),
        Err("invalid_value".into())
    );
    assert_eq!(r.ty.target(), Some("notes.note"));
}

#[test]
fn definitions_are_strict() {
    assert!(def_error("core.text", json!({"scale": 2})).contains("does not apply"));
    assert!(def_error("core.text", json!({"colour": "red"})).contains("unknown field"));
    assert!(def_error("core.nope", json!({})).contains("unknown field type"));
    assert!(def_error("core.ref", json!({})).contains("target"));
    let mut map = serde_json::Map::new();
    map.insert("id".into(), json!("created_at"));
    map.insert("type".into(), json!("core.text"));
    map.insert("title".into(), json!("x"));
    assert!(FieldDef::from_json(map, true)
        .unwrap_err()
        .contains("reserved"));
    for bad in ["Title", "1a", "a__b", "a_", "", "a-b"] {
        assert!(!def::name_ok(bad), "{bad}");
    }
}

#[test]
fn every_type_describes_itself() {
    let opts = |t: &str| match t {
        "core.choice" | "core.multi" => json!({"options": [{"id": "a", "title": "A"}]}),
        "core.ref" => json!({"target": "x.y"}),
        _ => json!({}),
    };
    for (id, _) in TYPES {
        let f = field(id, opts(id));
        let schema = f.ty.schema();
        assert!(schema.get("example").is_some(), "{id} has no example");
        let example = schema["example"].clone();
        assert!(
            f.canonical(&example).is_ok(),
            "{id}: example {example} does not pass"
        );
    }
}

#[test]
fn every_type_names_its_filter_operations() {
    for (id, _) in super::TYPES {
        assert!(!super::type_ops(id).is_empty(), "{id}");
    }
    assert!(super::type_ops("core.text").contains(&"contains"));
    assert_eq!(
        super::type_ops("core.choice"),
        ["eq", "ne", "empty", "notempty"]
    );
}

#[test]
fn multi_keeps_the_options_order_and_finds_whole_ids() {
    let opts = json!({"options": [
        {"id": "mon", "title": "Mon"}, {"id": "month", "title": "Month"}, {"id": "tue", "title": "Tue"}
    ]});
    let f = field("core.multi", opts);
    assert_eq!(round(&f, json!(["tue", "mon"])), Ok(json!(["mon", "tue"])));
    assert_eq!(
        round(&f, json!([])),
        Ok(Json::Null),
        "an empty list is no value"
    );
    assert_eq!(
        round(&f, json!(["mon", "mon"])),
        Err("invalid_value".into())
    );
    assert_eq!(round(&f, json!(["sun"])), Err("unknown_option".into()));
    assert_eq!(round(&f, json!("mon")), Err("invalid_value".into()));
    // `contains:mon` must not find "month": the needle keeps its quotes.
    let stored = match f.to_columns(&json!(["month"])).unwrap().unwrap().remove(0) {
        rusqlite::types::Value::Text(s) => s,
        other => panic!("{other:?}"),
    };
    let needle = match f.ty.filter("mon").unwrap() {
        rusqlite::types::Value::Text(s) => s,
        other => panic!("{other:?}"),
    };
    assert!(!stored.contains(&needle));
    assert!(f.ty.filter("sun").is_err());
    assert_eq!(
        super::type_ops("core.multi"),
        ["contains", "empty", "notempty"]
    );
}

#[test]
fn member_time_and_repeat_check_their_form() {
    let m = field("core.member", json!({}));
    assert!(m.ty.is_member());
    assert_eq!(
        round(&m, json!("0193d2a4-7c1e-7b3a-9f00-3c2d1e0f4a5b")).map(|_| ()),
        Ok(())
    );
    assert_eq!(round(&m, json!("bob")), Err("invalid_value".into()));
    let t = field("core.time", json!({}));
    assert_eq!(round(&t, json!("09:30")), Ok(json!("09:30")));
    for bad in ["9:30", "24:00", "12:60", "09:30:00", "ab:cd"] {
        assert_eq!(round(&t, json!(bad)), Err("invalid_value".into()), "{bad}");
    }
    let r = field("core.repeat", json!({}));
    assert_eq!(
        round(&r, json!("week:5,1")),
        Ok(json!("week:1,5")),
        "written one way"
    );
    assert_eq!(round(&r, json!("sometimes")), Err("invalid_value".into()));
    assert!(def_error("core.time", json!({"min": "08:00"})).contains("does not apply"));
}

#[test]
fn money_may_have_a_least_amount() {
    let m = field("core.money", json!({"min": "0.01"}));
    assert!(round(&m, json!({"amount": "0.01", "currency": "KGS"})).is_ok());
    assert_eq!(
        round(&m, json!({"amount": "0", "currency": "KGS"})),
        Err("too_small".into())
    );
    assert_eq!(
        round(&m, json!({"amount": "-5", "currency": "USD"})),
        Err("too_small".into())
    );
    assert!(def_error("core.money", json!({"min": 1.5})).contains("min"));
}

#[test]
fn an_open_choice_takes_values_of_ones_own() {
    let opts = json!([{"id": "bishkek", "title": "Бишкек"}]);
    let closed = field("core.choice", json!({ "options": opts }));
    assert_eq!(round(&closed, json!("Ош")), Err("unknown_option".into()));
    let open = field("core.choice", json!({ "options": opts, "open": true }));
    assert_eq!(round(&open, json!("bishkek")), Ok(json!("bishkek")));
    assert_eq!(round(&open, json!("ЦООМО, Ош")), Ok(json!("ЦООМО, Ош")));
    assert_eq!(
        round(&open, json!(" Ош")),
        Err("invalid_value".into()),
        "no spaces at the ends"
    );
    assert_eq!(round(&open, json!("a\tb")), Err("invalid_value".into()));
    assert_eq!(
        round(&open, json!("я".repeat(101))),
        Err("invalid_value".into())
    );
    assert!(open.ty.filter("Ош").is_ok());
    // An open choice may have no options at all; a closed one may not.
    let free = field("core.choice", json!({ "open": true }));
    assert_eq!(
        round(&free, json!("Старший бухгалтер")),
        Ok(json!("Старший бухгалтер"))
    );
    assert_eq!(free.ty.schema()["maxLength"], 100);
    assert!(def_error("core.choice", json!({})).contains("options"));
    assert!(def_error("core.text", json!({ "open": true })).contains("open"));
}

#[test]
fn open_tags_follow_the_options_in_alphabetical_order() {
    let tags = field(
        "core.multi",
        json!({ "options": [{"id": "urgent", "title": "Срочно"}], "open": true }),
    );
    assert_eq!(
        round(&tags, json!(["food", "urgent", "Anki"])),
        Ok(json!(["urgent", "Anki", "food"]))
    );
    assert_eq!(
        round(&tags, json!(["food", "food"])),
        Err("invalid_value".into())
    );
    let closed = field(
        "core.multi",
        json!({ "options": [{"id": "urgent", "title": "Срочно"}] }),
    );
    assert_eq!(
        round(&closed, json!(["food"])),
        Err("unknown_option".into())
    );
}

#[test]
fn a_currency_is_picked_from_iso_4217() {
    let any = field("core.currency", json!({}));
    assert_eq!(round(&any, json!("KGS")), Ok(json!("KGS")));
    assert_eq!(round(&any, json!("kgs")), Err("unknown_currency".into()));
    assert_eq!(round(&any, json!("XYZ")), Err("unknown_currency".into()));
    assert!(any.ty.filter("USD").is_ok());
    let two = field("core.currency", json!({ "currencies": ["KGS", "USD"] }));
    assert_eq!(round(&two, json!("EUR")), Err("unknown_currency".into()));
    assert!(def_error("core.currency", json!({ "currencies": ["ABC"] })).contains("ISO 4217"));
    assert!(def_error("core.currency", json!({ "max_len": 3 })).contains("max_len"));
}

#[test]
fn files_keep_whole_descriptions_within_their_options() {
    let one = field("core.file", json!({ "accept": ["image"] }));
    let png = json!({ "id": "01890a5d-ac96-774b-bcce-b302099a8057", "name": "a.png", "size": 10, "type": "image/png" });
    let pdf = json!({ "id": "01890a5d-ac96-774b-bcce-b302099a8058", "name": "a.pdf", "size": 10, "type": "application/pdf" });
    assert_eq!(one.canonical(&json!([png])).unwrap(), json!([png]));
    assert_eq!(one.canonical(&json!([pdf])).unwrap_err().code, "file_type");
    assert_eq!(
        one.canonical(&json!([png, png])).unwrap_err().code,
        "too_many_files"
    );
    assert_eq!(
        one.canonical(&json!(["01890a5d-ac96-774b-bcce-b302099a8057"]))
            .unwrap_err()
            .code,
        "invalid_value",
        "IDs are completed by the commands first"
    );
    let many = field("core.file", json!({ "multiple": true }));
    assert_eq!(
        many.canonical(&json!([png, pdf])).unwrap(),
        json!([png, pdf])
    );
    assert_eq!(
        many.canonical(&json!([png, png])).unwrap_err().code,
        "invalid_value",
        "twice"
    );
    assert!(many.canonical(&json!([])).unwrap().is_null());
    assert!(build(
        "core.file",
        &serde_json::from_value(json!({ "accept": ["docx"] })).unwrap()
    )
    .is_err());
    assert!(build(
        "core.file",
        &serde_json::from_value(json!({ "options": [] })).unwrap()
    )
    .is_err());
    assert_eq!(many.ty.ops(), &[Op::Empty, Op::NotEmpty]);
}
