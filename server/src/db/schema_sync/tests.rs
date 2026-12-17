//! Schema sync against a copy of the real packages, rewritten by each step.

use super::sync;
use crate::packages::{load, Registry};
use std::fs;
use std::path::{Path, PathBuf};

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let target = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy(&e.path(), &target);
        } else {
            fs::copy(e.path(), target).unwrap();
        }
    }
}

/// A copy of the real packages whose note schema the test can rewrite.
struct Packages(PathBuf);

impl Packages {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("crm-sync-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        copy(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../packages"),
            &dir,
        );
        Packages(dir)
    }

    fn note(&self) -> PathBuf {
        self.0.join("notes/schemas/note.toml")
    }

    fn edit(&self, f: impl FnOnce(String) -> String) -> Registry {
        let text = fs::read_to_string(self.note()).unwrap();
        fs::write(self.note(), f(text)).unwrap();
        load(&self.0).unwrap_or_else(|e| panic!("{e}"))
    }
}

fn columns(c: &rusqlite::Connection) -> Vec<String> {
    let mut stmt = c
        .prepare("SELECT name FROM pragma_table_info('d_notes__note')")
        .unwrap();
    stmt.query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

fn indexes(c: &rusqlite::Connection) -> Vec<String> {
    let mut stmt = c
        .prepare("SELECT name FROM pragma_index_list('d_notes__note')")
        .unwrap();
    stmt.query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

#[tokio::test]
async fn new_fields_are_added_and_losses_refused() {
    let db = crate::db::test_db("sync");
    let pkgs = Packages::new("sync");
    let reg = pkgs.edit(|t| t);
    db.write(move |tx| sync(tx, &reg)).await.unwrap();
    let cols = db.read(|c| Ok(columns(c))).await.unwrap();
    assert!(
        cols.contains(&"title".to_string()) && cols.contains(&"deleted_at".to_string()),
        "{cols:?}"
    );
    let idx = db.read(|c| Ok(indexes(c))).await.unwrap();
    assert_eq!(
        idx.iter()
            .filter(|i| i.contains("day") || i.contains("status"))
            .count(),
        2,
        "{idx:?}"
    );

    // A second start with the same files changes nothing.
    let reg = pkgs.edit(|t| t);
    db.write(move |tx| sync(tx, &reg)).await.unwrap();

    // A new money field: two columns; the index on `day` is turned off.
    let reg = pkgs.edit(|t| {
        t.replacen("index = true\n", "", 1) + "\n[[fields]]\nid = \"price\"\ntype = \"core.money\"\ntitle = { ru = \"Цена\", en = \"Price\" }\n"
    });
    db.write(move |tx| sync(tx, &reg)).await.unwrap();
    let cols = db.read(|c| Ok(columns(c))).await.unwrap();
    assert!(
        cols.contains(&"price".to_string()) && cols.contains(&"price__currency".to_string()),
        "{cols:?}"
    );
    let idx = db.read(|c| Ok(indexes(c))).await.unwrap();
    assert!(!idx.iter().any(|i| i.contains("day")), "{idx:?}");

    // A removed field or a changed type stops the start, and nothing is changed.
    let price = "\n[[fields]]\nid = \"price\"\ntype = \"core.money\"\ntitle = { ru = \"Цена\", en = \"Price\" }\n";
    let reg = pkgs.edit(|t| t.replace(price, ""));
    let err = db.write(move |tx| sync(tx, &reg)).await.unwrap_err();
    assert!(err.to_string().contains("price"), "{err}");
    let reg = pkgs.edit(|t| t + &price.replace("core.money", "core.decimal"));
    let err = db.write(move |tx| sync(tx, &reg)).await.unwrap_err();
    assert!(err.to_string().contains("price"), "{err}");
    assert_eq!(db.read(|c| Ok(columns(c))).await.unwrap(), cols);
}
