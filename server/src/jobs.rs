//! The job runner (docs/021): one task sleeps until the earliest job is due, without
//! polling the database. Any committed change wakes it to look again, since a command may
//! have put an earlier job. Taking a job and doing its work is one transaction, so a job
//! is never done twice.

use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{broadcast, Notify};

use crate::commands::{transitions, Env, Journal, Via};
use crate::db::jobs::{self, Job, NewJob};
use crate::db::rules as db_rules;
use crate::db::{changes, now_ms, Db};
use crate::error::ApiError;
use crate::events::{Bus, Event};
use crate::rules::matching;
use crate::rules::run::{self, acting_as, Cause};

/// Jobs done in one transaction.
const BATCH: i64 = 50;
/// A timed step whose record is held is tried again so many times, a minute apart.
const STEP_TRIES: i64 = 3;

pub struct Runner {
    db: Arc<Db>,
    env: Env,
    bus: Arc<Bus>,
    wake: Notify,
}

impl Runner {
    pub fn start(db: Arc<Db>, env: Env, bus: Arc<Bus>) -> Arc<Self> {
        let runner = Arc::new(Runner {
            db,
            env,
            bus: bus.clone(),
            wake: Notify::new(),
        });
        tokio::spawn(listen(Arc::downgrade(&runner), bus.subscribe()));
        tokio::spawn(work(runner.clone()));
        runner
    }

    /// Look at the queue again: something may be due earlier, or the clock moved.
    pub fn wake(&self) {
        self.wake.notify_one();
    }
}

async fn listen(runner: std::sync::Weak<Runner>, mut rx: broadcast::Receiver<Arc<Event>>) {
    loop {
        let got = rx.recv().await;
        let Some(runner) = runner.upgrade() else {
            return;
        };
        match got {
            Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => runner.wake(),
            Err(broadcast::error::RecvError::Closed) => return,
        }
    }
}

async fn work(runner: Arc<Runner>) {
    loop {
        let next = match runner.db.read(jobs::next_due).await {
            Ok(n) => n,
            Err(e) => {
                tracing::error!("jobs: {e:#}");
                tokio::time::sleep(Duration::from_secs(5)).await;
                continue;
            }
        };
        let now = now_ms();
        match next {
            Some(due) if due <= now => {
                let env = runner.env.clone();
                match runner.db.write(move |tx| run_due(tx, &env, now)).await {
                    Ok(events) => runner.bus.publish(events),
                    Err(e) => {
                        tracing::error!("jobs: {e:#}");
                        tokio::time::sleep(Duration::from_secs(5)).await;
                    }
                }
            }
            Some(due) => {
                let wait = Duration::from_millis(u64::try_from(due - now).unwrap_or(0));
                tokio::select! {
                    _ = tokio::time::sleep(wait) => {}
                    _ = runner.wake.notified() => {}
                }
            }
            None => runner.wake.notified().await,
        }
    }
}

fn run_due(tx: &rusqlite::Transaction, env: &Env, now: i64) -> anyhow::Result<Vec<Event>> {
    let mut events = Vec::new();
    for job in jobs::due(tx, now, BATCH)? {
        if !jobs::take(tx, job.id)? {
            continue;
        }
        let done = match job.kind.as_str() {
            "schedule" => scheduled(tx, env, &job, now, &mut events),
            "retry" => retry(tx, env, &job, now, &mut events),
            "step" => timed_step(tx, env, &job, now, &mut events),
            other => {
                tracing::warn!("jobs: unknown kind {other}");
                Ok(())
            }
        };
        if let Err(e) = done {
            tracing::warn!("jobs: {} {}: {e:#}", job.kind, job.key);
        }
    }
    Ok(events)
}

fn str_of<'a>(job: &'a Job, key: &str) -> &'a str {
    job.payload
        .get(key)
        .and_then(|v| v.as_str())
        .unwrap_or_default()
}

