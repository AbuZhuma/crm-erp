//! Whose records a member sees (docs/006, the second axis):
//!
//! - by default, the people on the member's positions and on every position below them,
//!   and the member themself; a member without a position sees only their own records;
//! - point rules change that: the most specific one wins, first by subject (the member,
//!   then a position), then by target (a member, a position, a subtree); at equal
//!   specificity hiding beats seeing; a matching rule beats the default;
//! - the owner sees everyone; nobody can hide a member from themself.

use serde::Serialize;
use std::collections::HashSet;

use super::model::{Rule, Subject, Target};
use super::rights::Snapshot;

const SUBJECT_MEMBER: u8 = 2;
const SUBJECT_POSITION: u8 = 1;
const TARGET_MEMBER: u8 = 3;
const TARGET_POSITION: u8 = 2;
const TARGET_SUBTREE: u8 = 1;

/// Members whose records are visible.
#[derive(Clone, Debug)]
pub enum Visible {
    All,
    Only(HashSet<String>),
}

impl Visible {
    pub fn nobody() -> Self {
        Visible::Only(HashSet::new())
    }

    pub fn sees(&self, member: &str) -> bool {
        match self {
            Visible::All => true,
            Visible::Only(set) => set.contains(member),
        }
    }
}

/// A rule that matched, as `explain` shows it.
#[derive(Clone, Debug, Serialize)]
pub struct RuleHit {
    pub rule: String,
    pub subject: Subject,
    pub target: Target,
    pub allow: bool,
    #[serde(skip)]
    rank: (u8, u8, bool),
}

#[derive(Debug, Serialize)]
pub struct Seen {
    pub visible: bool,
    /// `owner`, `self`, `inactive`, `rule` or `default`.
    pub reason: &'static str,
    /// What the hierarchy alone says.
    pub by_default: bool,
    pub winner: Option<RuleHit>,
    pub candidates: Vec<RuleHit>,
}

fn positions_of<'a>(snap: &'a Snapshot, member: &str) -> &'a [String] {
    snap.data
        .members
        .get(member)
        .map_or(&[][..], |m| &m.positions[..])
}

/// Is `other` on a position at or below one of `mine`?
fn below(snap: &Snapshot, mine: &[String], other: &[String]) -> bool {
    other.iter().any(|p| {
        snap.position_up
            .get(p)
            .is_some_and(|up| up.iter().any(|x| mine.contains(x)))
    })
}

fn target_rank(snap: &Snapshot, t: &Target, other: &str, theirs: &[String]) -> Option<u8> {
    match t {
        Target::Member(id) if id == other => Some(TARGET_MEMBER),
        Target::Position(p) if theirs.contains(p) => Some(TARGET_POSITION),
        Target::Subtree(p) if below(snap, std::slice::from_ref(p), theirs) => Some(TARGET_SUBTREE),
        _ => None,
    }
}

/// Rules whose subject is `viewer` or one of their positions, with the subject rank.
fn rules_for<'a>(snap: &'a Snapshot, viewer: &str, mine: &[String]) -> Vec<(u8, &'a Rule)> {
    snap.data
        .rules
        .iter()
        .filter_map(|r| match &r.subject {
            Subject::Member(id) if id == viewer => Some((SUBJECT_MEMBER, r)),
            Subject::Position(p) if mine.contains(p) => Some((SUBJECT_POSITION, r)),
            _ => None,
        })
        .collect()
}

fn hits(snap: &Snapshot, rules: &[(u8, &Rule)], other: &str) -> Vec<RuleHit> {
    let theirs = positions_of(snap, other);
    let mut out: Vec<RuleHit> = rules
        .iter()
        .filter_map(|(s, r)| {
            let t = target_rank(snap, &r.target, other, theirs)?;
            Some(RuleHit {
                rule: r.id.clone(),
                subject: r.subject.clone(),
                target: r.target.clone(),
                allow: r.allow,
                rank: (*s, t, !r.allow),
            })
        })
        .collect();
    out.sort_by_key(|h| std::cmp::Reverse(h.rank));
    out
}

/// Does `viewer` see the records of `other`, and why.
pub fn explain(snap: &Snapshot, viewer: &str, other: &str) -> Seen {
    let d = &snap.data;
    let plain = |visible, reason| Seen {
        visible,
        reason,
        by_default: visible,
        winner: None,
        candidates: Vec::new(),
    };
    if !d.members.get(viewer).is_some_and(|m| m.active) {
        return plain(false, "inactive");
    }
    if d.owner == viewer {
        return plain(true, "owner");
    }
    if viewer == other {
        return plain(true, "self");
    }
    let mine = positions_of(snap, viewer);
    let by_default = below(snap, mine, positions_of(snap, other));
    let candidates = hits(snap, &rules_for(snap, viewer, mine), other);
    let winner = candidates.first().cloned();
    Seen {
        visible: winner.as_ref().map_or(by_default, |w| w.allow),
        reason: if winner.is_some() { "rule" } else { "default" },
        by_default,
        winner,
        candidates,
    }
}

/// Everyone `viewer` sees; `All` when that is every member.
pub fn compute(snap: &Snapshot, viewer: &str) -> Visible {
    let mine = positions_of(snap, viewer);
    let rules = rules_for(snap, viewer, mine);
    let mut set = HashSet::new();
    for (other, info) in &snap.data.members {
        let seen = other == viewer
            || match hits(snap, &rules, other).first() {
                Some(w) => w.allow,
                None => below(snap, mine, &info.positions),
            };
        if seen {
            set.insert(other.clone());
        }
    }
    if set.len() == snap.data.members.len() {
        Visible::All
    } else {
        Visible::Only(set)
    }
}
