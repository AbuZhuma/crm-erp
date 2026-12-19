//! What a member may do (docs/006):
//!
//! 1. The owner may do everything.
//! 2. Of all grants that match the permission and the object, the most specific wins:
//!    first by subject (member, then position, then role), then by object (field,
//!    collection, section, workspace; a nearer section before its parents).
//! 3. At equal specificity, deny beats allow.
//! 4. Nothing matches: denied.
//!
//! [`Rights`] is the fast form: per permission and object, the strongest grant, so a check
//! walks the few objects above the target without touching the database. [`explain`]
//! (in `explain.rs`) takes the long way through every grant and must always agree with
//! it (tests).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use super::model::{Data, Scope, Subject};
use super::visibility::{self, Visible};

pub use super::explain::{explain, Explained};

pub(super) const BY_MEMBER: u8 = 3;
pub(super) const BY_POSITION: u8 = 2;
pub(super) const BY_ROLE: u8 = 1;
const COLLECTION_RANK: u32 = 1_000_000;
const FIELD_RANK: u32 = COLLECTION_RANK + 1;
/// Section chains are short; a longer one means broken data, not a deep tree.
const MAX_DEPTH: usize = 64;

/// Specificity of a matching grant; the greatest wins. `deny` is last, so at equal
/// specificity a deny is greater than an allow.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Rank {
    pub subject: u8,
    pub object: u32,
    pub deny: bool,
}

/// An object above (or at) the target, borrowed from the target or the snapshot.
#[derive(Clone, Copy, Debug)]
pub(super) enum At<'a> {
    Workspace,
    Section(&'a str),
    Collection(&'a str),
    Field(&'a str, &'a str),
}

impl At<'_> {
    pub(super) fn is(&self, scope: &Scope) -> bool {
        match (self, scope) {
            (At::Workspace, Scope::Workspace) => true,
            (At::Section(a), Scope::Section(b)) | (At::Collection(a), Scope::Collection(b)) => {
                a == b
            }
            (At::Field(c, f), Scope::Field(c2, f2)) => c == c2 && f == f2,
            _ => false,
        }
    }
}

/// Access data of a workspace with what is derived from it, and the rights of its
/// members, computed on first use.
pub struct Snapshot {
    pub version: i64,
    pub data: Data,
    section_depth: HashMap<String, u32>,
    /// Position → itself and its ancestors, nearest first.
    pub(super) position_up: HashMap<String, Vec<String>>,
    rights: Mutex<HashMap<String, Arc<Rights>>>,
}

fn chain_up(start: &str, parents: &HashMap<String, Option<String>>) -> Vec<String> {
    let mut out = vec![start.to_string()];
    let mut at = parents.get(start).cloned().flatten();
    while let Some(p) = at {
        if out.len() > MAX_DEPTH || out.contains(&p) {
            break;
        }
        at = parents.get(&p).cloned().flatten();
        out.push(p);
    }
    out
}

impl Snapshot {
    pub fn new(version: i64, data: Data) -> Self {
        let section_depth = data
            .sections
            .keys()
            .map(|s| (s.clone(), chain_up(s, &data.sections).len() as u32 - 1))
            .collect();
        let position_up = data
            .positions
            .keys()
            .map(|p| (p.clone(), chain_up(p, &data.positions)))
            .collect();
        Snapshot {
            version,
            data,
            section_depth,
            position_up,
            rights: Mutex::new(HashMap::new()),
        }
    }

    /// The rights of a member, computed once per snapshot.
    pub fn rights(&self, member: &str) -> Arc<Rights> {
        let mut cache = self.rights.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(r) = cache.get(member) {
            return r.clone();
        }
        let r = Arc::new(compute(self, member));
        cache.insert(member.to_string(), r.clone());
        r
    }

    /// Call `f` for the target and every object above it, with its object rank.
    pub(super) fn walk<'a>(&'a self, scope: &'a Scope, mut f: impl FnMut(At<'a>, u32)) {
        let mut section: Option<&'a str> = None;
        match scope {
            Scope::Field(c, x) => {
                f(At::Field(c, x), FIELD_RANK);
                f(At::Collection(c), COLLECTION_RANK);
                section = self.data.collections.get(c).map(String::as_str);
            }
            Scope::Collection(c) => {
                f(At::Collection(c), COLLECTION_RANK);
                section = self.data.collections.get(c).map(String::as_str);
            }
            Scope::Section(s) => section = Some(s),
            Scope::Workspace => {}
        }
        for _ in 0..MAX_DEPTH {
            let Some(s) = section else { break };
            f(
                At::Section(s),
                1 + self.section_depth.get(s).copied().unwrap_or(0),
            );
            section = self.data.sections.get(s).and_then(|p| p.as_deref());
        }
        f(At::Workspace, 0);
    }
}

