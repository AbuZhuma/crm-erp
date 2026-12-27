//! Own processes, actions and rules (docs/058): made in a workspace instead of a package
//! file. Each is kept as the JSON of the same file a package would have, and read by the
//! same code into the same detail, so the engines take both alike. Checks see the
//! workspace's own tables and processes through [`Workspace`].

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{json, Value as Json};
use std::collections::BTreeMap;
use std::sync::Arc;

use super::manifest::{ActionFile, ProcessFile, RuleFile};
use super::registry::{Registry, Schema};
use super::world::World;
use crate::db::collections::Collection;
use crate::fields::{Field, I18n};
use crate::process::action::ActionDef;
use crate::process::rule::Rule;
use crate::process::Process;
use crate::views::Fields;

/// The package an own detail is said to come from.
pub const PACKAGE: &str = "own";
pub const PROCESS_PREFIX: &str = "own.p";
pub const ACTION_PREFIX: &str = "own.a";
pub const RULE_PREFIX: &str = "own.r";

/// A fresh ID of an own detail: the prefix and a new ID without dashes.
pub fn new_id(prefix: &str) -> String {
    format!("{prefix}{}", crate::db::new_id().replace('-', ""))
}

/// Is `id` an ID [`new_id`] gives with `prefix`?
pub fn is_own_id(id: &str, prefix: &str) -> bool {
    id.strip_prefix(prefix)
        .is_some_and(|hex| hex.len() == 32 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// A detail read from the JSON of its file.
pub trait FromFile: Sized {
    fn from_file(file: Json) -> Result<Self, String>;
    /// As the catalog shows a package detail of the kind, so the interface reads both
    /// alike.
    fn shown(&self) -> Json;
}

const MAX_TITLE: usize = 200;

/// A title of an own detail: both languages, neither empty nor long.
fn title_ok(t: &I18n, what: &str) -> Result<(), String> {
    let ok = |s: &str| !s.trim().is_empty() && s.chars().count() <= MAX_TITLE;
    if ok(&t.ru) && ok(&t.en) {
        Ok(())
    } else {
        Err(format!(
            "{what}: `ru` and `en`, 1 to {MAX_TITLE} characters"
        ))
    }
}

fn parse<T: serde::de::DeserializeOwned>(file: Json) -> Result<T, String> {
    serde_json::from_value(file).map_err(|e| e.to_string())
}

impl FromFile for Process {
    fn from_file(file: Json) -> Result<Self, String> {
        let f: ProcessFile = parse(file)?;
        title_ok(&f.title, "title")?;
        for t in &f.transitions {
            title_ok(&t.title, &format!("transition `{}`: title", t.id))?;
        }
        super::processes::from_file(PACKAGE, f)
    }

    fn shown(&self) -> Json {
        crate::catalog::process_json(self)
    }
}

impl FromFile for Rule {
    fn from_file(file: Json) -> Result<Self, String> {
        let f: RuleFile = parse(file)?;
        title_ok(&f.title, "title")?;
        super::rules::from_file(PACKAGE, f)
    }

    fn shown(&self) -> Json {
        crate::catalog::with_kind(self, "rule")
    }
}

impl FromFile for ActionDef {
    fn from_file(file: Json) -> Result<Self, String> {
        let f: ActionFile = parse(file)?;
        title_ok(&f.title, "title")?;
        if let Some(c) = &f.confirm {
            title_ok(c, "confirm")?;
        }
        super::actions::from_file(PACKAGE, f)
    }

    fn shown(&self) -> Json {
        crate::catalog::with_kind(self, "action")
    }
}

/// An own detail: its file as written, and what it means. Stored and sent as
/// `{file, def}`; `def` is what the catalog shows for a package detail of the kind, so
/// the interface reads both alike. Only `file` is read back.
#[derive(Clone, Debug)]
pub struct OwnDef<T> {
    pub file: Json,
    /// `None` if the file no longer reads (a newer server changed the format): the
    /// detail then acts as if it were gone, like a package detail that was removed.
    pub def: Option<Arc<T>>,
}

impl<T: FromFile> OwnDef<T> {
    pub fn read(file: Json) -> Result<Self, String> {
        let def = T::from_file(file.clone())?;
        Ok(OwnDef {
            file,
            def: Some(Arc::new(def)),
        })
    }
}

impl<T> OwnDef<T> {
    pub fn get(&self) -> Option<&T> {
        self.def.as_deref()
    }
}

impl<T> PartialEq for OwnDef<T> {
    fn eq(&self, other: &Self) -> bool {
        self.file == other.file
    }
}

impl<T: FromFile> Serialize for OwnDef<T> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let def = self.def.as_deref().map(T::shown);
        json!({ "file": self.file, "def": def }).serialize(s)
    }
}

