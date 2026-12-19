//! The page of one package or detail: its text, its fields, and its links to the rest —
//! what it gives, what it needs, what works with it, where it is used.

use super::{
    kind_of, kinds, link, markdown, package_lists, plain, title, FieldRow, Link, List, Page,
};
use crate::fields::type_ops;
use crate::i18n::Strings;
use crate::packages::registry::package_of;
use crate::packages::Registry;
use crate::views::Dir;

pub(super) fn push(lists: &mut Vec<List>, heading: &str, items: Vec<Link>) {
    if !items.is_empty() {
        lists.push(List {
            heading: heading.to_string(),
            items,
        });
    }
}

pub(super) fn links<'a>(
    reg: &Registry,
    ids: impl IntoIterator<Item = &'a String>,
    lang: &str,
) -> Vec<Link> {
    ids.into_iter().map(|id| link(reg, id, lang)).collect()
}

/// A field of `target` (a schema or interface) by its title, with the ID as the note.
pub(super) fn field(reg: &Registry, target: &str, id: &str, lang: &str) -> Link {
    let text = reg
        .schema(target)
        .and_then(|s| s.field(id))
        .map_or_else(|| id.to_string(), |f| f.def.title.get(lang).to_string());
    Link {
        href: String::new(),
        text,
        note: id.to_string(),
    }
}

pub fn page(reg: &Registry, id: &str, t: &Strings) -> Option<Page> {
    let kind = kind_of(reg, id)?;
    let lang = t.code;
    let label = match kind {
        "package" => t.wiki_kind_package,
        k => kinds(t).iter().find(|x| x.0 == k).map_or("", |x| x.1),
    };
    let mut p = Page {
        id: id.to_string(),
        kind: label,
        title: title(reg, id, lang),
        package: (kind != "package").then(|| link(reg, package_of(id), lang)),
        facts: Vec::new(),
        body: reg
            .wiki
            .get(id)
            .map(|w| markdown::to_html(w.get(lang)))
            .unwrap_or_default(),
        fields: Vec::new(),
        lists: Vec::new(),
        graph: None,
    };
    match kind {
        "package" => package(reg, id, t, &mut p),
        "field_type" => field_type(reg, id, t, &mut p),
        "view_kind" => {
            let views = reg
                .views
                .values()
                .filter(|v| v.view_kind == id)
                .map(|v| &v.id);
            push(&mut p.lists, t.wiki_group_view, links(reg, views, lang));
        }
        "interface" => interface(reg, id, t, &mut p),
        "schema" => schema(reg, id, t, &mut p),
        "dataset" => {
            let d = &reg.datasets[id];
            p.facts
                .push((t.wiki_kind_schema, link(reg, &d.schema, lang)));
            p.facts
                .push((t.wiki_records, plain(d.records.len().to_string())));
        }
        "view" => view(reg, id, t, &mut p),
        "form" => form(reg, id, t, &mut p),
        "template" => template(reg, id, t, &mut p),
        "process" => super::process_page::process(reg, id, t, &mut p),
        "rule" => super::rule_page::rule(reg, id, t, &mut p),
        "action" => super::rule_page::action(reg, id, t, &mut p),
        "widget_kind" => super::metric_page::widget_kind(reg, id, t, &mut p),
        "metric" => super::metric_page::metric(reg, id, t, &mut p),
        "widget" => super::metric_page::widget(reg, id, t, &mut p),
        _ => {
            let atoms = reg.roles[id].permissions.iter().map(|a| plain(a.clone()));
            push(&mut p.lists, t.wiki_permissions, atoms.collect());
        }
    }
    Some(p)
}

fn package(reg: &Registry, id: &str, t: &Strings, p: &mut Page) {
    let pkg = &reg.packages[id];
    p.facts.push((t.wiki_version, plain(pkg.version.clone())));
    for d in &pkg.depends {
        p.facts.push((t.wiki_depends, link(reg, d, t.code)));
    }
    p.lists = package_lists(reg, id, t);
}

fn field_type(reg: &Registry, id: &str, t: &Strings, p: &mut Page) {
    push(
        &mut p.lists,
        t.wiki_ops,
        type_ops(id).into_iter().map(plain).collect(),
    );
    let users = reg
        .schemas
        .values()
        .filter(|s| s.fields.iter().any(|f| f.def.type_id == id))
        .map(|s| &s.id);
    push(&mut p.lists, t.wiki_used_in, links(reg, users, t.code));
}

/// Who satisfies `target` and what can be built on it.
fn works_with(reg: &Registry, fits: impl Fn(&str) -> bool, t: &Strings, p: &mut Page) {
    let views = reg
        .views
        .values()
        .filter(|v| fits(&v.requires))
        .map(|v| &v.id);
    let forms = reg
        .forms
        .values()
        .filter(|f| fits(&f.requires))
        .map(|f| &f.id);
    let items = links(reg, views.chain(forms), t.code);
    push(&mut p.lists, t.wiki_compatible, items);
}

fn interface(reg: &Registry, id: &str, t: &Strings, p: &mut Page) {
    let lang = t.code;
    let i = &reg.interfaces[id];
    p.fields = i
        .fields
        .iter()
        .map(|f| FieldRow {
            id: f.id.clone(),
            title: String::new(),
            ty: link(reg, &f.type_id, lang),
            marks: String::new(),
        })
        .collect();
    let by = reg.schemas_fitting(id).into_iter().map(|s| &s.id);
    push(&mut p.lists, t.wiki_implemented_by, links(reg, by, lang));
    works_with(reg, |target| target == id, t, p);
}

