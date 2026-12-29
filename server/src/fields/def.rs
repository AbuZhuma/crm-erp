//! A field as written in a schema file or created by a user: ID, type, title, options.
//! Both come in as JSON objects (TOML is converted first), so one strict parser serves
//! both: an unknown key is an error.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value as Json};

/// Display text: both languages in package files, one plain text for things users name.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(untagged)]
pub enum Title {
    Both(I18n),
    Plain(String),
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct I18n {
    pub ru: String,
    pub en: String,
}

impl I18n {
    /// The text in `lang`; Russian unless English is asked for.
    pub fn get(&self, lang: &str) -> &str {
        if lang == "en" {
            &self.en
        } else {
            &self.ru
        }
    }
}

impl Title {
    pub fn get(&self, lang: &str) -> &str {
        match self {
            Title::Both(t) if lang == "en" => &t.en,
            Title::Both(t) => &t.ru,
            Title::Plain(s) => s,
        }
    }

    /// Package files must give both languages, neither empty.
    pub fn check_both(&self) -> Result<(), String> {
        match self {
            Title::Both(t) if !t.ru.trim().is_empty() && !t.en.trim().is_empty() => Ok(()),
            _ => Err("title needs non-empty `ru` and `en`".into()),
        }
    }
}

/// A choice option: `{ id = "high", title = { ru = "Высокий", en = "High" } }`.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    pub id: String,
    pub title: Title,
    /// In this state a deadline no longer burns (docs/034): «Сегодня» leaves it out.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub closed: bool,
}

/// Type options. Each type says which of them it accepts; any other set option is an error.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Options {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_len: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_len: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pattern: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<Json>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<Json>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub currencies: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<Choice>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    /// Choices: people may add their own values besides the options (docs/027).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub open: Option<bool>,
    /// Files: more than one (docs/034).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub multiple: Option<bool>,
    /// Files: kinds taken, such as `pdf` and `image`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accept: Option<Vec<String>>,
    /// Text: the value shown as a link made from this template, `{}` being the value
    /// (docs/068), such as `https://www.youtube.com/results?search_query={}`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    /// Long text: the notebook of the record's page, shown large and saved as one types
    /// (docs/081). One field of a table at most.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notebook: Option<bool>,
    /// Long text: a text to read, such as a lesson (docs/089). The record's page links to
    /// a page of its own showing it as Markdown, instead of printing it beside the fields.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reading: Option<bool>,
    /// Schema fields: the optional field of an implemented interface this field plays
    /// under another code (docs/068). Any type may have it, so it is not a type option.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
}

impl Options {
    fn set(&self) -> Vec<&'static str> {
        let mut set = Vec::new();
        let mut add = |name, present: bool| {
            if present {
                set.push(name);
            }
        };
        add("min_len", self.min_len.is_some());
        add("max_len", self.max_len.is_some());
        add("pattern", self.pattern.is_some());
        add("min", self.min.is_some());
        add("max", self.max.is_some());
        add("scale", self.scale.is_some());
        add("currencies", self.currencies.is_some());
        add("options", self.options.is_some());
        add("target", self.target.is_some());
        add("open", self.open.is_some());
        add("multiple", self.multiple.is_some());
        add("accept", self.accept.is_some());
        add("link", self.link.is_some());
        add("notebook", self.notebook.is_some());
        add("reading", self.reading.is_some());
        set
    }

    /// Refuse options the type does not use.
    pub fn allow(&self, allowed: &[&str]) -> Result<(), String> {
        match self.set().into_iter().find(|name| !allowed.contains(name)) {
            Some(name) => Err(format!("option `{name}` does not apply to this type")),
            None => Ok(()),
        }
    }
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct FieldDef {
    pub id: String,
    #[serde(rename = "type")]
    pub type_id: String,
    pub title: Title,
    pub required: bool,
    /// Schema fields only: keep an index for fast filters and sorting.
    pub index: bool,
    #[serde(flatten)]
    pub options: Options,
}

/// Names of the common columns of every schema table; no field may take them.
pub const RESERVED: &[&str] = &[
    "id",
    "workspace_id",
    "collection_id",
    "revision",
    "owner_member_id",
    "created_at",
    "created_by",
    "updated_at",
    "updated_by",
    "deleted_at",
    "extra",
];

/// `snake_case`, starts with a letter, at most 40 characters, no `__` (the separator in
/// table and column names).
pub fn name_ok(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some('a'..='z'))
        && name.len() <= 40
        && chars.all(|c| matches!(c, 'a'..='z' | '0'..='9' | '_'))
        && !name.contains("__")
        && !name.ends_with('_')
}

impl FieldDef {
    /// Parse a field object. `allow_index`: schema fields may ask for an index, user
    /// fields may not (their values live in JSON).
    pub fn from_json(mut map: Map<String, Json>, allow_index: bool) -> Result<Self, String> {
        let id = take_string(&mut map, "id")?;
        if !name_ok(&id) {
            return Err(format!(
                "field id `{id}`: use a-z, 0-9 and _, start with a letter, at most 40 characters"
            ));
        }
        if RESERVED.contains(&id.as_str()) {
            return Err(format!("field id `{id}` is reserved"));
        }
        let ctx = |e: String| format!("field `{id}`: {e}");
        let type_id = take_string(&mut map, "type").map_err(ctx)?;
        let title: Title = match map.remove("title") {
            Some(v) => serde_json::from_value(v).map_err(|e| ctx(format!("title: {e}")))?,
            None => return Err(ctx("`title` is missing".into())),
        };
        let required = take_bool(&mut map, "required").map_err(ctx)?;
        let index = take_bool(&mut map, "index").map_err(ctx)?;
        if index && !allow_index {
            return Err(ctx("`index` is not available here".into()));
        }
        let options: Options =
            serde_json::from_value(Json::Object(map)).map_err(|e| ctx(e.to_string()))?;
        let def = FieldDef {
            id: id.clone(),
            type_id,
            title,
            required,
            index,
            options,
        };
        super::build(&def.type_id, &def.options).map_err(ctx)?;
        Ok(def)
    }
}

fn take_string(map: &mut Map<String, Json>, key: &str) -> Result<String, String> {
    match map.remove(key) {
        Some(Json::String(s)) => Ok(s),
        Some(_) => Err(format!("`{key}` must be a string")),
        None => Err(format!("`{key}` is missing")),
    }
}

fn take_bool(map: &mut Map<String, Json>, key: &str) -> Result<bool, String> {
    match map.remove(key) {
        Some(Json::Bool(b)) => Ok(b),
        Some(_) => Err(format!("`{key}` must be true or false")),
        None => Ok(false),
    }
}
