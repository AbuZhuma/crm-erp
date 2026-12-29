//! What views, forms and page blocks are made of, with one check for each part. Package
//! files (views, forms, templates) and the blocks people put on section pages share these
//! shapes, so a setting means the same wherever it is written (docs/015).

use serde::{Deserialize, Serialize};

use crate::fields::{relative, Field, Op, Title};

/// Kinds of views the code can draw. A view file picks one; a package with code adds its
/// own here, like field types.
pub const VIEW_KINDS: &[&str] = &["core.table", "core.cards", FORM_KIND, NOTEBOOK_KIND];

/// A view kind that shows no records: a form that adds one (docs/056). Its block names no
/// columns, sort or filters; the form it shows is the block's `form`.
pub const FORM_KIND: &str = "core.form";
/// A view kind that shows one long text of every record one after another, parted by a
/// choice field (docs/091). Its block may show a table of another section.
pub const NOTEBOOK_KIND: &str = "core.notebook";
pub const MAX_COLUMNS: usize = 60;
pub const MAX_FILTERS: usize = 20;
pub const MAX_GROUPS: usize = 20;
pub const MAX_BLOCKS: usize = 20;
const MAX_LAYOUT_COLUMNS: u8 = 3;

/// Columns every record has besides its fields; the interface draws them.
pub const META_COLUMNS: &[&str] = &["@owner", "@created_at", "@updated_at"];
/// What every record can be sorted on besides its fields.
const COMMON_SORT: &[&str] = &["created_at", "updated_at"];

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Dir {
    Asc,
    Desc,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Sort {
    pub field: String,
    pub dir: Dir,
}

/// A filter as the list API takes it (`f.<field>=<op>:<value>`), the value as written
/// there: `true`, `2026-01-31`, a choice ID.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Filter {
    pub field: String,
    pub op: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
}

/// A block of a section page: a view over a collection, with settings of this place
/// over the view's own. In a template, `collection` is the template's key of one.
/// `form`: a package form or a form of the collection; `groups`: a form of the block's
/// own; neither means every field in order. A ready view placed on a page leaves its
/// settings here, over a view of the core (docs/070).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Block {
    pub view: String,
    pub collection: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub form: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub columns: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sort: Option<Sort>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filters: Option<Vec<Filter>>,
    /// Cards only: a choice field shown as the card's status.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub badge: Option<String>,
    /// Its own CSV format.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub export: Option<ExportFormat>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub groups: Option<Vec<Group>>,
    /// A notebook only: the long text it shows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// A notebook only: the choice field it is parted by.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_by: Option<String>,
}

/// A block of a page: a view over a collection, or a widget (docs/023). A widget block
/// is told by its `widget` or `def` key; pages saved before widgets read as views.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(untagged)]
pub enum PageBlock {
    View(Block),
    Widget(crate::metrics::widget::WidgetBlock),
}

impl<'de> Deserialize<'de> for PageBlock {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let raw = serde_json::Value::deserialize(d)?;
        // Picked by the key, so an error names what is wrong in the block it is.
        if raw.get("widget").is_some() || raw.get("def").is_some() {
            serde_json::from_value(raw)
                .map(PageBlock::Widget)
                .map_err(D::Error::custom)
        } else {
            serde_json::from_value(raw)
                .map(PageBlock::View)
                .map_err(D::Error::custom)
        }
    }
}

impl PageBlock {
    pub fn view(&self) -> Option<&Block> {
        match self {
            PageBlock::View(b) => Some(b),
            PageBlock::Widget(_) => None,
        }
    }
}

/// A CSV format a view offers besides the plain one (docs/023): its own columns, with or
/// without a header, and its separator. The dictionary's "for Anki" is one.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ExportFormat {
    pub title: crate::fields::I18n,
    pub columns: Vec<String>,
    #[serde(default = "yes")]
    pub header: bool,
    #[serde(default = "comma")]
    pub separator: String,
}

fn yes() -> bool {
    true
}

fn comma() -> String {
    ",".into()
}

/// Separators a CSV file may use.
pub const SEPARATORS: &[&str] = &[",", ";", "\t"];

/// A group of a form: a title and fields laid out in 1 to 3 columns.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Group {
    pub title: Title,
    #[serde(default = "one_column")]
    pub columns: u8,
    pub fields: Vec<String>,
}

fn one_column() -> u8 {
    1
}

/// The fields settings may name. Fields an interface declares are known by type only,
/// so filter values on them are not checked (`exact` is false).
pub struct Fields {
    pub list: Vec<Field>,
    pub exact: bool,
}

impl Fields {
    pub fn get(&self, id: &str) -> Option<&Field> {
        self.list.iter().find(|f| f.id() == id)
    }

    pub fn check_columns(&self, columns: &[String]) -> Result<(), String> {
        if columns.is_empty() || columns.len() > MAX_COLUMNS {
            return Err(format!("columns: 1 to {MAX_COLUMNS}"));
        }
        for (n, c) in columns.iter().enumerate() {
            if columns[..n].contains(c) {
                return Err(format!("column `{c}` is listed twice"));
            }
            if !META_COLUMNS.contains(&c.as_str()) && self.get(c).is_none() {
                return Err(format!("unknown column `{c}`"));
            }
        }
        Ok(())
    }

    pub fn check_sort(&self, sort: &Sort) -> Result<(), String> {
        if COMMON_SORT.contains(&sort.field.as_str()) || self.get(&sort.field).is_some() {
            Ok(())
        } else {
            Err(format!("sort: unknown field `{}`", sort.field))
        }
    }

