//! «Финансы» through the API (docs/023, 6.5): posting, balances from posted transactions
//! only, a transfer made and posted whole or not at all, expenses of this month by
//! category, and each currency on its own.

use chrono::{Datelike, Months, NaiveDate, Utc};
use serde_json::{json, Value as Json};

use super::rights::id;
use crate::testkit::{Client, TestApp};

const POSTING: &str = "finance.posting";
const TRANSFER: &str = "finance.transfer";

struct Books {
    ws: String,
    tx: String,
    accounts: String,
    categories: String,
    pages: Vec<Json>,
}

async fn books(a: &Client<'_>) -> Books {
    let ws = id(&a.post("/workspaces", json!({ "name": "Books" })).await.ok());
    let made = a
        .post(
            &format!("/workspaces/{ws}/sections/from-template"),
            json!({ "template": "finance.finance" }),
        )
        .await
        .ok();
    let coll = |schema: &str| {
        id(made["collections"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["schema"] == schema)
            .unwrap())
    };
    Books {
        tx: coll("finance.transaction"),
        accounts: coll("finance.account"),
        categories: coll("finance.category"),
        pages: made["pages"].as_array().unwrap().clone(),
        ws,
    }
}

impl Books {
    fn records(&self, coll: &str) -> String {
        format!("/workspaces/{}/collections/{coll}/records", self.ws)
    }
}

async fn add(a: &Client<'_>, path: &str, fields: Json) -> Json {
    a.post(path, json!({ "fields": fields })).await.ok()
}

async fn post(
    a: &Client<'_>,
    b: &Books,
    r: &Json,
    step: &str,
    comment: Option<&str>,
) -> crate::testkit::Resp {
    let mut body = json!({ "process": POSTING, "transition": step, "revision": r["revision"] });
    if let Some(c) = comment {
        body["comment"] = json!(c);
    }
    a.post(
        &format!("/workspaces/{}/records/{}/transitions", b.ws, id(r)),
        body,
    )
    .await
}

fn kgs(amount: &str) -> Json {
    json!({ "amount": amount, "currency": "KGS" })
}

/// A transaction made and posted.
async fn posted(a: &Client<'_>, b: &Books, fields: Json) -> Json {
    let r = add(a, &b.records(&b.tx), fields).await;
    post(a, b, &r, "post", None).await.ok()
}

/// Points of a block's first metric: (x, value, currency) of every series; balances
/// and the reports are blocks of the page «Отчёты» (2).
async fn points(a: &Client<'_>, b: &Books, page: usize, n: usize) -> Vec<(String, String, String)> {
    let data = a
        .get(&format!(
            "/workspaces/{}/pages/{}/blocks/{n}/data",
            b.ws,
            id(&b.pages[page])
        ))
        .await
        .ok();
    let mut out = Vec::new();
    for s in data["series"][0]["result"]["series"].as_array().unwrap() {
        for p in s["points"].as_array().unwrap() {
            let text = |v: &Json| v.as_str().unwrap_or_default().to_string();
            out.push((text(&p["x"]), text(&p["v"]), text(&s["currency"])));
        }
    }
    out
}

