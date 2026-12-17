//! Speed targets of docs/013: 1000 members on a position tree 6 levels deep, 100k
//! records spread over them. Run by hand:
//! `cargo test --release perf_access -- --ignored --nocapture`.

use serde_json::json;
use std::time::{Duration, Instant};

use crate::access::Snapshot;
use crate::testkit::{Client, TestApp};

const MEMBERS: usize = 1000;
const RECORDS: usize = 100_000;
const DEPTH: u32 = 6;
const BRANCHES: usize = 3;

fn median(mut v: Vec<Duration>) -> Duration {
    v.sort();
    v[v.len() / 2]
}

async fn page_time(u: &Client<'_>, path: &str) -> (Duration, usize) {
    let mut runs = Vec::new();
    let mut n = 0;
    for _ in 0..50 {
        let t = Instant::now();
        let page = u.get(path).await.ok();
        runs.push(t.elapsed());
        n = page["items"].as_array().unwrap().len();
    }
    (median(runs), n)
}

#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn perf_access() {
    let app = TestApp::new("perf-access").await;
    let owner = app.user("AZ-00000001").await;
    let (ws, _, coll) = owner.notes(&[]).await;
    let path = format!("/workspaces/{ws}/collections/{coll}/records");
    let template = owner.post(&path, json!({ "fields": { "title": "Note", "status": "open", "body": "Some text of a note." } })).await.ok();
    let template = template["id"].as_str().unwrap().to_string();

    // Positions in breadth-first order: 0 is the root, the children of i are
    // i*BRANCHES+1 ..= i*BRANCHES+BRANCHES.
    let positions: usize = (0..DEPTH).map(|d| BRANCHES.pow(d)).sum();
    let started = Instant::now();
    let ws_id = ws.clone();
    app.state
        .db
        .write(move |c| {
            for p in 0..positions {
                let parent = (p > 0).then(|| format!("pos-{}", (p - 1) / BRANCHES));
                c.execute(
                    "INSERT INTO positions (id, workspace_id, parent_id, name, revision, created_at) VALUES (?1, ?2, ?3, ?1, 1, 0)",
                    rusqlite::params![format!("pos-{p}"), ws_id, parent],
                )?;
            }
            c.execute_batch("CREATE TEMP TABLE pm (k INTEGER PRIMARY KEY, id TEXT NOT NULL)")?;
            for k in 0..MEMBERS {
                let (user, member) = (format!("AZ-1{k:07}"), format!("mem-{k:04}"));
                c.execute(
                    "INSERT INTO users (public_id, username, timezone, account_created_at, first_seen_at, last_login_at) VALUES (?1, lower(?1), 'Asia/Bishkek', '', 0, 0)",
                    [&user],
                )?;
                c.execute(
                    "INSERT INTO members (id, workspace_id, user_id, status, joined_at) VALUES (?1, ?2, ?3, 'active', 0)",
                    [&member, &ws_id, &user],
                )?;
                c.execute(
                    "INSERT INTO member_positions (member_id, position_id) VALUES (?1, ?2)",
                    [&member, &format!("pos-{}", k % positions)],
                )?;
                c.execute(
                    "INSERT INTO role_assignments (id, workspace_id, role_id, subject, scope, created_at) VALUES (?1, ?2, 'core.viewer', ?3, 'workspace', 0)",
                    [&format!("ra-{k}"), &ws_id, &format!("member:{member}")],
                )?;
                c.execute("INSERT INTO pm (k, id) VALUES (?1, ?2)", rusqlite::params![k as i64, member])?;
            }
            let cols: Vec<String> = c
                .prepare("SELECT name FROM pragma_table_info('d_notes__note')")?
                .query_map([], |r| r.get(0))?
                .collect::<Result<_, _>>()?;
            let pick: Vec<String> = cols
                .iter()
                .map(|col| match col.as_str() {
                    "id" => "printf('01a20000-0000-7000-8000-%012d', n.i)".to_string(),
                    "owner_member_id" => format!("(SELECT id FROM pm WHERE k = n.i % {MEMBERS})"),
                    other => format!("t.\"{other}\""),
                })
                .collect();
            let quoted: Vec<String> = cols.iter().map(|c| format!("\"{c}\"")).collect();
            c.execute(
                &format!(
                    "WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i + 1 FROM n WHERE i < {})
                     INSERT INTO d_notes__note ({}) SELECT {} FROM n, d_notes__note t WHERE t.id = ?1",
                    RECORDS - 1,
                    quoted.join(", "),
                    pick.join(", ")
                ),
                [&template],
            )?;
            c.execute("UPDATE workspaces SET access_version = access_version + 1 WHERE id = ?1", [&ws_id])?;
            Ok(())
        })
        .await
        .unwrap();
    eprintln!(
        "seeded {MEMBERS} members, {positions} positions, {RECORDS} records in {:?}",
        started.elapsed()
    );

    // A boss two levels down sees about a ninth of everyone; a leaf, a few people.
    let boss = app.user("AZ-10000004").await;
    let leaf = app.user(&format!("AZ-1{:07}", positions - 1)).await;
    let (boss_page, n) = page_time(&boss, &format!("{path}?limit=50")).await;
    assert_eq!(n, 50);
    eprintln!("list as a boss: median {boss_page:?}");
    let (leaf_page, n) = page_time(&leaf, &format!("{path}?limit=50")).await;
    assert_eq!(n, 50);
    eprintln!("list as a leaf: median {leaf_page:?}");
    let (owner_page, _) = page_time(&owner, &format!("{path}?limit=50")).await;
    eprintln!("list as the owner: median {owner_page:?}");

    // Rebuilding the rights from the database, as after every change of access.
    let reg = app.state.registry.clone();
    let ws_id = ws.clone();
    let rebuild = app
        .state
        .db
        .read(move |c| {
            let roles = reg.role_permissions();
            let mut runs = Vec::new();
            for _ in 0..20 {
                let t = Instant::now();
                let data = crate::db::access::load(c, &ws_id, &roles)?;
                let snap = Snapshot::new(1, data);
                let r = snap.rights("mem-0004");
                runs.push(t.elapsed());
                assert!(r.active);
            }
            Ok(median(runs))
        })
        .await
        .unwrap();
    eprintln!("rights rebuild: median {rebuild:?}");

    assert!(boss_page < Duration::from_millis(5));
    assert!(leaf_page < Duration::from_millis(5));
    assert!(rebuild < Duration::from_millis(5));
}