impl<'de, T: FromFile> Deserialize<'de> for OwnDef<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Stored {
            file: Json,
        }
        let Stored { file } = Stored::deserialize(d)?;
        let def = match T::from_file(file.clone()) {
            Ok(def) => Some(Arc::new(def)),
            Err(e) => {
                tracing::error!("own detail no longer reads: {e}");
                None
            }
        };
        Ok(OwnDef { file, def })
    }
}

/// What the checks see in a workspace: the packages, plus its own tables and processes.
pub struct Workspace<'a> {
    reg: &'a Registry,
    schemas: BTreeMap<String, Arc<Schema>>,
    processes: BTreeMap<String, Arc<Process>>,
}

impl<'a> Workspace<'a> {
    /// `collections`: every collection of the workspace, archived ones too.
    pub fn new(reg: &'a Registry, collections: &[Collection]) -> Self {
        let mut schemas = BTreeMap::new();
        let mut processes = BTreeMap::new();
        for c in collections {
            if c.own.is_some() {
                if let Some(s) = super::own::schema_of(reg, c) {
                    schemas.insert(c.schema_id.clone(), s);
                }
            }
            for a in &c.processes {
                if let Some(p) = a.def.as_ref().and_then(|d| d.def.clone()) {
                    processes.insert(a.process.clone(), p);
                }
            }
        }
        Workspace {
            reg,
            schemas,
            processes,
        }
    }

    /// The same workspace with one own table in another shape: is everything that reads
    /// it still right? (docs/058, a field in use.)
    pub fn with_schema(mut self, schema: Arc<Schema>) -> Self {
        self.schemas.insert(schema.id.clone(), schema);
        self
    }

    /// The same workspace with an own process as it is about to be, or without it.
    pub fn with_process(mut self, id: &str, p: Option<Arc<Process>>) -> Self {
        match p {
            Some(p) => self.processes.insert(id.to_string(), p),
            None => self.processes.remove(id),
        };
        self
    }
}

impl World for Workspace<'_> {
    fn fields_of(&self, target: &str) -> Option<Fields> {
        let Some(s) = self.schemas.get(target) else {
            return self.reg.fields_of(target);
        };
        let list = s
            .fields
            .iter()
            .filter_map(|f| Field::new(f.def.clone()).ok())
            .collect();
        Some(Fields { list, exact: true })
    }

    fn fits(&self, schema: &str, target: &str) -> bool {
        self.reg.fits(schema, target)
    }

    fn process(&self, id: &str) -> Option<&Process> {
        match self.processes.get(id) {
            Some(p) => Some(p),
            None => self.reg.processes.get(id),
        }
    }

    fn target_problem(&self, _package: &str, target: &str) -> Option<String> {
        let known = self.schemas.contains_key(target)
            || self.reg.schemas.contains_key(target)
            || self.reg.interfaces.contains_key(target);
        (!known).then(|| format!("requires unknown `{target}`"))
    }

    /// A workspace may use every package.
    fn visible(&self, _package: &str, _id: &str) -> bool {
        true
    }

    fn all_options_are_states(&self) -> bool {
        false
    }

    fn schemas_fitting(&self, target: &str) -> Vec<Arc<Schema>> {
        match self.schemas.get(target) {
            Some(s) => vec![s.clone()],
            None => self
                .reg
                .schemas_fitting(target)
                .into_iter()
                .cloned()
                .collect(),
        }
    }
}

/// The process an attachment means: its own definition, or the package's.
pub fn process_of<'a>(
    reg: &'a Registry,
    a: &'a crate::db::collections::Attached,
) -> Option<&'a Process> {
    match &a.def {
        Some(d) => d.get(),
        None => reg.processes.get(&a.process),
    }
}

/// The action an attachment means: its own definition, or the package's.
pub fn action_of<'a>(
    reg: &'a Registry,
    a: &'a crate::db::collections::AttachedAction,
) -> Option<&'a ActionDef> {
    match &a.def {
        Some(d) => d.get(),
        None => reg.actions.get(&a.action),
    }
}

/// The rule a row of a section means: its own definition, or the package's.
pub fn rule_of<'a>(reg: &'a Registry, row: &'a crate::db::rules::RuleRow) -> Option<&'a Rule> {
    match &row.def {
        Some(d) => d.get(),
        None => reg.rules.get(&row.rule),
    }
}
