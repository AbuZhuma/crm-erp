//! What access rules are made of, as plain data. The database layer fills [`Data`]; the
//! rest of this module only reads it.
//!
//! Objects, subjects and targets travel as short strings, in the API and in the database:
//! `workspace`, `section:<id>`, `collection:<id>`, `field:<collection>:<field>`;
//! `member:<id>`, `position:<id>`; `subtree:<position>`.

use serde::{Serialize, Serializer};
use std::collections::HashMap;
use std::fmt;

/// What a permission is given on.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Scope {
    Workspace,
    Section(String),
    Collection(String),
    /// A field of a collection: a schema field or a user field.
    Field(String, String),
}

/// Who a grant, a role or a visibility rule is for.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Subject {
    Member(String),
    Position(String),
}

/// Whose records a visibility rule is about.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    Member(String),
    /// People on exactly this position.
    Position(String),
    /// People on this position and on every position below it.
    Subtree(String),
}

fn split(s: &str) -> Option<(&str, &str)> {
    s.split_once(':').filter(|(_, rest)| !rest.is_empty())
}

impl Scope {
    pub fn parse(s: &str) -> Option<Scope> {
        if s == "workspace" {
            return Some(Scope::Workspace);
        }
        let (kind, rest) = split(s)?;
        match kind {
            "section" => Some(Scope::Section(rest.into())),
            "collection" => Some(Scope::Collection(rest.into())),
            "field" => {
                let (c, f) = split(rest)?;
                (!c.is_empty()).then(|| Scope::Field(c.into(), f.into()))
            }
            _ => None,
        }
    }

    /// How narrow: workspace 0, section 1, collection 2, field 3.
    pub fn level(&self) -> u8 {
        match self {
            Scope::Workspace => 0,
            Scope::Section(_) => 1,
            Scope::Collection(_) => 2,
            Scope::Field(..) => 3,
        }
    }
}

impl Subject {
    pub fn parse(s: &str) -> Option<Subject> {
        match split(s)? {
            ("member", id) => Some(Subject::Member(id.into())),
            ("position", id) => Some(Subject::Position(id.into())),
            _ => None,
        }
    }
}

impl Target {
    pub fn parse(s: &str) -> Option<Target> {
        match split(s)? {
            ("member", id) => Some(Target::Member(id.into())),
            ("position", id) => Some(Target::Position(id.into())),
            ("subtree", id) => Some(Target::Subtree(id.into())),
            _ => None,
        }
    }
}

impl fmt::Display for Scope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Scope::Workspace => f.write_str("workspace"),
            Scope::Section(id) => write!(f, "section:{id}"),
            Scope::Collection(id) => write!(f, "collection:{id}"),
            Scope::Field(c, x) => write!(f, "field:{c}:{x}"),
        }
    }
}

impl fmt::Display for Subject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Subject::Member(id) => write!(f, "member:{id}"),
            Subject::Position(id) => write!(f, "position:{id}"),
        }
    }
}

impl fmt::Display for Target {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Target::Member(id) => write!(f, "member:{id}"),
            Target::Position(id) => write!(f, "position:{id}"),
            Target::Subtree(id) => write!(f, "subtree:{id}"),
        }
    }
}

macro_rules! serialize_as_text {
    ($($t:ty),*) => {$(
        impl Serialize for $t {
            fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                s.collect_str(self)
            }
        }
    )*};
}
serialize_as_text!(Scope, Subject, Target);

#[derive(Clone, Debug, Default)]
pub struct MemberInfo {
    /// Only active members have rights; invited and former ones have none.
    pub active: bool,
    /// Live positions the member holds.
    pub positions: Vec<String>,
}

/// A point grant: allow or deny one permission on one object.
#[derive(Clone, Debug)]
pub struct Grant {
    pub id: String,
    pub subject: Subject,
    pub permission: String,
    pub scope: Scope,
    pub allow: bool,
}

/// A role given to a member or a position on an object.
#[derive(Clone, Debug)]
pub struct Assignment {
    pub id: String,
    pub role: String,
    pub subject: Subject,
    pub scope: Scope,
}

/// See (`allow`) or hide the records of `target`.
#[derive(Clone, Debug)]
pub struct Rule {
    pub id: String,
    pub subject: Subject,
    pub target: Target,
    pub allow: bool,
}

/// Everything about access in one workspace, as of one `access_version`.
#[derive(Clone, Debug, Default)]
pub struct Data {
    /// Member ID of the owner: may do everything, sees everyone.
    pub owner: String,
    pub members: HashMap<String, MemberInfo>,
    /// Live positions → parent.
    pub positions: HashMap<String, Option<String>>,
    /// Sections → parent; grants on a section reach its subsections.
    pub sections: HashMap<String, Option<String>>,
    /// Collections → section.
    pub collections: HashMap<String, String>,
    /// Live roles (from packages and of the workspace) → their permissions.
    pub roles: HashMap<String, Vec<String>>,
    pub assignments: Vec<Assignment>,
    pub grants: Vec<Grant>,
    pub rules: Vec<Rule>,
}
