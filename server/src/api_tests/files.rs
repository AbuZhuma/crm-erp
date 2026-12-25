//! Files of records through the API (docs/034): upload, attach, download, rights, the
//! limits, history, and uploads never attached.

use serde_json::{json, Value as Json};

use super::rights::{sees_owner, EDITOR, VIEWER};
use crate::testkit::TestApp;

const PDF: &[u8] = b"%PDF-1.4\n% a tiny test file\n";
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

fn ids(v: &Json) -> Vec<String> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|f| f["id"].as_str().unwrap().to_string())
        .collect()
}

#[tokio::test]
async fn files_are_uploaded_attached_and_sent_to_readers_only() {
    let app = TestApp::new("files-flow").await;
    let a = app.user("AZ-00000001").await;
    let (ws, _, coll) = a.notes(&[]).await;
    let cpath = format!("/workspaces/{ws}/collections/{coll}");
    let rpath = format!("{cpath}/records");
    let files = format!("/workspaces/{ws}/files");
    let c = a.get(&cpath).await.ok();
    let c = a
        .post(&format!("{cpath}/fields"), json!({ "revision": c["revision"], "field": { "id": "scan", "type": "core.file", "title": "Скан", "multiple": true } }))
        .await
        .ok();
    a.post(&format!("{cpath}/fields"), json!({ "revision": c["revision"], "field": { "id": "photo", "type": "core.file", "title": "Фото", "accept": ["image"] } }))
        .await
        .ok();

    // Uploads: the kind comes from the bytes; too large and unknown kinds are refused.
    let up = a.upload(&files, "C:\\scans\\passport.pdf", PDF).await;
    assert_eq!(up.status, 201, "{}", up.body);
    assert_eq!(up.body["type"], "application/pdf");
    assert_eq!(up.body["name"], "passport.pdf");
    assert_eq!(up.body["size"], PDF.len());
    let pdf = up.body["id"].as_str().unwrap().to_string();
    let html = a
        .upload(&files, "x.pdf", b"<html><script>alert(1)</script>")
        .await;
    assert_eq!((html.status.as_u16(), html.code()), (415, "file_type"));
    let big = a
        .upload(&files, "big.pdf", &[PDF, &vec![b'x'; 70 * 1024]].concat())
        .await;
    assert_eq!((big.status.as_u16(), big.code()), (413, "file_too_large"));
    let png = a.upload(&files, "face.png", PNG).await.body["id"]
        .as_str()
        .unwrap()
        .to_string();

    // Attached when the record is saved: the field keeps the whole description.
    let wrong = a
        .post(
            &rpath,
            json!({ "fields": { "title": "A" }, "extra": { "photo": [pdf] } }),
        )
        .await;
    assert_eq!(
        (wrong.code(), wrong.body["field"].as_str()),
        ("file_type", Some("extra.photo")),
        "{}",
        wrong.body
    );
    let two = a
        .post(
            &rpath,
            json!({ "fields": { "title": "A" }, "extra": { "photo": [png, pdf] } }),
        )
        .await;
    assert_eq!(two.code(), "too_many_files");
    let rec = a
        .post(
            &rpath,
            json!({ "fields": { "title": "A" }, "extra": { "scan": [pdf], "photo": png } }),
        )
        .await
        .ok();
    assert_eq!(rec["extra"]["scan"][0]["name"], "passport.pdf");
    assert_eq!(rec["extra"]["photo"][0]["type"], "image/png");
    let rid = rec["id"].as_str().unwrap().to_string();

    // Sent back as a download, or to view: a picture in a sandbox, a PDF in the
    // browser's own viewer.
    let got = a.get(&format!("{files}/{pdf}")).await;
    assert_eq!(got.status, 200);
    assert_eq!(got.raw, PDF);
    assert_eq!(got.headers["content-type"], "application/pdf");
    assert_eq!(got.headers["x-content-type-options"], "nosniff");
    assert!(got.headers["content-disposition"]
        .to_str()
        .unwrap()
        .starts_with("attachment;"));
    let view = a.get(&format!("{files}/{pdf}?inline=1")).await;
    assert!(view.headers["content-disposition"]
        .to_str()
        .unwrap()
        .starts_with("inline;"));
    assert_eq!(
        view.headers["content-security-policy"],
        "frame-ancestors 'none'"
    );
    let picture = a.get(&format!("{files}/{png}?inline=1")).await;
    assert!(picture.headers["content-security-policy"]
        .to_str()
        .unwrap()
        .starts_with("sandbox"));

    // Another member: cannot take someone's upload or a file of another record.
    let (b, b_id) = app.join(&a, &ws, "AZ-00000002", &[EDITOR], &[]).await;
    let mine = a.upload(&files, "mine.pdf", PDF).await.body["id"]
        .as_str()
        .unwrap()
        .to_string();
    let r = b
        .post(
            &rpath,
            json!({ "fields": { "title": "B" }, "extra": { "scan": [mine] } }),
        )
        .await;
    assert_eq!(
        (r.code(), r.body["field"].as_str()),
        ("invalid_file", Some("extra.scan"))
    );
    let r = b
        .post(
            &rpath,
            json!({ "fields": { "title": "B" }, "extra": { "scan": [pdf] } }),
        )
        .await;
    assert_eq!(r.code(), "invalid_file");
    assert_eq!(
        b.get(&format!("{files}/{mine}")).await.status,
        404,
        "an upload is its author's until saved"
    );
    assert_eq!(
        b.get(&format!("{files}/{pdf}")).await.status,
        404,
        "the record is not theirs to see"
    );
    sees_owner(&a, &ws, &b_id).await;
    assert_eq!(
        b.get(&format!("{files}/{pdf}")).await.status,
        200,
        "a reader of the record gets its files"
    );

    // A reader without the field gets nothing.
    let (v, v_id) = app.join(&a, &ws, "AZ-00000003", &[VIEWER], &[]).await;
    sees_owner(&a, &ws, &v_id).await;
    assert_eq!(v.get(&format!("{files}/{pdf}")).await.status, 200);
    a.post(&format!("/workspaces/{ws}/grants"), json!({ "subject": format!("member:{v_id}"), "permission": "field.read", "scope": format!("field:{coll}:scan"), "effect": "deny" }))
        .await
        .ok();
    assert_eq!(v.get(&format!("{files}/{pdf}")).await.status, 404);
    let other = app.user("AZ-00000009").await;
    assert_eq!(other.get(&format!("{files}/{pdf}")).await.status, 404);

    // Removed from the field: gone for readers; the history may bring it back.
    let r = a
        .patch(
            &format!("/workspaces/{ws}/records/{rid}"),
            json!({ "revision": rec["revision"], "extra": { "scan": [] } }),
        )
        .await
        .ok();
    assert_eq!(a.get(&format!("{files}/{pdf}")).await.status, 404);
    let back = rec["extra"]["scan"].clone();
    let r = a
        .patch(
            &format!("/workspaces/{ws}/records/{rid}"),
            json!({ "revision": r["revision"], "extra": { "scan": back } }),
        )
        .await
        .ok();
    assert_eq!(ids(&r["extra"]["scan"]), std::slice::from_ref(&pdf));
    assert_eq!(a.get(&format!("{files}/{pdf}")).await.status, 200);
}

