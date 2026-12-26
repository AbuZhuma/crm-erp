//! Bad workspace files (docs/046): refused with their problems and without a trace; a
//! link to a record the file lacks is cleared and reported.

use std::collections::BTreeMap;
use std::io::{Read, Write};

use serde_json::{json, Value as Json};
use sha2::{Digest, Sha256};

use super::rights::id;
use super::transfer::{coll_of, export, filled, import, items, records, IMPORT};
use crate::testkit::TestApp;

fn unpack(bytes: &[u8]) -> BTreeMap<String, Vec<u8>> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut out = BTreeMap::new();
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).unwrap();
        let mut b = Vec::new();
        f.read_to_end(&mut b).unwrap();
        out.insert(f.name().unwrap().into_owned(), b);
    }
    out
}

/// The parts back into an archive; with `fix`, the manifest gets their new sizes and
/// hashes, as a careful forger would do.
fn pack(mut parts: BTreeMap<String, Vec<u8>>, fix: bool) -> Vec<u8> {
    if fix {
        let mut m: Json = serde_json::from_slice(&parts["manifest.json"]).unwrap();
        for p in m["parts"].as_array_mut().unwrap() {
            let b = &parts[p["name"].as_str().unwrap()];
            p["size"] = json!(b.len());
            p["sha256"] = json!(hex::encode(Sha256::digest(b)));
        }
        parts.insert("manifest.json".into(), serde_json::to_vec(&m).unwrap());
    }
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, b) in parts {
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(&b).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn manifest(parts: &BTreeMap<String, Vec<u8>>) -> Json {
    serde_json::from_slice(&parts["manifest.json"]).unwrap()
}

#[tokio::test]
async fn a_bad_file_is_refused_and_leaves_nothing() {
    let app = TestApp::new("transfer-bad").await;
    let a = app.user("AZ-00000001").await;
    let (s, _) = filled(&app, &a).await;
    let file = export(&a, &s.ws).await;
    let parts = unpack(&file);

    let garbage = import(&a, b"not a zip at all", "X").await;
    assert_eq!(
        (garbage.status.as_u16(), garbage.code()),
        (422, "invalid_file")
    );

    let mut newer = parts.clone();
    let mut m = manifest(&newer);
    m["version"] = json!(99);
    newer.insert("manifest.json".into(), serde_json::to_vec(&m).unwrap());
    let r = import(&a, &pack(newer, false), "X").await;
    assert!(
        r.body["details"]["problems"][0]
            .as_str()
            .unwrap()
            .contains("newer"),
        "{}",
        r.body
    );

    let mut foreign = parts.clone();
    let mut m = manifest(&foreign);
    m["schemas"]["nope.thing"] = json!([{ "id": "x", "type": "core.text" }]);
    m["schemas"]["requests.request"][0]["type"] = json!("core.integer");
    foreign.insert("manifest.json".into(), serde_json::to_vec(&m).unwrap());
    let r = import(&a, &pack(foreign, false), "X").await;
    assert_eq!(r.code(), "invalid_file");
    let problems = r.body["details"]["problems"].to_string();
    assert!(
        problems.contains("schema `nope.thing` is not on this server"),
        "{problems}"
    );
    assert!(
        problems.contains("is `core.text` here and `core.integer` in the file"),
        "{problems}"
    );

    let mut damaged = parts.clone();
    let name = damaged
        .keys()
        .find(|k| k.starts_with("records/"))
        .unwrap()
        .clone();
    damaged.get_mut(&name).unwrap()[0] = b' ';
    let r = import(&a, &pack(damaged, false), "X").await;
    assert!(
        r.body["details"]["problems"]
            .to_string()
            .contains("damaged"),
        "{}",
        r.body
    );

    let mut wrong_value = parts.clone();
    let m = manifest(&wrong_value);
    let part = m["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["collection"] == s.requests.as_str())
        .unwrap();
    let name = part["name"].as_str().unwrap().to_string();
    let text = String::from_utf8(wrong_value[&name].clone()).unwrap();
    wrong_value.insert(
        name,
        text.replacen("\"title\":\"", "\"title\":7,\"x\":\"", 1)
            .into_bytes(),
    );
    let r = import(&a, &pack(wrong_value, true), "X").await;
    assert!(
        r.body["details"]["problems"]
            .to_string()
            .contains("field `title`"),
        "{}",
        r.body
    );

    let big = a
        .multipart(IMPORT, "w.crm", &vec![b'x'; 2 << 20], &[])
        .await;
    assert_eq!((big.status.as_u16(), big.code()), (413, "file_too_large"));

    let all = a.get("/workspaces").await.ok();
    assert_eq!(items(&all).len(), 1, "nothing was made");
    let files = app.state.config.files.dir.clone();
    let dirs = std::fs::read_dir(&files).unwrap().count();
    assert_eq!(dirs, 2, "the workspace's folder and tmp only");
    let tmp = std::fs::read_dir(files.join("tmp")).unwrap().count();
    assert_eq!(tmp, 0, "no temporary file is left");
}

#[tokio::test]
async fn a_link_to_a_record_not_in_the_file_is_cleared_and_reported() {
    let app = TestApp::new("transfer-cleared").await;
    let a = app.user("AZ-00000001").await;
    let (s, _) = filled(&app, &a).await;
    let mut parts = unpack(&export(&a, &s.ws).await);
    let mut m = manifest(&parts);
    let part = m["parts"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|p| p["collection"] == s.requests.as_str())
        .unwrap();
    let name = part["name"].as_str().unwrap().to_string();
    let text = String::from_utf8(parts[&name].clone()).unwrap();
    let kept: String = text
        .lines()
        .filter(|l| !l.contains("Оплачено"))
        .map(|l| format!("{l}\n"))
        .collect();
    part["records"] = json!(kept.lines().count());
    parts.insert(name, kept.into_bytes());
    parts.insert("manifest.json".into(), serde_json::to_vec(&m).unwrap());

    let done = import(&a, &pack(parts, true), "Без заявки").await;
    assert_eq!(done.status, 201, "{}", done.body);
    let cleared = &done.body["cleared"];
    assert_eq!(cleared.as_array().unwrap().len(), 1, "{cleared}");
    assert_eq!(
        (&cleared[0]["field"], &cleared[0]["count"]),
        (&json!("request"), &json!(1))
    );
    let ws = id(&done.body["workspace"]);
    let payments = coll_of(&a, &ws, "requests.payment").await;
    assert_eq!(
        records(&a, &ws, &payments).await[0]["fields"]["request"],
        Json::Null
    );
}
