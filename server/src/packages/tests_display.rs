//! Views, forms and templates in package files: each test breaks one thing.

use super::tests::{schema_with, Fixture};

const STATUS: &str = r#"id = "state"
type = "core.choice"
title = { ru = "Статус", en = "State" }
options = [{ id = "new", title = { ru = "Новый", en = "New" } }]"#;

/// The fixture with a choice field, a view, a form and a template over `a.item`.
fn fixture(name: &str) -> Fixture {
    let f = Fixture::new(name);
    f.write("a/schemas/item.toml", &schema_with(STATUS));
    f.write(
        "a/views/list.toml",
        &view("core.table", r#"columns = ["name", "@owner"]"#),
    );
    f.wiki("a", "list");
    f.write("a/forms/edit.toml", FORM);
    f.wiki("a", "edit");
    f.write("a/templates/start.toml", &template(""));
    f.wiki("a", "start");
    f
}

fn view(kind: &str, rest: &str) -> String {
    format!(
        "id = \"a.list\"\ntitle = {{ ru = \"Список\", en = \"List\" }}\nkind = \"{kind}\"\nrequires = [\"a.item\"]\n{rest}\n"
    )
}

const FORM: &str = r#"id = "a.edit"
title = { ru = "Правка", en = "Edit" }
requires = ["a.item"]

[[groups]]
title = { ru = "Главное", en = "Main" }
columns = 2
fields = ["name", "state"]
"#;

fn template(block_extra: &str) -> String {
    format!(
        r#"id = "a.start"
title = {{ ru = "Старт", en = "Start" }}

[[collections]]
key = "items"
schema = "a.item"
name = {{ ru = "Предметы", en = "Items" }}

[[pages]]
name = {{ ru = "Все", en = "All" }}

[[pages.blocks]]
view = "a.list"
collection = "items"
form = "a.edit"
{block_extra}
"#
    )
}

#[test]
fn display_fixture_is_valid() {
    assert_eq!(fixture("display-ok").errors(), Vec::<String>::new());
}

#[test]
fn views_are_checked() {
    let cases = [
        (view("core.grid", r#"columns = ["name"]"#), "unknown view kind"),
        (view("core.table", r#"columns = ["nope"]"#), "unknown column `nope`"),
        (view("core.table", r#"columns = ["name", "name"]"#), "listed twice"),
        (view("core.table", "columns = [\"name\"]\nsort = { field = \"x\", dir = \"asc\" }"), "sort: unknown field"),
        (view("core.table", "columns = [\"name\"]\nfilters = [{ field = \"state\", op = \"lt\", value = \"new\" }]"), "does not fit"),
        (view("core.table", "columns = [\"name\"]\nfilters = [{ field = \"state\", op = \"eq\", value = \"old\" }]"), "filter on `state`"),
        (view("core.table", "columns = [\"name\"]\nfilters = [{ field = \"state\", op = \"eq\" }]"), "needs a value"),
        (view("core.table", "columns = [\"name\"]\nbadge = \"state\""), "only for cards"),
        (view("core.cards", "columns = [\"name\"]\nbadge = \"name\""), "must be a choice"),
        (view("core.table", "columns = [\"name\"]\nrows = 3"), "unknown field `rows`"),
    ];
    for (n, (text, needle)) in cases.into_iter().enumerate() {
        let f = fixture(&format!("view-{n}"));
        f.write("a/views/list.toml", &text);
        f.expect(needle);
    }
}

#[test]
fn views_need_one_known_target() {
    let f = fixture("view-target");
    f.write(
        "a/views/list.toml",
        &view("core.table", "columns = [\"name\"]")
            .replace("[\"a.item\"]", "[\"a.item\", \"a.item\"]"),
    );
    f.expect("names one schema or interface");
    let g = fixture("view-target-2");
    g.write(
        "a/views/list.toml",
        &view("core.table", "columns = [\"name\"]").replace("a.item", "a.ghost"),
    );
    // The template's block still names the view, whose target is gone.
    let errors = g.errors();
    assert!(
        errors
            .iter()
            .any(|e| e.contains("requires unknown `a.ghost`")),
        "{errors:#?}"
    );
}

#[test]
fn forms_are_checked() {
    let f = fixture("form-1");
    f.write(
        "a/forms/edit.toml",
        &FORM.replace("\"name\", \"state\"", "\"name\", \"name\""),
    );
    f.expect("already in the form");
    let g = fixture("form-2");
    g.write(
        "a/forms/edit.toml",
        &FORM.replace("columns = 2", "columns = 4"),
    );
    g.expect("columns 1 to 3");
    let h = fixture("form-3");
    h.write(
        "a/forms/edit.toml",
        &FORM.replace("{ ru = \"Главное\", en = \"Main\" }", "\"Main\""),
    );
    h.expect("title needs non-empty `ru` and `en`");
}

#[test]
fn templates_are_checked() {
    let f = fixture("tpl-1");
    f.write(
        "a/templates/start.toml",
        &template("").replace("collection = \"items\"", "collection = \"things\""),
    );
    f.expect("unknown collection key `things`");
    let g = fixture("tpl-2");
    g.write("a/templates/start.toml", &template("columns = [\"ghost\"]"));
    g.expect("unknown column `ghost`");
    let h = fixture("tpl-3");
    h.write(
        "a/templates/start.toml",
        &template("").replace("form = \"a.edit\"", "form = \"a.nope\""),
    );
    h.expect("unknown form `a.nope`");
    let i = fixture("tpl-4");
    i.write(
        "a/templates/start.toml",
        &template("").replace("datasets", "x").replace(
            "name = { ru = \"Предметы\", en = \"Items\" }",
            "name = { ru = \"Предметы\", en = \"Items\" }\ndatasets = [\"a.none\"]",
        ),
    );
    i.expect("unknown dataset `a.none`");
}

#[test]
fn a_view_must_fit_the_collection() {
    let f = fixture("tpl-fit");
    f.write("a/schemas/other.toml", "id = \"a.other\"\ntitle = { ru = \"Д\", en = \"O\" }\n\n[[fields]]\nid = \"name\"\ntype = \"core.text\"\ntitle = { ru = \"И\", en = \"N\" }\n");
    f.wiki("a", "other");
    f.write(
        "a/templates/start.toml",
        &template("").replace("schema = \"a.item\"", "schema = \"a.other\""),
    );
    let errors = f.errors();
    assert!(
        errors
            .iter()
            .any(|e| e.contains("view `a.list` needs `a.item`")),
        "{errors:#?}"
    );
}

#[test]
fn new_details_need_wiki() {
    let f = fixture("display-wiki");
    std::fs::remove_file(f.path("a/wiki/en/list.md")).unwrap();
    f.expect("wiki text missing in en");
}

const LIST_WIDGET: &str = r#"id = "a.many"
kind = "core.list"
title = { ru = "Список", en = "List" }

[[targets]]
key = "items"
requires = ["a.item"]

[source]
target = "items"
columns = ["name"]
"#;

/// A template of widgets only, on a table of `bound`.
fn board(bound: &str) -> String {
    format!(
        "id = \"a.board\"\ntitle = {{ ru = \"Доска\", en = \"Board\" }}\n\n[[pages]]\nname = {{ ru = \"Доска\", en = \"Board\" }}\n\n[[pages.blocks]]\nwidget = \"a.many\"\ntargets = {{ items = \"{bound}\" }}\n"
    )
}

fn space(sections: &[&str]) -> String {
    format!(
        "id = \"a.all\"\ntitle = {{ ru = \"Всё\", en = \"All\" }}\ndescription = {{ ru = \"Всё\", en = \"All\" }}\nsections = {sections:?}\n"
    )
}

fn space_fixture(name: &str, bound: &str, sections: &[&str]) -> Fixture {
    let f = fixture(name);
    f.write("a/widgets/many.toml", LIST_WIDGET);
    f.wiki("a", "many");
    f.write("a/templates/board.toml", &board(bound));
    f.wiki("a", "board");
    f.write("a/spaces/all.toml", &space(sections));
    f.wiki("a", "all");
    f
}

#[test]
fn spaces_and_widgets_of_templates_are_checked() {
    let ok = space_fixture("space-1", "a.start/items", &["a.start", "a.board"]);
    assert_eq!(ok.errors(), Vec::<String>::new());
    space_fixture("space-2", "a.start/items", &["a.board", "a.start"])
        .expect("`a.board` looks at tables of `a.start`: put `a.start` before it");
    space_fixture("space-3", "a.start/ghost", &["a.start", "a.board"])
        .expect("no collection `a.start/ghost`");
    space_fixture("space-4", "items", &["a.start", "a.board"]).expect("no collection `items`");
    space_fixture("space-5", "a.start/items", &["a.start", "a.nope"])
        .expect("unknown template `a.nope`");
    space_fixture("space-6", "a.start/items", &["a.start", "a.start"])
        .expect("`a.start` is already in the list");
}
