//! What a build holds (docs/072): a structure without records, people or journal, in the
//! rows a workspace file keeps (docs/046), or blocks of a page with the tables they need.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::commands::transfer::format::{FieldSig, Manifest, Structure};
use crate::db::transfer::Row;
use crate::views::PageBlock;

pub const FORMAT: &str = "crm-build";
/// The version of the format; a build keeps the one it was made in.
pub const VERSION: i64 = 1;

/// Kinds of builds and where each goes.
pub const SPACE: &str = "space";
pub const SECTION: &str = "section";
pub const BLOCKS: &str = "blocks";
/// Records for a section's tables, with a form asked at install (docs/079).
pub const DATA: &str = "data";
pub const KINDS: &[&str] = &[SPACE, SECTION, BLOCKS, DATA];

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Content {
    pub format: String,
    pub kind: String,
    /// The name of what it was made from.
    pub name: String,
    /// The workspace it was made in, and its members: what names them names the one who
    /// installs it.
    pub workspace: String,
    #[serde(default)]
    pub members: Vec<String>,
    /// Package schemas its tables use, with their fields as they were.
    #[serde(default)]
    pub schemas: BTreeMap<String, Vec<FieldSig>>,
    /// Space and section: table → rows, as in a workspace file.
    #[serde(default)]
    pub tables: BTreeMap<String, Vec<Row>>,
    /// Blocks: the blocks, and the tables they read.
    #[serde(default)]
    pub blocks: Vec<PageBlock>,
    #[serde(default)]
    pub slots: Vec<Slot>,
    /// Data: the records and the author's plan.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<super::data::Pack>,
}

/// A table blocks read: whoever installs them picks one of theirs with these fields.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Slot {
    /// The table's ID where the blocks were made; the blocks name it.
    pub collection: String,
    pub name: String,
    pub schema: String,
    /// A view block reads it, so it must be in the page's section.
    pub in_section: bool,
    pub fields: Vec<FieldSig>,
}

impl Content {
    /// The structure as a workspace file's, for its checks and its loading.
    pub fn split(self) -> (Manifest, Structure) {
        let m = Manifest {
            format: FORMAT.into(),
            version: 1,
            crm: crate::ASSET_VERSION.into(),
            exported_at: 0,
            name: self.name,
            files: false,
            packages: BTreeMap::new(),
            schemas: self.schemas,
            parts: Vec::new(),
        };
        let s = Structure {
            workspace: self.workspace,
            members: self.members,
            tables: self.tables,
        };
        (m, s)
    }
}
