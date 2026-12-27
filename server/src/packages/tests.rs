use std::fs;
use std::path::{Path, PathBuf};

use super::load;

/// The real `packages/` folder must always load.
#[test]
fn real_packages_load() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../packages");
    let reg = load(&dir).unwrap_or_else(|e| panic!("{e}"));
    assert!(reg.schemas.contains_key("notes.note"));
    assert!(reg.wiki.contains_key("core.text"));
}

/// A minimal valid set of packages in a temp folder: `core` (wiki for every type) and
/// `a` with one schema. Tests change one file each and expect one problem.
pub(super) struct Fixture {
    dir: PathBuf,
}

impl Fixture {
    pub(super) fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("crm-pkg-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let f = Fixture { dir };
        f.write("core/package.toml", PKG_CORE);
        f.wiki("core", "index");
        for (id, _) in crate::fields::TYPES {
            f.wiki("core", id.trim_start_matches("core."));
        }
        for id in crate::views::VIEW_KINDS {
            f.wiki("core", id.trim_start_matches("core."));
        }
        for (id, ..) in crate::metrics::widget::WIDGET_KINDS {
            if let Some(name) = id.strip_prefix("core.") {
                f.wiki("core", name);
            }
        }
        for (id, _) in crate::wiki::ENGINE {
            f.wiki("core", id.trim_start_matches("core."));
        }
        f.write("a/package.toml", &pkg("a", &["core"]));
        f.wiki("a", "index");
        f.write("a/schemas/item.toml", SCHEMA_ITEM);
        f.wiki("a", "item");
        f
    }

    pub(super) fn write(&self, path: &str, text: &str) {
        let p = self.dir.join(path);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }

    pub(super) fn wiki(&self, package: &str, name: &str) {
        self.write(&format!("{package}/wiki/ru/{name}.md"), "Текст");
        self.write(&format!("{package}/wiki/en/{name}.md"), "Text");
    }

    pub(super) fn path(&self, path: &str) -> PathBuf {
        self.dir.join(path)
    }

    pub(super) fn errors(&self) -> Vec<String> {
        match load(&self.dir) {
            Ok(_) => Vec::new(),
            Err(e) => e.0,
        }
    }

