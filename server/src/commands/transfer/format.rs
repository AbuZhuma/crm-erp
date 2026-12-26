//! What a workspace file (`.crm`, docs/046) holds. It is a zip archive:
//!
//! - `manifest.json`: the format and its version, the packages and the fields of every
//!   schema used, and each part with its size and SHA-256;
//! - `structure.json`: sections, collections, pages, forms, positions, roles, access,
//!   rules and descriptions of files, as rows of their tables;
//! - `records/<n>.jsonl`: the records of one collection, one per line;
//! - `files/<n>`: the bytes of one file.
//!
//! Times are milliseconds since the Unix epoch, UTC, as the database keeps them.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value as Json};

use crate::db::transfer::Row;

pub const FORMAT: &str = "crm-workspace";
pub const VERSION: u32 = 1;
pub const MANIFEST: &str = "manifest.json";
pub const STRUCTURE: &str = "structure.json";

/// Limits of reading a file: a bad or hostile one stops at them.
pub const MAX_MANIFEST: u64 = 32 << 20;
pub const MAX_STRUCTURE: u64 = 64 << 20;
pub const MAX_LINE: u64 = 4 << 20;
pub const MAX_PARTS: usize = 100_000;
/// All parts together, unpacked, at most this many times the file itself.
pub const MAX_RATIO: u64 = 50;
/// Problems listed in a refusal at most; the rest are counted.
pub const MAX_PROBLEMS: usize = 50;

pub fn records_part(n: usize) -> String {
    format!("records/{n}.jsonl")
}

pub fn file_part(n: usize) -> String {
    format!("files/{n}")
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub format: String,
    pub version: u32,
    /// The version of crm that wrote it.
    pub crm: String,
    pub exported_at: i64,
    pub name: String,
    /// Whether the bytes of files are inside.
    pub files: bool,
    /// Package ID → version.
    pub packages: BTreeMap<String, String>,
    /// Schema ID → its fields as they were.
    pub schemas: BTreeMap<String, Vec<FieldSig>>,
    pub parts: Vec<Part>,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct FieldSig {
    pub id: String,
    #[serde(rename = "type")]
    pub type_id: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    pub name: String,
    /// Bytes, unpacked.
    pub size: u64,
    pub sha256: String,
    /// Records parts: the collection and how many records.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collection: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub records: Option<u64>,
    /// File parts: the file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Structure {
    /// The workspace's own ID.
    pub workspace: String,
    /// IDs of its members: values that name them go to whoever loads the file.
    pub members: Vec<String>,
    /// Table → rows, without `workspace_id`.
    pub tables: BTreeMap<String, Vec<Row>>,
}

/// One record, a line of a records part.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Line {
    pub id: String,
    pub created_at: i64,
    pub updated_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deleted_at: Option<i64>,
    pub fields: Map<String, Json>,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Json>,
}

/// What a refusal lists: where, and what is wrong.
#[derive(Default)]
pub struct Problems {
    list: Vec<String>,
    more: usize,
}

impl Problems {
    pub fn add(&mut self, at: impl std::fmt::Display, what: impl std::fmt::Display) {
        if self.list.len() < MAX_PROBLEMS {
            self.list.push(format!("{at}: {what}"));
        } else {
            self.more += 1;
        }
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// The refusal: `invalid_file` with the list in `details.problems`.
    pub fn into_error(self) -> crate::error::ApiError {
        let mut list = self.list;
        if self.more > 0 {
            list.push(format!("and {} more", self.more));
        }
        crate::error::ApiError::invalid(
            "invalid_file",
            "The file cannot be loaded; nothing was changed.",
        )
        .details(serde_json::json!({ "problems": list }))
    }
}
