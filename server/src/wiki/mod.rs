//! The wiki (docs/004, docs/015, docs/066): the details of the core — field types, view
//! and widget kinds, the interfaces the code reads, the parts of the process and rule
//! engines, buttons and permission atoms. Ready-made things built from them (schemas,
//! templates, processes…) are not here. Pages are put together as plain data; the
//! templates only show them.

mod detail;
mod engine;
mod markdown;

pub use detail::page;
pub use engine::ENGINE;

use crate::fields::{I18n, TYPES};
use crate::i18n::Strings;
use crate::metrics::widget::WIDGET_KINDS;
use crate::packages::registry::package_of;
use crate::packages::Registry;
use crate::views::VIEW_KINDS;

/// A line of a list: a link (or plain text when `href` is empty) and a note after it.
pub struct Link {
    pub href: String,
    pub text: String,
    pub note: String,
}

/// A titled list on a page.
pub struct List {
    pub heading: String,
    pub items: Vec<Link>,
}

pub struct FieldRow {
    pub id: String,
    pub ty: Link,
}

pub struct Page {
    pub id: String,
    pub kind: &'static str,
    pub title: String,
    /// The group of the index the detail belongs to, for the crumbs.
    pub group: Link,
    /// The wiki text as HTML, made safe by [`markdown::to_html`].
    pub body: String,
    pub fields: Vec<FieldRow>,
    pub lists: Vec<List>,
}

/// A group of the index: its details as one list.
pub struct IndexGroup {
    pub id: &'static str,
    pub title: &'static str,
    pub items: Vec<Link>,
}

fn text<'a>(t: &'a I18n, lang: &str) -> &'a str {
    t.get(lang)
}

/// The first `# heading` of a wiki text.
fn heading(text: &str) -> &str {
    text.lines()
        .next()
        .unwrap_or_default()
        .trim_start_matches('#')
        .trim()
}

/// A detail's title: from its file (interfaces), else its wiki heading.
pub fn title(reg: &Registry, id: &str, lang: &str) -> String {
    if let Some(t) = reg.title(id) {
        return text(t, lang).to_string();
    }
    match reg.wiki.get(id) {
        Some(w) => heading(text(w, lang)).to_string(),
        None => id.to_string(),
    }
}

pub fn link(reg: &Registry, id: &str, lang: &str) -> Link {
    Link {
        href: format!("/wiki/{id}"),
        text: title(reg, id, lang),
        note: id.to_string(),
    }
}

pub fn plain(text: impl Into<String>) -> Link {
    Link {
        href: String::new(),
        text: text.into(),
        note: String::new(),
    }
}

/// Groups of details in the order the index shows them: (id, label of one, label of the
/// group).
pub fn kinds(t: &Strings) -> [(&'static str, &'static str, &'static str); 8] {
    [
        (
            "field_type",
            t.wiki_kind_field_type,
            t.wiki_group_field_type,
        ),
        ("view_kind", t.wiki_kind_view_kind, t.wiki_group_view_kind),
        (
            "widget_kind",
            t.wiki_kind_widget_kind,
            t.wiki_group_widget_kind,
        ),
        ("interface", t.wiki_kind_interface, t.wiki_group_interface),
        ("process", t.wiki_kind_process, t.wiki_group_process),
        ("rule", t.wiki_kind_rule, t.wiki_group_rule),
        ("action", t.wiki_kind_action, t.wiki_group_action),
        ("access", t.wiki_kind_access, t.wiki_group_access),
    ]
}

/// An interface is a detail of the core when the code reads it: it belongs to `core` or
/// to a package whose widget kinds are code. Other interfaces are agreements of packages.
pub fn core_interface(id: &str) -> bool {
    let package = package_of(id);
    package == "core" || WIDGET_KINDS.iter().any(|(k, ..)| package_of(k) == package)
}

/// IDs of every detail of a group.
fn ids_of(reg: &Registry, kind: &str) -> Vec<String> {
    match kind {
        "field_type" => TYPES.iter().map(|(id, _)| id.to_string()).collect(),
        "view_kind" => VIEW_KINDS.iter().map(|id| id.to_string()).collect(),
        "widget_kind" => WIDGET_KINDS.iter().map(|(id, ..)| id.to_string()).collect(),
        "interface" => reg
            .interfaces
            .keys()
            .filter(|id| core_interface(id))
            .cloned()
            .collect(),
        group => ENGINE
            .iter()
            .filter(|(_, g)| *g == group)
            .map(|(id, _)| id.to_string())
            .collect(),
    }
}

/// The group of a detail ID, if it is one.
pub fn kind_of(reg: &Registry, id: &str) -> Option<&'static str> {
    [
        "field_type",
        "view_kind",
        "widget_kind",
        "interface",
        "process",
        "rule",
        "action",
        "access",
    ]
    .into_iter()
    .find(|k| ids_of(reg, k).iter().any(|x| x == id))
}

/// `/wiki`: every group with its details.
pub fn index(reg: &Registry, t: &Strings) -> Vec<IndexGroup> {
    kinds(t)
        .into_iter()
        .map(|(id, _, title)| IndexGroup {
            id,
            title,
            items: ids_of(reg, id)
                .iter()
                .map(|x| link(reg, x, t.code))
                .collect(),
        })
        .collect()
}
