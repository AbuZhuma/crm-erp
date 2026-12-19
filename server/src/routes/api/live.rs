//! `GET /api/v1/ws`: the real-time connection (docs/019).
//!
//! Client → server: `{"type":"subscribe","workspace","since"}`, `{"type":"ping"}`.
//! Server → client: `subscribed`, `changes`, `rights`, `reset`, `gone`, `pong`,
//! `signed_out`, `error`. One followed workspace per connection; a new subscribe
//! replaces the old one. Closing with code 4000 means "subscribe again".

use axum::{
    extract::{
        ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade},
        State,
    },
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

use super::ApiCaller;
use crate::auth::caller::identify;
use crate::commands::{Caller, Via};
use crate::error::ApiError;
use crate::live::{Joiner, Out, QUEUE};
use crate::AppState;

/// Client messages are small; anything bigger is refused by the socket itself.
const MESSAGE_MAX: usize = 4096;
/// Clients ping every 25 s; silence for this long means the connection is dead.
const SILENCE_MAX: Duration = Duration::from_secs(75);
/// How often the session or token is checked again.
const RECHECK: Duration = Duration::from_secs(60);
/// More client messages than this per minute closes the connection.
const MESSAGES_PER_MINUTE: u32 = 120;
/// Close code: the subscription ended, subscribe again from the last number.
const RESUBSCRIBE: u16 = 4000;

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum FromClient {
    Subscribe { workspace: String, since: i64 },
    Ping,
}

pub async fn connect(
    State(state): State<AppState>,
    ApiCaller(caller): ApiCaller,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Response {
    // A browser opens a WebSocket from any page with the person's cookie, so a session
    // connection must come from this service's own pages. Tokens are never sent by
    // a browser on its own.
    if caller.via == Via::Ui {
        let origin = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok());
        if origin != Some(state.config.public_url.as_str()) {
            tracing::warn!("refused live connection from origin {origin:?}");
            return (StatusCode::FORBIDDEN, "Cross-origin connection refused").into_response();
        }
    }
    let Some(place) = state.live.connect(&caller.user.public_id) else {
        return ApiError::new(
            StatusCode::TOO_MANY_REQUESTS,
            "too_many_connections",
            "Too many open connections; close some tabs.",
        )
        .into_response();
    };
    // Only what proves who the caller is is kept, to check it again later.
    let mut proof = HeaderMap::new();
    for name in [header::AUTHORIZATION, header::COOKIE] {
        if let Some(v) = headers.get(&name) {
            proof.insert(name, v.clone());
        }
    }
    upgrade
        .max_message_size(MESSAGE_MAX)
        .max_frame_size(MESSAGE_MAX)
        .on_upgrade(move |socket| async move {
            Session::new(state, caller, proof).run(socket).await;
            drop(place);
        })
}

struct Session {
    state: AppState,
    caller: Caller,
    proof: HeaderMap,
    /// The followed workspace and this subscription's ID in its hub.
    sub: Option<(String, u64)>,
    inbox: Option<mpsc::Receiver<Out>>,
}

/// Why the loop stopped, and how to tell the client.
enum End {
    Quiet,
    Close(u16, &'static str),
    Say(String),
}

fn say(kind: &str) -> String {
    serde_json::json!({ "type": kind }).to_string()
}

fn error(code: &str, message: &str) -> String {
    serde_json::json!({ "type": "error", "code": code, "message": message }).to_string()
}

/// The next message from the hub; never resolves while nothing is followed.
async fn next(inbox: &mut Option<mpsc::Receiver<Out>>) -> Option<Out> {
    match inbox {
        Some(rx) => rx.recv().await,
        None => std::future::pending().await,
    }
}

impl Session {
    fn new(state: AppState, caller: Caller, proof: HeaderMap) -> Self {
        Session {
            state,
            caller,
            proof,
            sub: None,
            inbox: None,
        }
    }

    async fn run(mut self, socket: WebSocket) {
        let (mut sink, mut stream) = socket.split();
        let mut heard = Instant::now();
        let mut window = (Instant::now(), 0u32);
        let mut recheck = tokio::time::interval(RECHECK);
        recheck.tick().await;
        let end = loop {
            tokio::select! {
                got = stream.next() => {
                    let text = match got {
                        Some(Ok(Message::Text(t))) => t,
                        Some(Ok(Message::Ping(_) | Message::Pong(_))) => { heard = Instant::now(); continue; }
                        Some(Ok(Message::Binary(_))) => {
                            if sink.send(Message::Text(error("invalid_message", "Send JSON text.").into())).await.is_err() { break End::Quiet; }
                            continue;
                        }
                        Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break End::Quiet,
                    };
                    heard = Instant::now();
                    if window.0.elapsed() > Duration::from_secs(60) { window = (Instant::now(), 0); }
                    window.1 += 1;
                    if window.1 > MESSAGES_PER_MINUTE { break End::Close(1008, "too many messages"); }
                    let reply = self.handle(&text);
                    if let Some(r) = reply {
                        if sink.send(Message::Text(r.into())).await.is_err() { break End::Quiet; }
                    }
                }
                out = next(&mut self.inbox) => match out {
                    Some(Out::Message(text)) => {
                        if sink.send(Message::Text(text.into())).await.is_err() { break End::Quiet; }
                    }
                    Some(Out::Last(text)) => {
                        if sink.send(Message::Text(text.into())).await.is_err() { break End::Quiet; }
                        self.forget();
                    }
                    // The hub dropped us: behind, or it stopped. The client comes back.
                    None => break End::Close(RESUBSCRIBE, "subscribe again"),
                },
                _ = recheck.tick() => {
                    if heard.elapsed() > SILENCE_MAX { break End::Quiet; }
                    if !self.still_signed_in().await { break End::Say(say("signed_out")); }
                }
            }
        };
        self.leave();
        match end {
            End::Quiet => {}
            End::Say(text) => {
                let _ = sink.send(Message::Text(text.into())).await;
                let _ = sink.send(Message::Close(None)).await;
            }
            End::Close(code, reason) => {
                let frame = CloseFrame {
                    code,
                    reason: reason.into(),
                };
                let _ = sink.send(Message::Close(Some(frame))).await;
            }
        }
    }

    /// A message from the client; the answer to send at once, if any.
    fn handle(&mut self, text: &str) -> Option<String> {
        match serde_json::from_str::<FromClient>(text) {
            Ok(FromClient::Ping) => Some(say("pong")),
            Ok(FromClient::Subscribe { workspace, since }) => {
                self.leave();
                let (tx, rx) = mpsc::channel(QUEUE);
                let id = self.state.live.next_id();
                let caller = self.caller.clone();
                self.state.live.join(
                    &workspace,
                    Joiner {
                        id,
                        caller,
                        since,
                        tx,
                    },
                );
                self.sub = Some((workspace, id));
                self.inbox = Some(rx);
                None
            }
            Err(_) => Some(error("invalid_message", "Expected subscribe or ping.")),
        }
    }

    /// The hub ended this subscription itself.
    fn forget(&mut self) {
        self.sub = None;
        self.inbox = None;
    }

    fn leave(&mut self) {
        if let Some((ws, id)) = self.sub.take() {
            self.state.live.leave(&ws, id);
        }
        self.inbox = None;
    }

    /// The session or token still belongs to the same person.
    async fn still_signed_in(&self) -> bool {
        match identify(&self.state, &self.proof).await {
            Ok((c, _)) => c.user.public_id == self.caller.user.public_id,
            Err(_) => false,
        }
    }
}
