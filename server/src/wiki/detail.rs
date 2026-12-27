//! The page of one detail: its text, its fields, and its links to other details — what a
//! widget kind reads, which widget kinds read an interface.

use super::{engine, kind_of, kinds, link, markdown, plain, title, FieldRow, Link, List, Page};
use crate::fields::type_ops;
use crate::i18n::Strings;
use crate::metrics::widget::{reads, WIDGET_KINDS};
use crate::packages::Registry;

pub(super) fn push(lists: &mut Vec<List>, heading: &str, items: Vec<Link>) {
    if !items.is_empty() {
        lists.push(List {
            heading: heading.to_string(),
            items,
        });
    }
}

pub fn page(reg: &Registry, id: &str, t: &Strings) -> Option<Page> {
    let kind = kind_of(reg, id)?;
    let lang = t.code;
    let (label, group) = kinds(t)
        .iter()
        .find(|x| x.0 == kind)
        .map_or(("", ""), |x| (x.1, x.2));
    let mut p = Page {
        id: id.to_string(),
        kind: label,
        title: title(reg, id, lang),
        group: Link {
            href: format!("/wiki#group-{kind}"),
            text: group.to_string(),
            note: String::new(),
        },
        body: reg
            .wiki
            .get(id)
            .map(|w| markdown::to_html(w.get(lang)))
            .unwrap_or_default(),
        fields: Vec::new(),
        lists: Vec::new(),
    };
    match kind {
        "field_type" => {
            let ops = type_ops(id).into_iter().map(plain).collect();
            push(&mut p.lists, t.wiki_ops, ops);
        }
        "view_kind" => {}
        "widget_kind" => {
            let read = reads(id).iter().map(|i| link(reg, i, lang)).collect();
            push(&mut p.lists, t.wiki_reads, read);
        }
        "interface" => interface(reg, id, t, &mut p),
        _ => engine::lists(reg, id, t, &mut p),
    }
    Some(p)
}

fn interface(reg: &Registry, id: &str, t: &Strings, p: &mut Page) {
    let lang = t.code;
    p.fields = reg.interfaces[id]
        .fields
        .iter()
        .map(|f| {
            let mut marks: Vec<String> = Vec::new();
            if f.optional {
                marks.push(t.wiki_optional.to_string());
            }
            if !f.options.is_empty() {
                let ids: Vec<&str> = f.options.iter().map(|o| o.id.as_str()).collect();
                marks.push(ids.join(", "));
            }
            FieldRow {
                id: f.id.clone(),
                title: f.title.get(lang).to_string(),
                ty: link(reg, &f.type_id, lang),
                marks: marks.join(" · "),
            }
        })
        .collect();
    let readers = WIDGET_KINDS
        .iter()
        .filter(|(k, ..)| reads(k).contains(&id))
        .map(|(k, ..)| link(reg, k, lang))
        .collect();
    push(&mut p.lists, t.wiki_read_by, readers);
}

#[cfg(test)]
mod tests {
    use crate::i18n::Lang;
    use std::path::Path;

    /// Every detail of the core has a page with a title and text; ready-made things of
    /// packages have none.
    #[test]
    fn every_detail_has_a_page() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../packages");
        let reg = crate::packages::load(&dir).unwrap_or_else(|e| panic!("{e}"));
        for lang in [Lang::Ru, Lang::En] {
            let t = lang.strings();
            let groups = super::super::index(&reg, t);
            assert_eq!(groups.len(), 8);
            for g in &groups {
                assert!(!g.items.is_empty(), "{}", g.id);
                for item in &g.items {
                    let id = &item.note;
                    let p = super::page(&reg, id, t).unwrap_or_else(|| panic!("no page for {id}"));
                    assert!(!p.title.is_empty() && !p.kind.is_empty(), "{id}");
                    assert!(!p.body.is_empty(), "{id}");
                }
            }
            let goal = super::page(&reg, "core.task", t).unwrap();
            assert!(!goal.fields.is_empty());
            assert!(goal.lists[0]
                .items
                .iter()
                .any(|i| i.note == "core.day_header"));
            let atoms = super::page(&reg, "core.access_atoms", t).unwrap();
            assert!(atoms.lists[0]
                .items
                .iter()
                .any(|i| i.note.starts_with("records.read")));
        }
        for gone in [
            "core",
            "notes.note",
            "notes.table",
            "core.any_table",
            "core.admin",
            "requests.approval",
            "study.ort_ielts",
            "people.person",
        ] {
            assert!(
                super::page(&reg, gone, Lang::Ru.strings()).is_none(),
                "{gone}"
            );
        }
    }
}
