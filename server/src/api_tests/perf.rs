//! Speed targets of docs/011 on 100k notes. Slow to set up, so run it by hand:
//! `cargo test --release perf -- --ignored --nocapture`.

use serde_json::json;
use std::time::{Duration, Instant};

use crate::testkit::{config, TestApp};
use crate::{db, packages};

const RECORDS: usize = 100_000;

fn median(mut v: Vec<Duration>) -> Duration {
    v.sort();
    v[v.len() / 2]
}

#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn perf_100k_notes() {
    let cfg = config("perf");
    let (db_path, pkg_dir) = (cfg.database_path.clone(), cfg.packages_dir.clone());
    let app = TestApp::with(cfg).await;
    let u = app.user("AZ-00000001").await;
    let (ws, _, coll) = u.notes(&[]).await;
    let path = format!("/workspaces/{ws}/collections/{coll}/records");

    let started = Instant::now();
    let mut writes = Vec::new();
    for i in 0..RECORDS {
        let day = format!("2026-{:02}-{:02}", i % 12 + 1, i % 28 + 1);
        let status = if i % 3 == 0 { "done" } else { "open" };
        let body = json!({ "fields": { "title": format!("Note {i}"), "day": day, "status": status, "body": "Some text of a note." } });
        let t = Instant::now();
        u.post(&path, body).await.ok();
        if i >= RECORDS - 1000 {
            writes.push(t.elapsed());
        }
    }
    eprintln!("seeded {RECORDS} in {:?}", started.elapsed());

    let time = |q: &'static str| {
        let (u, path) = (&u, &path);
        async move {
            let mut runs = Vec::new();
            for _ in 0..50 {
                let t = Instant::now();
                let page = u.get(&format!("{path}?{q}")).await.ok();
                runs.push(t.elapsed());
                assert_eq!(page["items"].as_array().unwrap().len(), 50, "{q}");
            }
            let m = median(runs);
            eprintln!("list {q}: median {m:?}");
            m
        }
    };
    let filtered = time("f.status=eq:done&limit=50").await;
    let sorted = time("f.status=eq:open&sort=-day&limit=50").await;
    let plain = time("limit=50").await;
    // Without targets, for the report: a full scan and a count.
    for q in [
        "f.title=contains:9999",
        "f.status=eq:done&count=true&limit=1",
    ] {
        let t = Instant::now();
        u.get(&format!("{path}?{q}")).await.ok();
        eprintln!("list {q}: {:?}", t.elapsed());
    }
    let write = median(writes);
    eprintln!("write: median {write:?}");

    // A start on the filled database: packages, open, schema check.
    drop(app);
    let t = Instant::now();
    let reg = packages::load(&pkg_dir).unwrap_or_else(|e| panic!("{e}"));
    let db = db::Db::open(&db_path).unwrap();
    db.write(move |tx| db::schema_sync::sync(tx, &reg))
        .await
        .unwrap();
    let start = t.elapsed();
    eprintln!("start: {start:?}");

    assert!(
        filtered < Duration::from_millis(5)
            && sorted < Duration::from_millis(5)
            && plain < Duration::from_millis(5)
    );
    assert!(write < Duration::from_millis(2));
    assert!(start < Duration::from_millis(200));
}
