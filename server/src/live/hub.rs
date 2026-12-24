//! The hub of one workspace: its followers and the last journal number they all have.
//!
//! Messages are handled in batches: whatever arrived while the previous batch was being
//! read is taken together, so a burst of commands costs one journal read.

use std::sync::Arc;
use tokio::sync::mpsc;

use super::{Joiner, Live, Out, ToHub};
use crate::commands::feed::{self, Delivery, Loaded, Reader};
use crate::commands::locks::Sight;
use crate::error::ApiError;
use crate::locks::Lock;

struct Follower {
    id: u64,
    reader: Reader,
    tx: mpsc::Sender<Out>,
}

pub(super) struct Hub {
    live: Arc<Live>,
    ws: String,
    /// The last journal number every follower has been sent.
    pos: i64,
    followers: Vec<Follower>,
}

/// What happened to one follower in a delivery.
type Outcome = (u64, Reader, Delivery);

/// The last message of a subscription: `gone` or `reset`.
fn last(kind: &str, ws: &str, seq: i64) -> Out {
    Out::Last(serde_json::json!({ "type": kind, "workspace": ws, "seq": seq }).to_string())
}

impl Hub {
    pub(super) fn new(live: Arc<Live>, ws: String) -> Self {
        Hub {
            live,
            ws,
            pos: 0,
            followers: Vec::new(),
        }
    }

    pub(super) async fn run(mut self, mut rx: mpsc::UnboundedReceiver<ToHub>) {
        let ws = self.ws.clone();
        match self.read(move |conn, _| feed::last_seq(conn, &ws)).await {
            Ok(seq) => self.pos = seq,
            Err(e) => {
                // Dropping the joiners' senders tells their clients to try again; the
                // next join finds this hub gone and starts a new one.
                tracing::warn!("live hub {}: {e:#}", self.ws);
                return;
            }
        }
        while let Some(first) = rx.recv().await {
            let mut joins = Vec::new();
            let mut notes = Vec::new();
            let mut wake = false;
            let mut msg = Some(first);
            while let Some(m) = msg {
                match m {
                    ToHub::Join(j) => joins.push(j),
                    ToHub::Leave(id) => {
                        self.followers.retain(|f| f.id != id);
                        joins.retain(|j: &Joiner| j.id != id);
                    }
                    ToHub::Wake => wake = true,
                    ToHub::Lock(l, held) => notes.push((l, held)),
                    ToHub::Personal(user, m) => self.tell(&user, m),
                }
                msg = rx.try_recv().ok();
            }
            // Followers first catch up to now, so a joiner is caught up to the same place.
            if wake || !joins.is_empty() {
                self.advance().await;
            }
            if !notes.is_empty() {
                self.tell_locks(notes).await;
            }
            for j in joins {
                self.add(j).await;
            }
            if self.followers.is_empty() && self.live.release(&self.ws, &rx) {
                return;
            }
        }
    }

    async fn read<T, F>(&self, f: F) -> anyhow::Result<T>
    where
        T: Send + 'static,
        F: FnOnce(&rusqlite::Connection, &crate::commands::Env) -> Result<T, ApiError>
            + Send
            + 'static,
    {
        let env = self.live.env.clone();
        self.live
            .db
            .read(move |c| f(c, &env).map_err(anyhow::Error::from))
            .await
    }

    /// Send every follower what was committed after `pos`.
    async fn advance(&mut self) {
        if self.followers.is_empty() {
            return self.skip_to_now().await;
        }
        let (ws, pos) = (self.ws.clone(), self.pos);
        let readers: Vec<_> = self
            .followers
            .iter()
            .map(|f| (f.id, f.reader.clone()))
            .collect();
        let got = self
            .read(move |conn, env| {
                let run = match feed::load(conn, env, &ws, pos, None)? {
                    Loaded::Nothing => return Ok(None),
                    Loaded::TooMany { last_seq } => return Ok(Some((last_seq, None))),
                    Loaded::Run(run) => run,
                };
                let mut out: Vec<Outcome> = Vec::with_capacity(readers.len());
                for (id, mut reader) in readers {
                    let d = feed::deliver(conn, env, &ws, Some(&run), &mut reader)?;
                    out.push((id, reader, d));
                }
                Ok(Some((run.to, Some(out))))
            })
            .await;
        match got {
            Ok(None) => {}
            Ok(Some((to, Some(out)))) => {
                self.pos = to;
                self.hand_out(out);
            }
            // Too much at once: everyone starts over, which is cheaper than catching up.
            Ok(Some((to, None))) => {
                self.pos = to;
                for f in self.followers.drain(..) {
                    let _ = f.tx.try_send(last("reset", &self.ws, to));
                }
            }
            Err(e) => tracing::warn!("live hub {}: {e:#}", self.ws),
        }
    }

