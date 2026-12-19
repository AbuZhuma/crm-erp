//! The live connection over a real socket (docs/019): who may open it, ping, and a change
//! made through the API arriving on it.

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value as Json};
use std::time::Duration;
use tokio_tungstenite::tungstenite::{client::IntoClientRequest, http, Message};
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

use crate::auth::session::SESSION_COOKIE;
use crate::testkit::{Auth, Client, TestApp};

type Socket = WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;

/// Open `/api/v1/ws` as `c` with `origin`; the HTTP status if refused.
async fn open(addr: &str, c: &Client<'_>, origin: Option<&str>) -> Result<Socket, u16> {
    let mut req = format!("ws://{addr}/api/v1/ws")
        .into_client_request()
        .unwrap();
    let h = req.headers_mut();
    match &c.auth {
        Auth::Session(t) => {
            h.insert(
                http::header::COOKIE,
                format!("{SESSION_COOKIE}={t}").parse().unwrap(),
            );
        }
        Auth::Token(t) => {
            h.insert(
                http::header::AUTHORIZATION,
                format!("Bearer {t}").parse().unwrap(),
            );
        }
        Auth::None => {}
    }
    if let Some(o) = origin {
        h.insert(http::header::ORIGIN, o.parse().unwrap());
    }
    match connect_async(req).await {
        Ok((s, _)) => Ok(s),
        Err(tokio_tungstenite::tungstenite::Error::Http(resp)) => Err(resp.status().as_u16()),
        Err(e) => panic!("{e}"),
    }
}

async fn send(s: &mut Socket, v: Json) {
    s.send(Message::Text(v.to_string().into())).await.unwrap();
}

async fn recv(s: &mut Socket) -> Json {
    loop {
        let m = tokio::time::timeout(Duration::from_secs(5), s.next())
            .await
            .expect("a message in time")
            .expect("open")
            .expect("no error");
        if let Message::Text(t) = m {
            return serde_json::from_str(&t).unwrap();
        }
    }
}

#[tokio::test]
async fn the_live_connection_follows_a_workspace() {
    let app = TestApp::new("live-socket").await;
    let addr = app.serve().await;
    let a = app.user("AZ-00000001").await;
    let (ws, _, coll) = a.notes(&[]).await;
    let own = app.state.config.public_url.clone();

    // A session from a foreign page, or no origin at all, is refused; so is nobody.
    assert_eq!(
        open(&addr, &a, Some("https://evil.example")).await.err(),
        Some(403)
    );
    assert_eq!(open(&addr, &a, None).await.err(), Some(403));
    let nobody = app.client(Auth::None);
    assert_eq!(open(&addr, &nobody, Some(&own)).await.err(), Some(401));

    let mut s = open(&addr, &a, Some(&own)).await.unwrap();
    send(&mut s, json!({ "type": "ping" })).await;
    assert_eq!(recv(&mut s).await["type"], "pong");
    send(&mut s, json!({ "type": "hello" })).await;
    assert_eq!(recv(&mut s).await["code"], "invalid_message");

    let seq = a
        .get(&format!("/workspaces/{ws}/changes?since=0&limit=1"))
        .await
        .ok()["last_seq"]
        .as_i64()
        .unwrap();
    send(
        &mut s,
        json!({ "type": "subscribe", "workspace": ws, "since": seq }),
    )
    .await;
    let hello = recv(&mut s).await;
    assert_eq!(
        (hello["type"].as_str(), hello["seq"].as_i64()),
        (Some("subscribed"), Some(seq))
    );

    let rec = a
        .post(
            &format!("/workspaces/{ws}/collections/{coll}/records"),
            json!({ "fields": { "title": "live" } }),
        )
        .await
        .ok();
    let m = recv(&mut s).await;
    assert_eq!(m["type"], "changes");
    assert_eq!(
        m["records"][rec["id"].as_str().unwrap()]["fields"]["title"],
        "live"
    );

    // A token is not sent by browsers on their own, so any origin will do.
    let token = a.post("/tokens", json!({ "name": "live" })).await.ok();
    let t = app.client(Auth::Token(token["token"].as_str().unwrap().into()));
    let mut s = open(&addr, &t, Some("https://elsewhere.example"))
        .await
        .unwrap();
    send(
        &mut s,
        json!({ "type": "subscribe", "workspace": ws, "since": 0 }),
    )
    .await;
    assert_eq!(recv(&mut s).await["type"], "changes");
}
