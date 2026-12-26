//! The wiki (docs/004, docs/015): every package and detail as a page, built from the
//! registry and the wiki texts, never written separately. Here the pages are put
//! together as plain data; the templates only show them.

mod detail;
mod markdown;
mod metric_page;
mod process_page;
mod rule_page;
mod template_page;

pub use detail::page;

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
    pub title: String,
    pub ty: Link,
    pub marks: String,
}

pub struct Page {
    pub id: String,
    pub kind: &'static str,
    pub title: String,
    pub package: Option<Link>,
    /// Short label / value lines under the title: version, schema, kind.
    pub facts: Vec<(&'static str, Link)>,
    /// The wiki text as HTML, made safe by [`markdown::to_html`].
    pub body: String,
    pub fields: Vec<FieldRow>,
    pub lists: Vec<List>,
    /// A process's scheme as JSON for `wiki-graph.js`: the process and its state options.
    pub graph: Option<String>,
}

pub struct IndexPackage {
    /// The package id, for the anchor the package list on the left points to.
    pub id: String,
    pub link: Link,
    /// How many details the package has, shown in the package list.
    pub count: usize,
    pub description: String,
    pub lists: Vec<List>,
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

/// A detail's title: from its file, else its wiki heading (field types, view kinds).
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

/// Kinds of details in the order pages list them: (label of one, label of the group).
pub fn kinds(t: &Strings) -> [(&'static str, &'static str, &'static str); 16] {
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
        ("schema", t.wiki_kind_schema, t.wiki_group_schema),
        ("dataset", t.wiki_kind_dataset, t.wiki_group_dataset),
        ("view", t.wiki_kind_view, t.wiki_group_view),
        ("form", t.wiki_kind_form, t.wiki_group_form),
        ("space", t.wiki_kind_space, t.wiki_group_space),
        ("template", t.wiki_kind_template, t.wiki_group_template),
        ("process", t.wiki_kind_process, t.wiki_group_process),
        ("rule", t.wiki_kind_rule, t.wiki_group_rule),
        ("action", t.wiki_kind_action, t.wiki_group_action),
        ("metric", t.wiki_kind_metric, t.wiki_group_metric),
        ("widget", t.wiki_kind_widget, t.wiki_group_widget),
        ("role", t.wiki_kind_role, t.wiki_group_role),
    ]
}

/// IDs of every detail of a kind.
fn ids_of(reg: &Registry, kind: &str) -> Vec<String> {
    match kind {
        "field_type" => TYPES.iter().map(|(id, _)| id.to_string()).collect(),
        "view_kind" => VIEW_KINDS.iter().map(|id| id.to_string()).collect(),
        "widget_kind" => WIDGET_KINDS.iter().map(|(id, ..)| id.to_string()).collect(),
        "interface" => reg.interfaces.keys().cloned().collect(),
        "schema" => reg.schemas.keys().cloned().collect(),
        "dataset" => reg.datasets.keys().cloned().collect(),
        "view" => reg.views.keys().cloned().collect(),
        "form" => reg.forms.keys().cloned().collect(),
        "space" => reg.spaces.keys().cloned().collect(),
        "template" => reg.templates.keys().cloned().collect(),
        "process" => reg.processes.keys().cloned().collect(),
        "rule" => reg.rules.keys().cloned().collect(),
        "action" => reg.actions.keys().cloned().collect(),
        "metric" => reg.metrics.keys().cloned().collect(),
        "widget" => reg.widgets.keys().cloned().collect(),
        _ => reg.roles.keys().cloned().collect(),
    }
}

/// The kind of a detail ID, if it exists.
pub fn kind_of(reg: &Registry, id: &str) -> Option<&'static str> {
    if reg.packages.contains_key(id) {
        return Some("package");
    }
    [
        "field_type",
        "view_kind",
        "widget_kind",
        "interface",
        "schema",
        "dataset",
        "view",
        "form",
        "space",
        "template",
        "process",
        "rule",
        "action",
        "metric",
        "widget",
        "role",
    ]
    .into_iter()
    .find(|k| ids_of(reg, k).iter().any(|x| x == id))
}

/// Details of a package grouped by kind, each group a list of links.
pub fn package_lists(reg: &Registry, package: &str, t: &Strings) -> Vec<List> {
    kinds(t)
        .into_iter()
        .filter_map(|(kind, _, group)| {
            let items: Vec<Link> = ids_of(reg, kind)
                .iter()
                .filter(|id| package_of(id) == package)
                .map(|id| link(reg, id, t.code))
                .collect();
            (!items.is_empty()).then(|| List {
                heading: group.to_string(),
                items,
            })
        })
        .collect()
}

/// `/wiki`: every package with its details.
pub fn index(reg: &Registry, t: &Strings) -> Vec<IndexPackage> {
    reg.packages
        .values()
        .map(|p| {
            let lists = package_lists(reg, &p.id, t);
            IndexPackage {
                id: p.id.clone(),
                link: Link {
                    href: format!("/wiki/{}", p.id),
                    text: text(&p.title, t.code).to_string(),
                    note: format!("{} {}", p.id, p.version),
                },
                description: text(&p.description, t.code).to_string(),
                count: lists.iter().map(|l| l.items.len()).sum(),
                lists,
            }
        })
        .collect()
}