    /// Exactly one problem, containing `needle`.
    pub(super) fn expect(&self, needle: &str) {
        let errors = self.errors();
        assert!(
            errors.len() == 1 && errors[0].contains(needle),
            "expected one problem with {needle:?}, got {errors:#?}"
        );
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

const PKG_CORE: &str = r#"id = "core"
version = "1.0.0"
title = { ru = "Ядро", en = "Core" }
description = { ru = "Т", en = "T" }
"#;

fn pkg(id: &str, depends: &[&str]) -> String {
    let deps: Vec<String> = depends.iter().map(|d| format!("{d:?}")).collect();
    format!(
        "id = {id:?}\nversion = \"1.0.0\"\ntitle = {{ ru = \"П\", en = \"P\" }}\ndescription = {{ ru = \"Т\", en = \"T\" }}\ndepends = [{}]\n",
        deps.join(", ")
    )
}

pub(super) const SCHEMA_ITEM: &str = r#"id = "a.item"
title = { ru = "Предмет", en = "Item" }

[[fields]]
id = "name"
type = "core.text"
title = { ru = "Имя", en = "Name" }
required = true
"#;

pub(super) fn schema_with(field: &str) -> String {
    format!("{SCHEMA_ITEM}\n[[fields]]\n{field}\n")
}

#[test]
fn fixture_is_valid() {
    let f = Fixture::new("valid");
    assert_eq!(f.errors(), Vec::<String>::new());
}

#[test]
fn unknown_keys_are_errors() {
    let f = Fixture::new("unknown-key");
    f.write(
        "a/schemas/item.toml",
        &schema_with(
            "id = \"x\"\ntype = \"core.text\"\ntitle = { ru = \"Х\", en = \"X\" }\nlength = 5",
        ),
    );
    f.expect("unknown field `length`");
    let g = Fixture::new("unknown-key-pkg");
    g.write(
        "a/package.toml",
        &(pkg("a", &["core"]) + "author = \"me\"\n"),
    );
    g.expect("unknown field `author`");
}

#[test]
fn ids_must_match_files() {
    let f = Fixture::new("id-mismatch");
    f.write(
        "a/schemas/item.toml",
        &SCHEMA_ITEM.replace("a.item", "a.thing"),
    );
    f.expect("must be `a.item`");
}

#[test]
fn titles_need_both_languages() {
    let f = Fixture::new("titles");
    f.write(
        "a/schemas/item.toml",
        &schema_with("id = \"x\"\ntype = \"core.text\"\ntitle = \"X\""),
    );
    f.expect("needs non-empty `ru` and `en`");
}

#[test]
fn references_must_resolve() {
    let f = Fixture::new("ref-unknown");
    f.write("a/schemas/item.toml", &schema_with("id = \"x\"\ntype = \"core.ref\"\ntitle = { ru = \"Х\", en = \"X\" }\ntarget = \"a.nope\""));
    f.expect("unknown target `a.nope`");
}

#[test]
fn foreign_details_need_depends() {
    let f = Fixture::new("depends");
    f.write("b/package.toml", &pkg("b", &["core"]));
    f.wiki("b", "index");
    f.write(
        "b/schemas/other.toml",
        &SCHEMA_ITEM.replace("a.item", "b.other").replace(
            "name\"\ntype = \"core.text\"",
            "name\"\ntype = \"core.ref\"\ntarget = \"a.item\"",
        ),
    );
    f.wiki("b", "other");
    f.expect("add `a` to depends");
    f.write("b/package.toml", &pkg("b", &["core", "a"]));
    assert_eq!(f.errors(), Vec::<String>::new());
}

#[test]
fn field_types_need_core_in_depends() {
    let f = Fixture::new("core-dep");
    f.write("a/package.toml", &pkg("a", &[]));
    f.expect("add `core` to depends");
}

#[test]
fn dependency_cycles() {
    let f = Fixture::new("cycle");
    f.write("a/package.toml", &pkg("a", &["core", "b"]));
    f.write("b/package.toml", &pkg("b", &["a"]));
    f.wiki("b", "index");
    f.expect("dependency cycle");
}

const NAMED: &str = "id = \"a.named\"\ntitle = { ru = \"И\", en = \"N\" }\n[[fields]]\nid = \"name\"\ntype = \"core.text\"\ntitle = { ru = \"Имя\", en = \"Name\" }\n[[fields]]\nid = \"hint\"\ntype = \"core.long_text\"\ntitle = { ru = \"Подсказка\", en = \"Hint\" }\noptional = true\n";

/// A package with the interface `a.named` and the schema `a.item` implementing it, with
/// one more field of the schema.
fn named(field: &str) -> Fixture {
    let f = Fixture::new("interface");
    f.write("a/interfaces/named.toml", NAMED);
    f.wiki("a", "named");
    let schema = schema_with(field).replace(
        "title = { ru = \"Предмет\"",
        "implements = [\"a.named\"]\ntitle = { ru = \"Предмет\"",
    );
    f.write("a/schemas/item.toml", &schema);
    f
}

#[test]
fn interfaces_are_enforced() {
    let ok = "id = \"other\"\ntype = \"core.text\"\ntitle = { ru = \"Д\", en = \"O\" }";
    // An optional field may be missing.
    assert_eq!(named(ok).errors(), Vec::<String>::new());
    // A required one must have its type.
    let f = named(ok);
    f.write(
        "a/interfaces/named.toml",
        &NAMED.replacen("core.text", "core.long_text", 1),
    );
    f.expect("needs field `name` of type `core.long_text`, not `core.text`");
    // A field under another code plays an optional one by its role, with the same type.
    let role = "id = \"tip\"\ntype = \"core.long_text\"\ntitle = { ru = \"С\", en = \"T\" }\nrole = \"hint\"";
    assert_eq!(named(role).errors(), Vec::<String>::new());
    named(&role.replace("core.long_text", "core.text"))
        .expect("needs field `hint` of type `core.long_text`, not `core.text`");
    named(&role.replace("\"hint\"", "\"nope\"")).expect("role `nope` is no optional field");
    named(&role.replace("\"hint\"", "\"name\"")).expect("role `name` is no optional field");
    // An interface field is described, its options belong to choices.
    let f = named(ok);
    f.write(
        "a/interfaces/named.toml",
        &format!("{NAMED}options = [{{ id = \"x\", title = {{ ru = \"X\", en = \"X\" }} }}]\n"),
    );
    f.expect("options belong to choice fields");
    let f = named(ok);
    f.write(
        "a/interfaces/named.toml",
        &NAMED.replace("title = { ru = \"Имя\", en = \"Name\" }\n", ""),
    );
    // The schema then fails too: its interface is gone.
    assert!(f.errors()[0].contains("missing field `title`"));
}

#[test]
fn datasets_are_checked() {
    let f = Fixture::new("dataset");
    f.write(
        "a/datasets/start.toml",
        "id = \"a.start\"\ntitle = { ru = \"С\", en = \"S\" }\nschema = \"a.item\"\n[[records]]\nname = \"ok\"\n[[records]]\nname = 5\n",
    );
    f.wiki("a", "start");
    f.expect("record 2, field `name`");
}

#[test]
fn wiki_is_complete_and_has_no_orphans() {
    let f = Fixture::new("wiki-missing");
    fs::remove_file(f.dir.join("a/wiki/en/item.md")).unwrap();
    f.expect("wiki text missing in en");
    let g = Fixture::new("wiki-orphan");
    g.wiki("a", "ghost");
    g.expect("wiki text for a detail that does not exist");
}

#[test]
fn strays() {
    let g = Fixture::new("stray");
    g.write("a/notes.txt", "x");
    g.expect("unknown file or folder");
}

#[test]
fn versions() {
    use super::loader::version_ok;
    assert!(version_ok("1.0.0"));
    assert!(version_ok("10.20.3"));
    for bad in ["1.0", "01.0.0", "1.0.0-beta", "a.b.c", "1..0"] {
        assert!(!version_ok(bad), "{bad}");
    }
}