#[tokio::test]
async fn balances_count_posted_transactions_and_a_transfer_is_whole() {
    let app = TestApp::new("finance-books").await;
    let a = app.user("AZ-00000001").await;
    let b = books(&a).await;
    let today = Utc::now().date_naive().to_string();
    let cash = id(&add(
        &a,
        &b.records(&b.accounts),
        json!({ "name": "Касса", "currency": "KGS" }),
    )
    .await);
    let bank = id(&add(
        &a,
        &b.records(&b.accounts),
        json!({ "name": "Банк", "currency": "KGS" }),
    )
    .await);
    let food = id(&add(
        &a,
        &b.records(&b.categories),
        json!({ "name": "Еда", "kind": "expense" }),
    )
    .await);

    posted(
        &a,
        &b,
        json!({ "date": today, "account": cash, "kind": "opening", "amount": kgs("1000") }),
    )
    .await;
    posted(
        &a,
        &b,
        json!({ "date": today, "account": bank, "kind": "income", "amount": kgs("500") }),
    )
    .await;
    let lunch = posted(&a, &b, json!({ "date": today, "account": cash, "kind": "expense", "amount": kgs("120.50"), "category": food })).await;
    assert_eq!(lunch["fields"]["state"], "posted");
    add(
        &a,
        &b.records(&b.tx),
        json!({ "date": today, "account": cash, "kind": "expense", "amount": kgs("999") }),
    )
    .await;
    let wrong = posted(
        &a,
        &b,
        json!({ "date": today, "account": cash, "kind": "expense", "amount": kgs("50") }),
    )
    .await;
    let silent = post(&a, &b, &wrong, "cancel", None).await;
    assert_eq!(
        silent.status.as_u16() / 100,
        4,
        "a comment is needed: {}",
        silent.body
    );
    post(&a, &b, &wrong, "cancel", Some("Ошибка ввода"))
        .await
        .ok();

    // Posted is read-only; an amount is above zero.
    let edit = a
        .patch(
            &format!("/workspaces/{}/records/{}", b.ws, id(&lunch)),
            json!({ "revision": lunch["revision"], "fields": { "note": "x" } }),
        )
        .await;
    assert_eq!(edit.code(), "state_forbids_edit", "{}", edit.body);
    for amount in ["0", "-5"] {
        let r = a
            .post(&b.records(&b.tx), json!({ "fields": { "date": today, "account": cash, "kind": "expense", "amount": kgs(amount) } }))
            .await;
        assert_eq!(r.status.as_u16(), 422, "{amount}: {}", r.body);
    }

    // A transfer: both made and posted in one command.
    let run = format!("/workspaces/{}/records/{cash}/actions/{TRANSFER}", b.ws);
    let moved = a
        .post(&run, json!({ "input": { "to": bank, "amount": kgs("200"), "date": today, "note": "to-bank" } }))
        .await;
    assert_eq!(moved.status, 200, "{}", moved.body);
    assert!(
        moved.body["changes"].as_u64().unwrap() >= 4,
        "{}",
        moved.body
    );
    let all = a
        .get(&format!("{}?f.note=eq:to-bank", b.records(&b.tx)))
        .await
        .ok();
    let legs: Vec<(String, String)> = all["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["fields"]["kind"].as_str().unwrap().to_string(),
                r["fields"]["state"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    assert_eq!(legs.len(), 2);
    assert!(legs.iter().all(|(_, s)| s == "posted"), "{legs:?}");

    // Refused halfway (the second account is not an account): nothing is made.
    let before = a
        .get(&format!("{}?count=true&limit=1", b.records(&b.tx)))
        .await
        .ok();
    let bad = a
        .post(
            &run,
            json!({ "input": { "to": food, "amount": kgs("10"), "date": today } }),
        )
        .await;
    assert_eq!(bad.status.as_u16() / 100, 4, "{}", bad.body);
    let after = a
        .get(&format!("{}?count=true&limit=1", b.records(&b.tx)))
        .await
        .ok();
    assert_eq!(before["count"], after["count"]);

    let balances = points(&a, &b, 2, 0).await;
    assert_eq!(
        balances,
        [
            (bank.clone(), "700.00".to_string(), "KGS".to_string()),
            (cash.clone(), "679.50".to_string(), "KGS".to_string()),
        ],
        "cash: 1000 − 120.50 − 200; bank: 500 + 200"
    );
}

#[tokio::test]
async fn expenses_are_of_this_month_and_currencies_apart() {
    let app = TestApp::new("finance-reports").await;
    let a = app.user("AZ-00000001").await;
    let b = books(&a).await;
    let today: NaiveDate = Utc::now().date_naive();
    let last_month = (today.with_day(1).unwrap() - Months::new(1)).to_string();
    let cash = id(&add(
        &a,
        &b.records(&b.accounts),
        json!({ "name": "Касса", "currency": "KGS" }),
    )
    .await);
    let wallet = id(&add(
        &a,
        &b.records(&b.accounts),
        json!({ "name": "Кошелёк", "currency": "USD" }),
    )
    .await);
    let categories = b.records(&b.categories);
    let cat = |name: &str| add(&a, &categories, json!({ "name": name, "kind": "expense" }));
    let food = id(&cat("Еда").await);
    let rent = id(&cat("Аренда").await);
    let today = today.to_string();
    for (date, amount, category) in [
        (&today, "30", &food),
        (&today, "45.50", &food),
        (&today, "300", &rent),
        (&last_month, "999", &food),
    ] {
        posted(&a, &b, json!({ "date": date, "account": cash, "kind": "expense", "amount": kgs(amount), "category": category })).await;
    }
    posted(&a, &b, json!({ "date": today, "account": wallet, "kind": "opening", "amount": { "amount": "50", "currency": "USD" } })).await;

    let by_category = points(&a, &b, 2, 1).await;
    assert_eq!(
        by_category,
        [
            (rent, "300.00".to_string(), "KGS".to_string()),
            (food, "75.50".to_string(), "KGS".to_string()),
        ],
        "last month's 999 is not in"
    );
    let balances = points(&a, &b, 2, 0).await;
    let currencies: Vec<&str> = balances.iter().map(|p| p.2.as_str()).collect();
    assert!(
        currencies.contains(&"KGS") && currencies.contains(&"USD"),
        "{balances:?}"
    );
    assert!(
        balances.contains(&(wallet, "50.00".to_string(), "USD".to_string())),
        "{balances:?}"
    );
}