#[tokio::test]
async fn uploads_have_a_quota_and_unattached_ones_go_after_a_day() {
    let app = TestApp::new("files-limits").await;
    let a = app.user("AZ-00000001").await;
    let (ws, _, _) = a.notes(&[]).await;
    let files = format!("/workspaces/{ws}/files");
    // The test store takes 64 KB a file and 256 KB a workspace.
    let chunk = [PDF, &vec![b'x'; 60 * 1024]].concat();
    let mut kept = Vec::new();
    for _ in 0..4 {
        let r = a.upload(&files, "part.pdf", &chunk).await;
        assert_eq!(r.status, 201, "{}", r.body);
        kept.push(r.body["id"].as_str().unwrap().to_string());
    }
    let full = a.upload(&files, "part.pdf", &chunk).await;
    assert_eq!((full.status.as_u16(), full.code()), (409, "files_quota"));

    // A day later, uploads never attached are removed, rows and bytes.
    let old = kept[0].clone();
    let path = app.state.config.files.path(&ws, &old);
    assert!(path.exists());
    let id = old.clone();
    app.state
        .db
        .write(move |tx| Ok(tx.execute("UPDATE files SET created_at = 0 WHERE id = ?1", [id])?))
        .await
        .unwrap();
    let r = a.upload(&files, "small.pdf", PDF).await;
    assert_eq!(r.status, 201, "{}", r.body);
    assert_eq!(a.get(&format!("{files}/{old}")).await.status, 404);
    assert!(!path.exists(), "the bytes went too");
    assert!(
        !app.state
            .config
            .files
            .tmp_dir()
            .join(r.body["id"].as_str().unwrap())
            .exists(),
        "no temporary copy left"
    );
}