/// A scheduled rule's time came: one run, then the next one is put in the queue.
fn scheduled(
    tx: &rusqlite::Connection,
    env: &Env,
    job: &Job,
    now: i64,
    events: &mut Vec<Event>,
) -> anyhow::Result<()> {
    let Some(row) = db_rules::get(tx, str_of(job, "rule"))?.filter(|r| r.enabled) else {
        return Ok(());
    };
    let Some(rule) = crate::packages::own_logic::rule_of(&env.reg, &row) else {
        return Ok(());
    };
    let cause = Cause {
        seq: None,
        chain: Vec::new(),
    };
    let ended = run::run(tx, env, &row, rule, None, &cause, 0, now, events)?;
    if !matches!(ended, run::Ended::Stopped) {
        crate::commands::timers::plan_schedule(tx, &env.reg, &row, now)?;
    }
    Ok(())
}

/// A rule found a record held: try the same change again.
fn retry(
    tx: &rusqlite::Connection,
    env: &Env,
    job: &Job,
    now: i64,
    events: &mut Vec<Event>,
) -> anyhow::Result<()> {
    let Some(row) = db_rules::get(tx, str_of(job, "rule"))?.filter(|r| r.enabled) else {
        return Ok(());
    };
    let Some(rule) = crate::packages::own_logic::rule_of(&env.reg, &row) else {
        return Ok(());
    };
    let seq = job
        .payload
        .get("seq")
        .and_then(|v| v.as_i64())
        .unwrap_or_default();
    let Some(change) = changes::get(tx, &row.workspace_id, seq)? else {
        return Ok(());
    };
    let Some(trigger) =
        matching::sets_off(tx, env, &row, rule, &change).map_err(|e| anyhow::anyhow!(e.message))?
    else {
        return Ok(());
    };
    let attempt = usize::try_from(job.attempts).unwrap_or(usize::MAX);
    run::run(
        tx,
        env,
        &row,
        rule,
        Some(&trigger),
        &Cause::of(&change),
        attempt,
        now,
        events,
    )?;
    Ok(())
}

/// A timed step of a process: as the member who attached it, if the record is still in
/// the state it entered. A held record is tried again a minute later, a few times.
fn timed_step(
    tx: &rusqlite::Connection,
    env: &Env,
    job: &Job,
    now: i64,
    events: &mut Vec<Event>,
) -> anyhow::Result<()> {
    let ws = job.workspace_id.as_str();
    let record = str_of(job, "record");
    let process = str_of(job, "process");
    let Some(coll) = crate::db::collections::get(tx, ws, str_of(job, "collection"))? else {
        return Ok(());
    };
    let Some(by) = coll
        .processes
        .iter()
        .find(|a| a.process == process)
        .map(|a| a.by.clone())
    else {
        return Ok(());
    };
    tx.execute_batch("SAVEPOINT timed_step")?;
    let mut j = Journal::automatic(Via::Timer, format!("step:{record}:{}", job.id), now, None);
    let step = (process, str_of(job, "transition"), str_of(job, "state"));
    let result: Result<bool, ApiError> = acting_as(tx, ws, &by, Via::Timer, now)
        .and_then(|caller| transitions::take_timed(tx, &mut j, env, &caller, (ws, record), step));
    match result {
        Ok(_) => {
            tx.execute_batch("RELEASE timed_step")?;
            events.extend(j.take_events());
        }
        Err(e) => {
            tx.execute_batch("ROLLBACK TO timed_step; RELEASE timed_step")?;
            if e.status == axum::http::StatusCode::LOCKED && job.attempts < STEP_TRIES {
                jobs::put(
                    tx,
                    &NewJob {
                        workspace_id: ws,
                        kind: "step",
                        key: &job.key,
                        due_at: now + 60_000,
                        payload: &job.payload,
                        attempts: job.attempts + 1,
                        now,
                    },
                )?;
            } else {
                tracing::warn!("jobs: timed step {} of {record}: {}", job.key, e.message);
            }
        }
    }
    Ok(())
}
