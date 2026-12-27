//! The rule runner (docs/021). It reads the journal, not the event bus: each workspace
//! keeps a mark "rules have read up to `seq`", moved in the same transaction as the rules'
//! own changes. After a restart nothing is lost and nothing runs twice. Events only wake
//! it up. Workspaces are independent; inside one, changes are read in order.

pub mod matching;
pub mod run;
pub mod steps;

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};
use tokio::sync::{broadcast, Notify};

use crate::commands::Env;
use crate::db::rules::{self as db_rules, RuleRow};
use crate::db::{changes, now_ms, Db};
use crate::events::{Bus, Event};
use crate::packages::own_logic::rule_of;
use run::{Cause, Ended};

/// Changes read in one transaction.
const BATCH: i64 = 200;

pub struct Runner {
    db: Arc<Db>,
    env: Env,
    bus: Arc<Bus>,
    dirty: Mutex<BTreeSet<String>>,
    wake: Notify,
}

impl Runner {
    pub fn start(db: Arc<Db>, env: Env, bus: Arc<Bus>) -> Arc<Self> {
        let runner = Arc::new(Runner {
            db,
            env,
            bus: bus.clone(),
            dirty: Mutex::default(),
            wake: Notify::new(),
        });
        tokio::spawn(listen(Arc::downgrade(&runner), bus.subscribe()));
        tokio::spawn(work(runner.clone()));
        runner
    }

    fn mark_dirty(&self, ws: &str) {
        self.dirty
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(ws.to_string());
        self.wake.notify_one();
    }

    fn take_dirty(&self) -> BTreeSet<String> {
        std::mem::take(&mut *self.dirty.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// Read a workspace's journal up to its end; publish what the rules changed.
    async fn catch_up(&self, ws: String) -> anyhow::Result<()> {
        loop {
            let env = self.env.clone();
            let id = ws.clone();
            let (events, more) = self.db.write(move |tx| read_batch(tx, &env, &id)).await?;
            self.bus.publish(events);
            if !more {
                return Ok(());
            }
        }
    }
}

/// Record changes wake the runner for their workspace; a lag means anything may be new.
async fn listen(runner: std::sync::Weak<Runner>, mut rx: broadcast::Receiver<Arc<Event>>) {
    loop {
        let got = rx.recv().await;
        let Some(runner) = runner.upgrade() else {
            return;
        };
        match got {
            Ok(e) if e.entity == "record" => runner.mark_dirty(&e.workspace_id),
            Ok(_) => {}
            Err(broadcast::error::RecvError::Lagged(_)) => {
                let db = runner.db.clone();
                if let Ok(list) = db.read(db_rules::behind).await {
                    list.iter().for_each(|ws| runner.mark_dirty(ws));
                }
            }
            Err(broadcast::error::RecvError::Closed) => return,
        }
    }
}

async fn work(runner: Arc<Runner>) {
    // After a restart: whatever was left unread.
    match runner.db.read(db_rules::behind).await {
        Ok(list) => list.iter().for_each(|ws| runner.mark_dirty(ws)),
        Err(e) => tracing::error!("rules: cannot read marks: {e:#}"),
    }
    loop {
        for ws in runner.take_dirty() {
            if let Err(e) = runner.catch_up(ws.clone()).await {
                tracing::error!("rules: workspace {ws}: {e:#}");
            }
        }
        runner.wake.notified().await;
    }
}

/// Rules of the workspace that answer events.
fn listening(env: &Env, rows: Vec<RuleRow>) -> Vec<RuleRow> {
    rows.into_iter()
        .filter(|r| rule_of(&env.reg, r).is_some_and(|rule| rule.on().is_some()))
        .collect()
}

/// Read the next changes after the mark and run the rules they set off. Returns the
/// events of the rules' changes and whether more is left to read.
pub(crate) fn read_batch(
    tx: &rusqlite::Transaction,
    env: &Env,
    ws: &str,
) -> anyhow::Result<(Vec<crate::events::Event>, bool)> {
    let (mark, last) = db_rules::marks(tx, ws)?;
    let mut rules = listening(env, db_rules::enabled(tx, ws)?);
    if rules.is_empty() || mark >= last {
        db_rules::set_mark(tx, ws, last)?;
        return Ok((Vec::new(), false));
    }
    let batch = changes::since(tx, ws, mark, BATCH)?;
    let mut events = Vec::new();
    for change in &batch {
        let mut stopped = Vec::new();
        for row in &rules {
            let Some(rule) = rule_of(&env.reg, row) else {
                continue;
            };
            let trigger = match matching::sets_off(tx, env, row, rule, change) {
                Ok(Some(t)) => t,
                Ok(None) => continue,
                Err(e) => {
                    tracing::warn!("rules: {} on change {}: {}", rule.id, change.seq, e.message);
                    continue;
                }
            };
            let cause = Cause::of(change);
            let now = now_ms();
            if let Ended::Stopped = run::run(
                tx,
                env,
                row,
                rule,
                Some(&trigger),
                &cause,
                0,
                now,
                &mut events,
            )? {
                stopped.push(row.id.clone());
            }
        }
        rules.retain(|r| !stopped.contains(&r.id));
        db_rules::set_mark(tx, ws, change.seq)?;
    }
    Ok((events, batch.len() as i64 == BATCH))
}
