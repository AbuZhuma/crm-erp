//! Migrations written in code (see `CODE` in migrations.rs): steps that depend on what a
//! database has, such as a column of a package table it may not have yet.

use anyhow::{bail, Result};
use rusqlite::{params, OptionalExtension, Transaction};
use serde_json::Value as Json;

/// 10: time is kept in sessions now (docs/027): the minutes of the study package's day
/// reports go. Only where that table has the column; a report with minutes stops the
/// start rather than losing them (none were kept when this was written).
pub fn drop_report_minutes(tx: &Transaction) -> Result<()> {
    let has: bool = tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM pragma_table_info('d_study__report') WHERE name = 'minutes')",
        [],
        |r| r.get(0),
    )?;
    if !has {
        return Ok(());
    }
    let kept: i64 = tx.query_row(
        "SELECT COUNT(*) FROM d_study__report WHERE minutes IS NOT NULL",
        [],
        |r| r.get(0),
    )?;
    if kept > 0 {
        bail!("{kept} study reports have minutes; move them to sessions before this version");
    }
    tx.execute_batch("ALTER TABLE d_study__report DROP COLUMN minutes;")?;
    let columns: String = tx.query_row(
        "SELECT columns FROM schema_tables WHERE schema_id = 'study.report'",
        [],
        |r| r.get(0),
    )?;
    let mut list: Vec<serde_json::Value> = serde_json::from_str(&columns)?;
    list.retain(|c| c["name"] != "minutes");
    tx.execute(
        "UPDATE schema_tables SET columns = ?1 WHERE schema_id = 'study.report'",
        [serde_json::to_string(&list)?],
    )?;
    Ok(())
}

/// 11: fields people chose from a known list but typed (docs/027) become pickers. The
/// stored values stay: a currency keeps its three letters, a text becomes a value of an
/// open choice; tags typed with commas become a list. A value that does not fit stops
/// the start rather than being cut (none were kept when this was written).
pub fn pickers(tx: &Transaction) -> Result<()> {
    retype(
        tx,
        "finance.account",
        "currency",
        "core.text",
        "core.currency",
        Keep,
    )?;
    for (schema, field) in [
        ("study.exam", "place"),
        ("people.employee", "position"),
        ("finance.transaction", "counterparty"),
        ("study.mistake", "topic"),
        ("study.important", "where"),
    ] {
        retype(tx, schema, field, "core.text", "core.choice", OwnValue)?;
    }
    retype(tx, "study.word", "tags", "core.text", "core.multi", Tags)
}

/// What happens to the values of a retyped column.
#[derive(Clone, Copy)]
enum Values {
    Keep,
    /// Must fit as a value of one's own: up to 100 characters, no spaces at the ends.
    OwnValue,
    /// "a, b" → ["a","b"], sorted.
    Tags,
}
use Values::{Keep, OwnValue, Tags};

