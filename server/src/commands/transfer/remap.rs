//! New IDs for a loaded workspace (docs/046). Every entity of the file gets a new UUIDv7;
//! the table old → new lives only while the file is loaded. IDs are found where they
//! are kept:
//!
//! - columns that link rows of the structure must find their row in the file;
//! - other text of the structure (JSON of blocks, targets, subjects like
//!   `position:<id>`) has every known ID replaced wherever it stands;
//! - record values are replaced by their field type: references, members, files.
//!
//! Members are not in a file: whatever named one names the member who loads it.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;

use crate::db::new_id;

/// The schema ID of an own table (docs/056): its collection ID without dashes.
static OWN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"own\.t([0-9a-f]{32})").expect("own schema pattern"));

static UUID: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}")
        .expect("UUID pattern")
});

/// Columns that link a row to another row of the file.
pub const LINKS: &[(&str, &str)] = &[
    ("sections", "parent_id"),
    ("collections", "section_id"),
    ("pages", "section_id"),
    ("forms", "collection_id"),
    ("positions", "parent_id"),
    ("rules", "section_id"),
    ("files", "collection_id"),
    ("files", "record_id"),
];

/// Columns that name a member.
pub const MEMBER_COLUMNS: &[(&str, &str)] = &[("rules", "enabled_by"), ("files", "uploaded_by")];

/// Columns kept as the user typed them.
pub const VERBATIM: &[&str] = &["name"];

pub struct Ids {
    map: HashMap<String, String>,
    /// The same, without dashes: what an own table's schema ID holds.
    plain: HashMap<String, String>,
    members: HashSet<String>,
    /// The member who loads the file.
    me: String,
}

impl Ids {
    pub fn new(members: &[String], me: &str) -> Self {
        Ids {
            map: HashMap::new(),
            plain: HashMap::new(),
            members: members.iter().cloned().collect(),
            me: me.to_string(),
        }
    }

    /// A new ID for an entity of the file; `None` if the file has the old one twice or it
    /// is not an ID.
    pub fn fresh(&mut self, old: &str) -> Option<String> {
        if !is_id(old) || self.map.contains_key(old) || self.members.contains(old) {
            return None;
        }
        let new = new_id();
        self.set(old, &new);
        Some(new)
    }

    /// Take a given new ID for an old one (the workspace's own).
    pub fn set(&mut self, old: &str, new: &str) {
        self.map.insert(old.to_string(), new.to_string());
        self.plain
            .insert(old.replace('-', ""), new.replace('-', ""));
    }

    pub fn get(&self, old: &str) -> Option<&str> {
        self.map.get(old).map(String::as_str)
    }

    pub fn member(&self) -> &str {
        &self.me
    }

    /// Every known ID in `s` replaced; anything else kept.
    pub fn text(&self, s: &str) -> String {
        let s = OWN.replace_all(s, |c: &regex::Captures| match self.plain.get(&c[1]) {
            Some(new) => format!("own.t{new}"),
            None => c[0].to_string(),
        });
        UUID.replace_all(&s, |c: &regex::Captures| {
            let old = &c[0];
            match self.map.get(old) {
                Some(new) => new.clone(),
                None if self.members.contains(old) => self.me.clone(),
                None => old.to_string(),
            }
        })
        .into_owned()
    }
}

/// A UUID in its canonical lowercase form.
pub fn is_id(s: &str) -> bool {
    s.len() == 36 && UUID.find(s).is_some_and(|m| m.len() == 36)
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "0193d2a4-7c1e-7b3a-9f00-3c2d1e0f4a5b";
    const M: &str = "0193d2a4-7c1e-7b3a-9f00-000000000001";
    const OTHER: &str = "0193d2a4-7c1e-7b3a-9f00-999999999999";

    #[test]
    fn known_ids_are_replaced_wherever_they_stand() {
        let mut ids = Ids::new(&[M.to_string()], "me");
        let new = ids.fresh(A).unwrap();
        assert!(ids.fresh(A).is_none(), "twice");
        assert!(ids.fresh(M).is_none(), "a member is not an entity");
        assert!(ids.fresh("x").is_none(), "not an ID");
        assert_eq!(
            ids.text(&format!("position:{A}")),
            format!("position:{new}")
        );
        let own = |id: &str| format!("own.t{}", id.replace('-', ""));
        assert_eq!(ids.text(&own(A)), own(&new), "an own table's schema");
        assert_eq!(
            ids.text(&format!("field:{A}:title")),
            format!("field:{new}:title")
        );
        assert_eq!(ids.text(&format!("member:{M}")), "member:me");
        assert_eq!(ids.text(OTHER), OTHER, "an unknown ID is kept");
        let blocks = format!(r#"[{{"targets":{{"t":"{A}"}},"by":"{M}"}}]"#);
        assert_eq!(
            ids.text(&blocks),
            format!(r#"[{{"targets":{{"t":"{new}"}},"by":"me"}}]"#)
        );
    }
}
