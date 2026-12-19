//! The wiki page of a process: its field, its states with what they let edit, its steps.

use super::detail::{field, fitting, links, push};
use super::{link, plain, Link, Page};
use crate::i18n::Strings;
use crate::packages::Registry;
use crate::process::{Edit, Process};

/// The scheme's data: the process as the catalog gives it and the options of its state
/// field, so the page script draws it the way the workspace does.
fn graph(reg: &Registry, p: &Process) -> Option<String> {
    let options = reg
        .schema(&p.requires)
        .and_then(|s| s.field(&p.field))
        .and_then(|f| f.def.options.options.clone())
        .unwrap_or_default();
    serde_json::to_string(&serde_json::json!({ "process": p, "field": { "options": options } }))
        .ok()
}

/// A state or a step by the title its schema gives it, with the ID as the note.
fn option(reg: &Registry, p: &Process, state: &str, lang: &str) -> String {
    reg.schema(&p.requires)
        .and_then(|s| s.field(&p.field))
        .and_then(|f| f.def.options.options.as_ref())
        .and_then(|o| o.iter().find(|o| o.id == state))
        .map_or_else(|| state.to_string(), |o| o.title.get(lang).to_string())
}

pub fn process(reg: &Registry, id: &str, t: &Strings, p: &mut Page) {
    let lang = t.code;
    let pr = &reg.processes[id];
    p.graph = graph(reg, pr);
    p.facts
        .push((t.wiki_requires, link(reg, &pr.requires, lang)));
    p.facts.push((
        t.wiki_field_state,
        field(reg, &pr.requires, &pr.field, lang),
    ));
    p.facts
        .push((t.wiki_initial, plain(option(reg, pr, &pr.initial, lang))));
    let states = pr.states.iter().map(|s| {
        let mut notes = vec![s.id.clone()];
        match &s.edit {
            Edit::All => {}
            Edit::Nothing => notes.push(t.wiki_read_only.to_string()),
            Edit::Only(list) => notes.push(format!("{}: {}", t.wiki_edit_only, list.join(", "))),
        }
        if s.is_final {
            notes.push(t.wiki_final.to_string());
        }
        Link {
            href: String::new(),
            text: option(reg, pr, &s.id, lang),
            note: notes.join(" · "),
        }
    });
    push(&mut p.lists, t.wiki_states, states.collect());
    let steps = pr.transitions.iter().map(|s| {
        let from: Vec<String> = s.from.iter().map(|f| option(reg, pr, f, lang)).collect();
        let mut note = format!("{} → {}", from.join(", "), option(reg, pr, &s.to, lang));
        match &s.after {
            Some(after) => note += &format!(" · {} {after}", t.wiki_timed),
            None => note += &format!(" · {}", pr.atom(&s.id)),
        }
        Link {
            href: String::new(),
            text: s.title.get(lang).to_string(),
            note,
        }
    });
    push(&mut p.lists, t.wiki_steps, steps.collect());
    fitting(reg, &pr.requires, t, p);
    let templates = reg
        .templates
        .values()
        .filter(|x| x.collections.iter().any(|c| c.processes.contains(&pr.id)))
        .map(|x| &x.id);
    push(&mut p.lists, t.wiki_used_in, links(reg, templates, lang));
}