fn retype(
    tx: &Transaction,
    schema: &str,
    field: &str,
    from: &str,
    to: &str,
    values: Values,
) -> Result<()> {
    let stored: Option<(String, String)> = tx
        .query_row(
            "SELECT table_name, columns FROM schema_tables WHERE schema_id = ?1",
            [schema],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((table, columns)) = stored else {
        return Ok(());
    };
    let mut list: Vec<Json> = serde_json::from_str(&columns)?;
    let Some(col) = list
        .iter_mut()
        .find(|c| c["name"] == field && c["type"] == from)
    else {
        return Ok(());
    };
    col["type"] = Json::from(to);
    convert(tx, &table, field, values)?;
    tx.execute(
        "UPDATE schema_tables SET columns = ?2 WHERE schema_id = ?1",
        params![schema, serde_json::to_string(&list)?],
    )?;
    Ok(())
}

fn convert(tx: &Transaction, table: &str, field: &str, values: Values) -> Result<()> {
    let read = format!("SELECT id, \"{field}\" FROM \"{table}\" WHERE \"{field}\" IS NOT NULL");
    let rows: Vec<(String, String)> = tx
        .prepare(&read)?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let write = format!("UPDATE \"{table}\" SET \"{field}\" = ?2 WHERE id = ?1");
    for (id, v) in rows {
        match values {
            Keep => {}
            OwnValue => {
                if v.chars().count() > 100 || v.trim() != v || v.is_empty() {
                    bail!("{table}.{field} of {id} does not fit a choice of one's own: shorten it first");
                }
            }
            Tags => {
                let mut tags: Vec<&str> = v
                    .split(',')
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                    .collect();
                tags.sort_unstable();
                tags.dedup();
                if tags.iter().any(|t| t.chars().count() > 100) {
                    bail!(
                        "{table}.{field} of {id} has a tag over 100 characters: shorten it first"
                    );
                }
                let list = if tags.is_empty() {
                    None
                } else {
                    Some(serde_json::to_string(&tags)?)
                };
                tx.execute(&write, params![id, list])?;
            }
        }
    }
    Ok(())
}

/// 12: error types of the study plan (docs/029): carelessness is reading inattentively,
/// a gap in vocabulary is not knowing the topic. Other values stay.
pub fn mistake_types(tx: &Transaction) -> Result<()> {
    let has: bool = tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM pragma_table_info('d_study__mistake') WHERE name = 'cause')",
        [],
        |r| r.get(0),
    )?;
    if !has {
        return Ok(());
    }
    tx.execute_batch(
        "UPDATE d_study__mistake SET cause = 'misread' WHERE cause = 'careless';
         UPDATE d_study__mistake SET cause = 'theory' WHERE cause = 'vocab';",
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use rusqlite::Connection;

    fn old_db() -> Connection {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            r#"CREATE TABLE schema_tables (schema_id TEXT PRIMARY KEY, table_name TEXT, columns TEXT);
               CREATE TABLE d_study__word (id TEXT PRIMARY KEY, word TEXT, tags TEXT);
               CREATE TABLE d_study__exam (id TEXT PRIMARY KEY, place TEXT);
               INSERT INTO schema_tables VALUES
                 ('study.word', 'd_study__word', '[{"name":"word","sql":"TEXT","type":"core.text","target":null},{"name":"tags","sql":"TEXT","type":"core.text","target":null}]'),
                 ('study.exam', 'd_study__exam', '[{"name":"place","sql":"TEXT","type":"core.text","target":null}]');
               INSERT INTO d_study__word VALUES ('1', 'apple', 'food, ielts,food'), ('2', 'pear', ' , '), ('3', 'plum', NULL);
               INSERT INTO d_study__exam VALUES ('1', 'ЦООМО');"#,
        )
        .unwrap();
        db
    }

    fn types(db: &Connection, schema: &str) -> String {
        let cols: String = db
            .query_row(
                "SELECT columns FROM schema_tables WHERE schema_id = ?1",
                [schema],
                |r| r.get(0),
            )
            .unwrap();
        let list: Vec<serde_json::Value> = serde_json::from_str(&cols).unwrap();
        list.iter()
            .map(|c| c["type"].as_str().unwrap())
            .collect::<Vec<_>>()
            .join(",")
    }

    #[test]
    fn typed_lists_become_pickers_and_keep_their_values() {
        let mut db = old_db();
        let tx = db.transaction().unwrap();
        super::pickers(&tx).unwrap();
        tx.commit().unwrap();
        assert_eq!(types(&db, "study.word"), "core.text,core.multi");
        assert_eq!(types(&db, "study.exam"), "core.choice");
        let tags: Vec<Option<String>> = db
            .prepare("SELECT tags FROM d_study__word ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(tags, [Some(r#"["food","ielts"]"#.to_string()), None, None]);
        let place: String = db
            .query_row("SELECT place FROM d_study__exam", [], |r| r.get(0))
            .unwrap();
        assert_eq!(place, "ЦООМО");
        // Again: nothing left to change.
        let tx = db.transaction().unwrap();
        super::pickers(&tx).unwrap();
    }

    #[test]
    fn a_value_too_long_for_a_choice_stops_the_start() {
        let mut db = old_db();
        db.execute("UPDATE d_study__exam SET place = ?1", ["я".repeat(150)])
            .unwrap();
        let tx = db.transaction().unwrap();
        let err = super::pickers(&tx).unwrap_err().to_string();
        assert!(err.contains("d_study__exam.place"), "{err}");
    }

    #[test]
    fn old_error_types_get_the_new_names() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE d_study__mistake (id TEXT, cause TEXT);
             INSERT INTO d_study__mistake VALUES ('1', 'careless'), ('2', 'vocab'), ('3', 'calc');",
        )
        .unwrap();
        let tx = db.transaction().unwrap();
        super::mistake_types(&tx).unwrap();
        tx.commit().unwrap();
        let got: Vec<String> = db
            .prepare("SELECT cause FROM d_study__mistake ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(got, ["misread", "theory", "calc"]);
    }
}