#[derive(Clone, Copy)]
struct Best {
    subject: u8,
    deny: bool,
}

/// The strongest grant of one permission per object.
#[derive(Default)]
struct PerObject {
    workspace: Option<Best>,
    sections: HashMap<String, Best>,
    collections: HashMap<String, Best>,
    fields: HashMap<String, HashMap<String, Best>>,
}

impl PerObject {
    fn get(&self, at: At) -> Option<Best> {
        match at {
            At::Workspace => self.workspace,
            At::Section(s) => self.sections.get(s).copied(),
            At::Collection(c) => self.collections.get(c).copied(),
            At::Field(c, f) => self.fields.get(c).and_then(|m| m.get(f)).copied(),
        }
    }

    fn put(&mut self, scope: &Scope, b: Best) {
        let slot = match scope {
            Scope::Workspace => &mut self.workspace,
            Scope::Section(s) => return keep(self.sections.entry(s.clone()).or_insert(b), b),
            Scope::Collection(c) => return keep(self.collections.entry(c.clone()).or_insert(b), b),
            Scope::Field(c, f) => {
                let m = self.fields.entry(c.clone()).or_default();
                return keep(m.entry(f.clone()).or_insert(b), b);
            }
        };
        match slot {
            Some(old) => keep(old, b),
            None => *slot = Some(b),
        }
    }
}

fn keep(old: &mut Best, new: Best) {
    if (new.subject, new.deny) > (old.subject, old.deny) {
        *old = new;
    }
}

/// What one member may do and whose records they see.
pub struct Rights {
    pub member: String,
    pub owner: bool,
    pub active: bool,
    atoms: HashMap<String, PerObject>,
    pub visible: Visible,
    /// The visible members as a JSON list for SQL; `None` when everyone is visible.
    pub visible_json: Option<String>,
}

impl Rights {
    /// May the member use `atom` on `scope`?
    pub fn can(&self, snap: &Snapshot, atom: &str, scope: &Scope) -> bool {
        if self.owner {
            return true;
        }
        // A process step is also given by `process.<process>.*` and `process.*`; the
        // grants of all of them compete by the same rule.
        let mut best: Option<Rank> = None;
        for key in crate::process::granting(atom) {
            let Some(per) = self.atoms.get(&key) else {
                continue;
            };
            snap.walk(scope, |at, object| {
                if let Some(b) = per.get(at) {
                    let r = Rank {
                        subject: b.subject,
                        object,
                        deny: b.deny,
                    };
                    if best.is_none_or(|x| r > x) {
                        best = Some(r);
                    }
                }
            });
        }
        best.is_some_and(|r| !r.deny)
    }
}

/// How a subject relates to `member`: as the member, one of their positions, or not.
pub(super) fn subject_rank(s: &Subject, member: &str, positions: &[String]) -> Option<u8> {
    match s {
        Subject::Member(id) if id == member => Some(BY_MEMBER),
        Subject::Position(p) if positions.contains(p) => Some(BY_POSITION),
        _ => None,
    }
}

fn compute(snap: &Snapshot, member: &str) -> Rights {
    let d = &snap.data;
    let info = d.members.get(member);
    let active = info.is_some_and(|i| i.active);
    let owner = active && d.owner == member;
    let positions = info.map_or(&[][..], |i| &i.positions[..]);
    let mut atoms: HashMap<String, PerObject> = HashMap::new();
    if active && !owner {
        for g in &d.grants {
            if let Some(subject) = subject_rank(&g.subject, member, positions) {
                let b = Best {
                    subject,
                    deny: !g.allow,
                };
                atoms
                    .entry(g.permission.clone())
                    .or_default()
                    .put(&g.scope, b);
            }
        }
        for a in &d.assignments {
            if subject_rank(&a.subject, member, positions).is_none() {
                continue;
            }
            for p in d.roles.get(&a.role).into_iter().flatten() {
                let b = Best {
                    subject: BY_ROLE,
                    deny: false,
                };
                atoms.entry(p.clone()).or_default().put(&a.scope, b);
            }
        }
    }
    let visible = if owner {
        Visible::All
    } else if active {
        visibility::compute(snap, member)
    } else {
        Visible::nobody()
    };
    let visible_json = match &visible {
        Visible::All => None,
        Visible::Only(set) => {
            let mut list: Vec<&String> = set.iter().collect();
            list.sort();
            serde_json::to_string(&list).ok()
        }
    };
    Rights {
        member: member.to_string(),
        owner,
        active,
        atoms,
        visible,
        visible_json,
    }
}