    /// Filters of processes, actions, rules and widgets: fixed values only.
    pub fn check_filters(&self, filters: &[Filter]) -> Result<(), String> {
        self.filters_with(filters, false)
    }

    /// Filters of lists (views, page blocks): a value may also be a word that the list
    /// puts in for the reader, such as `today` (see [`crate::fields::relative`]).
    pub fn check_list_filters(&self, filters: &[Filter]) -> Result<(), String> {
        self.filters_with(filters, true)
    }

    fn filters_with(&self, filters: &[Filter], words: bool) -> Result<(), String> {
        if filters.len() > MAX_FILTERS {
            return Err(format!("at most {MAX_FILTERS} filters"));
        }
        for f in filters {
            let field = self
                .get(&f.field)
                .ok_or_else(|| format!("filter: unknown field `{}`", f.field))?;
            let ops = field.ty.ops();
            let op = Op::parse(&f.op)
                .filter(|op| ops.contains(op))
                .ok_or_else(|| {
                    let names: Vec<&str> = ops.iter().map(|o| o.name()).collect();
                    format!(
                        "filter on `{}`: op `{}` does not fit; ops: {}",
                        f.field,
                        f.op,
                        names.join(", ")
                    )
                })?;
            match (op.takes_value(), &f.value) {
                (true, None) => {
                    return Err(format!("filter on `{}`: `{}` needs a value", f.field, f.op))
                }
                (false, Some(_)) => {
                    return Err(format!(
                        "filter on `{}`: `{}` takes no value",
                        f.field, f.op
                    ))
                }
                (true, Some(v)) if words && relative::is_word(field, v) => {}
                (true, Some(v)) if self.exact => {
                    field
                        .ty
                        .filter(v)
                        .map_err(|e| format!("filter on `{}`: {}", f.field, e.message))?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// The badge of a card: a choice field.
    pub fn check_badge(&self, id: &str) -> Result<(), String> {
        match self.get(id) {
            Some(f) if f.def.type_id == "core.choice" => Ok(()),
            Some(_) => Err(format!("badge `{id}` must be a choice field")),
            None => Err(format!("badge: unknown field `{id}`")),
        }
    }

    /// The long text a notebook shows.
    pub fn check_text(&self, id: &str) -> Result<(), String> {
        match self.get(id) {
            Some(f) if f.def.type_id == "core.long_text" => Ok(()),
            Some(_) => Err(format!("text `{id}` must be a long text")),
            None => Err(format!("text: unknown field `{id}`")),
        }
    }

    /// The field a notebook is parted by.
    pub fn check_group_by(&self, id: &str) -> Result<(), String> {
        match self.get(id) {
            Some(f) if f.def.type_id == "core.choice" => Ok(()),
            Some(_) => Err(format!("group_by `{id}` must be a choice field")),
            None => Err(format!("group_by: unknown field `{id}`")),
        }
    }

    /// A CSV format of a view: known columns and a separator files take.
    pub fn check_export(&self, x: &ExportFormat) -> Result<(), String> {
        self.check_columns(&x.columns)
            .map_err(|e| format!("export: {e}"))?;
        if SEPARATORS.contains(&x.separator.as_str()) {
            Ok(())
        } else {
            Err("export: separator is `,`, `;` or a tab".into())
        }
    }

    /// Groups of a form: each field at most once in the whole form. Titles are checked by
    /// the caller: package forms need both languages, people write one text.
    pub fn check_groups(&self, groups: &[Group]) -> Result<(), String> {
        if groups.is_empty() || groups.len() > MAX_GROUPS {
            return Err(format!("groups: 1 to {MAX_GROUPS}"));
        }
        let mut seen: Vec<&str> = Vec::new();
        for (n, g) in groups.iter().enumerate() {
            let at = format!("group {}", n + 1);
            if !(1..=MAX_LAYOUT_COLUMNS).contains(&g.columns) {
                return Err(format!("{at}: columns 1 to {MAX_LAYOUT_COLUMNS}"));
            }
            if g.fields.is_empty() {
                return Err(format!("{at}: no fields"));
            }
            for f in &g.fields {
                if self.get(f).is_none() {
                    return Err(format!("{at}: unknown field `{f}`"));
                }
                if seen.contains(&f.as_str()) {
                    return Err(format!("{at}: field `{f}` is already in the form"));
                }
                seen.push(f);
            }
        }
        Ok(())
    }

    /// Settings a block puts over its view.
    pub fn check_block(&self, b: &Block) -> Result<(), String> {
        if let Some(c) = &b.columns {
            self.check_columns(c)?;
        }
        if let Some(s) = &b.sort {
            self.check_sort(s)?;
        }
        if let Some(f) = &b.filters {
            self.check_list_filters(f)?;
        }
        Ok(())
    }
}

impl Block {
    /// The block's records as list API parameters: its own sort and filters, or else its
    /// view's. The interface builds the same from the same rule.
    pub fn list_params(
        &self,
        view_sort: Option<&Sort>,
        view_filters: &[Filter],
    ) -> Vec<(String, String)> {
        let mut out = Vec::new();
        if let Some(s) = self.sort.as_ref().or(view_sort) {
            let sign = if s.dir == Dir::Desc { "-" } else { "" };
            out.push(("sort".to_string(), format!("{sign}{}", s.field)));
        }
        for f in self.filters.as_deref().unwrap_or(view_filters) {
            let value = match &f.value {
                Some(v) => format!("{}:{v}", f.op),
                None => f.op.clone(),
            };
            out.push((format!("f.{}", f.field), value));
        }
        out
    }
}