    /// Locks taken or ended, to the followers who see their objects.
    fn tell(&mut self, user: &str, msg: String) {
        self.followers.retain(|f| {
            f.reader.caller.user.public_id != user
                || f.tx.try_send(Out::Message(msg.clone())).is_ok()
        });
    }

    async fn tell_locks(&mut self, notes: Vec<(Lock, bool)>) {
        if self.followers.is_empty() {
            return;
        }
        let ws = self.ws.clone();
        let readers: Vec<_> = self
            .followers
            .iter()
            .map(|f| (f.id, f.reader.clone()))
            .collect();
        let got = self
            .read(move |conn, env| {
                let locks: Vec<Lock> = notes.iter().map(|(l, _)| l.clone()).collect();
                let sight = Sight::load(conn, &env.reg, &ws, &locks)?;
                let mut out = Vec::with_capacity(readers.len());
                for (id, r) in readers {
                    out.push((id, feed::lock_notes(conn, env, &ws, &notes, &sight, &r)?));
                }
                Ok(out)
            })
            .await;
        match got {
            Ok(out) => {
                for (id, msgs) in out {
                    if let Some(i) = self.followers.iter().position(|f| f.id == id) {
                        let sent = msgs
                            .into_iter()
                            .all(|m| self.followers[i].tx.try_send(Out::Message(m)).is_ok());
                        if !sent {
                            self.followers.remove(i);
                        }
                    }
                }
            }
            Err(e) => tracing::warn!("live hub {}: {e:#}", self.ws),
        }
    }

    /// Nobody to tell: just remember where the journal is.
    async fn skip_to_now(&mut self) {
        let ws = self.ws.clone();
        match self.read(move |conn, _| feed::last_seq(conn, &ws)).await {
            Ok(seq) => self.pos = seq,
            Err(e) => tracing::warn!("live hub {}: {e:#}", self.ws),
        }
    }

    fn hand_out(&mut self, out: Vec<Outcome>) {
        for (id, reader, d) in out {
            let Some(i) = self.followers.iter().position(|f| f.id == id) else {
                continue;
            };
            let keep = match d {
                Delivery::Gone => {
                    let _ = self.followers[i]
                        .tx
                        .try_send(last("gone", &self.ws, self.pos));
                    false
                }
                Delivery::Send(msgs) => {
                    self.followers[i].reader = reader;
                    msgs.into_iter()
                        .all(|m| self.followers[i].tx.try_send(Out::Message(m)).is_ok())
                }
            };
            if !keep {
                // Dropping the sender ends the subscription; the client subscribes again
                // from the last number it has.
                self.followers.remove(i);
            }
        }
    }

    /// A new follower: check they may follow, send what they missed up to `pos`, then
    /// `subscribed` with their current rights.
    async fn add(&mut self, j: Joiner) {
        let (ws, pos, since, caller) = (self.ws.clone(), self.pos, j.since, j.caller.clone());
        let got = self
            .read(move |conn, env| {
                let mut reader = feed::subscribe(conn, env, &caller, &ws)?;
                if since > pos || since < 0 {
                    return Ok((reader, None, Vec::new()));
                }
                let locks = feed::locks_now(conn, env, &ws, &reader)?;
                let msgs = match feed::load(conn, env, &ws, since, Some(pos))? {
                    Loaded::Nothing => Vec::new(),
                    Loaded::TooMany { .. } => return Ok((reader, None, Vec::new())),
                    Loaded::Run(run) => {
                        match feed::deliver(conn, env, &ws, Some(&run), &mut reader)? {
                            Delivery::Send(m) => m,
                            Delivery::Gone => return Err(ApiError::not_found("workspace")),
                        }
                    }
                };
                Ok((reader, Some(msgs), locks))
            })
            .await;
        match got {
            Ok((reader, Some(msgs), locks)) => {
                let hello = serde_json::json!({
                    "type": "subscribed", "workspace": self.ws, "seq": pos, "mine": reader.mine(), "sight": reader.sight(), "locks": locks,
                });
                let sent = msgs
                    .into_iter()
                    .chain([hello.to_string()])
                    .all(|m| j.tx.try_send(Out::Message(m)).is_ok());
                if sent {
                    self.followers.push(Follower {
                        id: j.id,
                        reader,
                        tx: j.tx,
                    });
                }
            }
            // Missed too much, or knows a number from the future: start over.
            Ok((_, None, _)) => {
                let _ = j.tx.try_send(last("reset", &self.ws, pos));
            }
            Err(e) => {
                let not_found = e
                    .downcast_ref::<ApiError>()
                    .is_some_and(|e| e.status == axum::http::StatusCode::NOT_FOUND);
                if not_found {
                    let _ = j.tx.try_send(last("gone", &self.ws, pos));
                } else {
                    tracing::warn!("live hub {}: {e:#}", self.ws);
                }
            }
        }
    }
}
