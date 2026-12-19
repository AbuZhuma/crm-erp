//! What a command writes to the journal (docs/005): entries in its transaction, which
//! become events once it is committed.

use rusqlite::Connection;
use serde_json::Value as Json;

use super::Via;
use crate::db::{self, changes::Change};
use crate::events::Event;

/// One journal entry of a command.
pub struct Entry<'a> {
    pub entity: &'static str,
    pub entity_id: &'a str,
    pub collection_id: Option<&'a str>,
    pub op: &'static str,
    pub before: Option<Json>,
    pub after: Option<Json>,
}

/// What a command writes to the journal; becomes events after commit.
pub struct Journal {
    via: Via,
    command_id: Option<String>,
    pub now: i64,
    events: Vec<Event>,
    /// Added to the details of every entry: which rule made it and why (docs/021).
    tag: Option<Json>,
}

impl Journal {
    /// For a command of a request.
    pub(super) fn for_command(via: Via, command_id: Option<String>, now: i64) -> Self {
        Journal {
            via,
            command_id,
            now,
            events: Vec::new(),
            tag: None,
        }
    }

    /// For work the server does by itself, outside a request: rules and timed steps.
    pub fn automatic(via: Via, command_id: String, now: i64, tag: Option<Json>) -> Self {
        Journal {
            via,
            command_id: Some(command_id),
            now,
            events: Vec::new(),
            tag,
        }
    }

    /// Mark every entry from now on, as a rule's are: an action marks what it did.
    pub fn set_tag(&mut self, tag: Json) {
        self.tag = Some(tag);
    }

    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    /// Seqs of the entries written so far.
    pub fn seqs(&self) -> Vec<i64> {
        self.events.iter().map(|e| e.seq).collect()
    }

    pub fn record(
        &mut self,
        conn: &Connection,
        workspace_id: &str,
        member_id: &str,
        e: Entry,
    ) -> anyhow::Result<i64> {
        self.record_with(conn, workspace_id, member_id, e, None)
    }

    /// An entry with details beyond before and after (`changes.meta`).
    pub fn record_with(
        &mut self,
        conn: &Connection,
        workspace_id: &str,
        member_id: &str,
        e: Entry,
        meta: Option<Json>,
    ) -> anyhow::Result<i64> {
        let seq = db::workspaces::next_seq(conn, workspace_id)?;
        let meta = match (meta, &self.tag) {
            (Some(Json::Object(mut m)), Some(Json::Object(tag))) => {
                m.extend(tag.clone());
                Some(Json::Object(m))
            }
            (None, Some(tag)) => Some(tag.clone()),
            (meta, _) => meta,
        };
        let change = Change {
            seq,
            entity: e.entity,
            entity_id: e.entity_id.to_string(),
            collection_id: e.collection_id.map(str::to_string),
            op: e.op,
            before: e.before,
            after: e.after,
            actor: member_id.to_string(),
            via: self.via.name(),
            command_id: self.command_id.clone(),
            at: self.now,
            meta,
        };
        db::changes::append(conn, workspace_id, &change)?;
        self.events.push(Event {
            workspace_id: workspace_id.to_string(),
            seq,
            entity: change.entity,
            entity_id: change.entity_id,
            collection_id: change.collection_id,
            op: change.op,
        });
        Ok(seq)
    }
}
