//! Workspaces still on package schemas when the server starts leave them by themselves
//! (docs/076, part 4): those whose owners never pressed anything, and archived ones, which
//! the API only reads. Each moves in its own transaction, as its owner; one that cannot
//! move stays as it was and is told in the log, so the package tables stay too.

use std::sync::Arc;

use super::{run, Report};
use crate::commands::{Journal, Via};
use crate::db::{convert as sql, members, now_ms, Db};
use crate::packages::Registry;

/// How many workspaces moved, and how many could not.
pub async fn convert_left(db: &Arc<Db>, reg: &Arc<Registry>) -> anyhow::Result<(usize, usize)> {
    let (mut moved, mut stuck) = (0, 0);
    for ws in db.read(sql::on_packages).await? {
        let (id, reg) = (ws.clone(), reg.clone());
        match db.write(move |tx| one(tx, &reg, &id)).await {
            Ok(r) => {
                moved += 1;
                tracing::info!(
                    "workspace {ws} left the packages: {} tables, {} records, {} pages",
                    r.tables,
                    r.records,
                    r.pages
                );
            }
            Err(e) => {
                stuck += 1;
                tracing::error!("workspace {ws} stays on package schemas: {e:#}");
            }
        }
    }
    Ok((moved, stuck))
}

fn one(tx: &rusqlite::Transaction, reg: &Registry, ws: &str) -> anyhow::Result<Report> {
    let now = now_ms();
    let member = members::owner(tx, ws)?;
    let mut j = Journal::automatic(Via::Timer, format!("convert:{ws}"), now, None);
    run(tx, &mut j, reg, ws, &member).map_err(anyhow::Error::from)
}
