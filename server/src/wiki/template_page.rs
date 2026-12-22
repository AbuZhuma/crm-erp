//! The wiki pages of section templates and workspace templates: what a section is made
//! of, and which sections a ready workspace starts with (docs/023).

use super::detail::{links, push};
use super::{link, Link, Page};
use crate::i18n::Strings;
use crate::packages::Registry;
use crate::views::PageBlock;

pub fn template(reg: &Registry, id: &str, t: &Strings, p: &mut Page) {
    let lang = t.code;
    let tpl = &reg.templates[id];
    let collections = tpl.collections.iter().map(|c| Link {
        note: format!("{} · {}", c.name.get(lang), c.key),
        ..link(reg, &c.schema, lang)
    });
    push(&mut p.lists, t.wiki_collections, collections.collect());
    for page in &tpl.pages {
        let blocks = page.blocks.iter().map(|b| match b {
            PageBlock::View(b) => Link {
                note: b.collection.clone(),
                ..link(reg, &b.view, lang)
            },
            PageBlock::Widget(w) => Link {
                note: w.targets.values().cloned().collect::<Vec<_>>().join(", "),
                ..link(reg, &w.widget, lang)
            },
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

pub fn space(reg: &Registry, id: &str, t: &Strings, p: &mut Page) {
    let s = &reg.spaces[id];
    push(
        &mut p.lists,
        t.wiki_group_template,
        links(reg, &s.sections, t.code),
    );
}