fn schema(reg: &Registry, id: &str, t: &Strings, p: &mut Page) {
    let lang = t.code;
    let s = &reg.schemas[id];
    p.fields = s
        .fields
        .iter()
        .map(|f| {
            let mut marks = Vec::new();
            if f.def.required {
                marks.push(t.wiki_required.to_string());
            }
            if f.def.index {
                marks.push(t.wiki_indexed.to_string());
            }
            if let Some(target) = f.ty.target() {
                marks.push(format!("→ {target}"));
            }
            FieldRow {
                id: f.id().to_string(),
                title: f.def.title.get(lang).to_string(),
                ty: link(reg, &f.def.type_id, lang),
                marks: marks.join(", "),
            }
        })
        .collect();
    push(
        &mut p.lists,
        t.wiki_provides,
        links(reg, &s.implements, lang),
    );
    push(
        &mut p.lists,
        t.wiki_requires,
        links(reg, &reg.requires(s), lang),
    );
    let datasets = reg
        .datasets
        .values()
        .filter(|d| d.schema == id)
        .map(|d| &d.id);
    push(
        &mut p.lists,
        t.wiki_group_dataset,
        links(reg, datasets, lang),
    );
    works_with(reg, |target| s.fits(target), t, p);
    let templates = reg
        .templates
        .values()
        .filter(|x| x.collections.iter().any(|c| c.schema == id))
        .map(|x| &x.id);
    push(&mut p.lists, t.wiki_used_in, links(reg, templates, lang));
}

pub(super) fn fitting(reg: &Registry, target: &str, t: &Strings, p: &mut Page) {
    let schemas = reg.schemas_fitting(target).into_iter().map(|s| &s.id);
    push(&mut p.lists, t.wiki_compatible, links(reg, schemas, t.code));
}

fn view(reg: &Registry, id: &str, t: &Strings, p: &mut Page) {
    let lang = t.code;
    let v = &reg.views[id];
    p.facts
        .push((t.wiki_kind_view_kind, link(reg, &v.view_kind, lang)));
    p.facts
        .push((t.wiki_requires, link(reg, &v.requires, lang)));
    if let Some(b) = &v.badge {
        p.facts
            .push((t.wiki_badge, field(reg, &v.requires, b, lang)));
    }
    if let Some(s) = &v.sort {
        let dir = if s.dir == Dir::Desc {
            t.wiki_desc
        } else {
            t.wiki_asc
        };
        let mut f = field(reg, &v.requires, &s.field, lang);
        f.text = format!("{}, {dir}", f.text);
        p.facts.push((t.wiki_sort, f));
    }
    let columns = v.columns.iter().map(|c| field(reg, &v.requires, c, lang));
    push(&mut p.lists, t.wiki_columns, columns.collect());
    let filters = v.filters.iter().map(|f| {
        let mut l = field(reg, &v.requires, &f.field, lang);
        l.note = format!("{} {}", f.op, f.value.as_deref().unwrap_or_default());
        l
    });
    push(&mut p.lists, t.wiki_filters, filters.collect());
    fitting(reg, &v.requires, t, p);
    let templates = reg
        .templates
        .values()
        .filter(|x| {
            x.pages
                .iter()
                .flat_map(|pg| &pg.blocks)
                .any(|b| b.view == id)
        })
        .map(|x| &x.id);
    push(&mut p.lists, t.wiki_used_in, links(reg, templates, lang));
}

fn form(reg: &Registry, id: &str, t: &Strings, p: &mut Page) {
    let lang = t.code;
    let f = &reg.forms[id];
    p.facts
        .push((t.wiki_requires, link(reg, &f.requires, lang)));
    for g in &f.groups {
        let items = g.fields.iter().map(|x| field(reg, &f.requires, x, lang));
        push(&mut p.lists, g.title.get(lang), items.collect());
    }
    fitting(reg, &f.requires, t, p);
}

fn template(reg: &Registry, id: &str, t: &Strings, p: &mut Page) {
    let lang = t.code;
    let tpl = &reg.templates[id];
    let collections = tpl.collections.iter().map(|c| Link {
        note: format!("{} · {}", c.name.get(lang), c.key),
        ..link(reg, &c.schema, lang)
    });
    push(&mut p.lists, t.wiki_collections, collections.collect());
    for page in &tpl.pages {
        let blocks = page.blocks.iter().map(|b| Link {
            note: b.collection.clone(),
            ..link(reg, &b.view, lang)
        });
        let heading = format!("{}: {}", t.wiki_page, page.name.get(lang));
        push(&mut p.lists, &heading, blocks.collect());
    }
    push(
        &mut p.lists,
        t.wiki_requires,
        links(reg, &reg.template_requires(tpl), lang),
    );
}

#[cfg(test)]
mod tests {
    use crate::i18n::Lang;
    use std::path::Path;

    /// Every package and detail of the real packages has a page with a title and text.
    #[test]
    fn every_detail_has_a_page() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../packages");
        let reg = crate::packages::load(&dir).unwrap_or_else(|e| panic!("{e}"));
        for lang in [Lang::Ru, Lang::En] {
            let t = lang.strings();
            let mut ids: Vec<String> = reg.packages.keys().cloned().collect();
            ids.extend(reg.wiki.keys().cloned());
            for id in ids {
                let p = super::page(&reg, &id, t).unwrap_or_else(|| panic!("no page for {id}"));
                assert!(!p.title.is_empty() && !p.kind.is_empty(), "{id}");
            }
            let s = super::page(&reg, "notes.note", t).unwrap();
            assert_eq!(s.fields.len(), 5);
            assert!(s
                .lists
                .iter()
                .any(|l| l.items.iter().any(|i| i.note == "notes.table")));
        }
        assert!(super::page(&reg, "nope.x", Lang::Ru.strings()).is_none());
    }
}
