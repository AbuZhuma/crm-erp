//! Why a member may or may not do something: every matching grant, the strongest
//! first. The long way round of [`Rights`](super::Rights); tests check they agree.

use serde::Serialize;

use super::model::{Scope, Subject};
use super::rights::{subject_rank, Rank, Snapshot, BY_MEMBER, BY_POSITION, BY_ROLE};

/// A grant that matched, as `explain` shows it.
#[derive(Clone, Debug, Serialize)]
pub struct Candidate {
    pub allow: bool,
    /// The object the grant is on: the target or one above it.
    pub scope: Scope,
    /// The grant's subject: the member or one of their positions.
    pub subject: Subject,
    /// `member`, `position` or `role`: what made it this specific.
    pub by: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grant: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assignment: Option<String>,
    #[serde(skip)]
    pub rank: Rank,
}

#[derive(Debug, Serialize)]
pub struct Explained {
    pub allowed: bool,
    /// `owner`, `inactive`, `grant` (the winner decided) or `nothing` (no grant matched).
    pub reason: &'static str,
    pub winner: Option<Candidate>,
    /// Every matching grant, the strongest first.
    pub candidates: Vec<Candidate>,
}

/// Why `member` may or may not use `atom` on `scope`.
pub fn explain(snap: &Snapshot, member: &str, atom: &str, scope: &Scope) -> Explained {
    let d = &snap.data;
    let info = d.members.get(member);
    let done = |allowed, reason| Explained {
        allowed,
        reason,
        winner: None,
        candidates: Vec::new(),
    };
    if !info.is_some_and(|i| i.active) {
        return done(false, "inactive");
    }
    if d.owner == member {
        return done(true, "owner");
    }
    let positions = info.map_or(&[][..], |i| &i.positions[..]);
    let mut above = Vec::new();
    snap.walk(scope, |at, object| above.push((at, object)));
    let object_of = |s: &Scope| above.iter().find(|(at, _)| at.is(s)).map(|(_, o)| *o);
    let by_name = |r: u8| match r {
        BY_MEMBER => "member",
        BY_POSITION => "position",
        _ => "role",
    };
    let mut candidates = Vec::new();
    for g in d
        .grants
        .iter()
        .filter(|g| crate::process::covers(&g.permission, atom))
    {
        let (Some(subject), Some(object)) = (
            subject_rank(&g.subject, member, positions),
            object_of(&g.scope),
        ) else {
            continue;
        };
        candidates.push(Candidate {
            allow: g.allow,
            scope: g.scope.clone(),
            subject: g.subject.clone(),
            by: by_name(subject),
            grant: Some(g.id.clone()),
            role: None,
            assignment: None,
            rank: Rank {
                subject,
                object,
                deny: !g.allow,
            },
        });
    }
    for a in &d.assignments {
        let has = d
            .roles
            .get(&a.role)
            .is_some_and(|p| p.iter().any(|x| crate::process::covers(x, atom)));
        let (true, Some(_), Some(object)) = (
            has,
            subject_rank(&a.subject, member, positions),
            object_of(&a.scope),
        ) else {
            continue;
        };
        candidates.push(Candidate {
            allow: true,
            scope: a.scope.clone(),
            subject: a.subject.clone(),
            by: "role",
            grant: None,
            role: Some(a.role.clone()),
            assignment: Some(a.id.clone()),
            rank: Rank {
                subject: BY_ROLE,
                object,
                deny: false,
            },
        });
    }
    candidates.sort_by_key(|c| std::cmp::Reverse(c.rank));
    let winner = candidates.first().cloned();
    Explained {
        allowed: winner.as_ref().is_some_and(|w| w.allow),
        reason: if winner.is_some() { "grant" } else { "nothing" },
        winner,
        candidates,
    }
}
