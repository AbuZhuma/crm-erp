//! Wiki pages of the engines' parts (docs/066): what a process, a rule, a button and a
//! permission are made of. Their texts are files of the `core` package; the lists on the
//! pages come from the code, so they never drift from what the server accepts.

use super::detail::push;
use super::{title, Link, Page};
use crate::access::atoms::ATOMS;
use crate::fields::{type_ops, Op, TYPES};
use crate::i18n::{Lang, Strings};
use crate::packages::Registry;
use crate::process::rule::EventKind;

/// Every part of an engine with a wiki page, and the index group it is in.
pub const ENGINE: &[(&str, &str)] = &[
    ("core.process_state", "process"),
    ("core.process_transition", "process"),
    ("core.process_check", "process"),
    ("core.process_timer", "process"),
    ("core.rule_event", "rule"),
    ("core.rule_schedule", "rule"),
    ("core.rule_condition", "rule"),
    ("core.rule_value", "rule"),
    ("core.rule_step", "rule"),
    ("core.action_button", "action"),
    ("core.access_atoms", "access"),
];

fn item(text: impl Into<String>, note: impl Into<String>) -> Link {
    Link {
        href: String::new(),
        text: text.into(),
        note: note.into(),
    }
}

/// The lists of a page made from the code; parts described by text alone have none.
pub(super) fn lists(reg: &Registry, id: &str, t: &Strings, p: &mut Page) {
    match id {
        "core.rule_event" => {
            let events = EventKind::ALL.iter().map(|e| item(e.name(), ""));
            push(&mut p.lists, t.wiki_events, events.collect());
        }
        "core.rule_condition" => {
            let ops = Op::ALL.iter().map(|op| {
                let types: Vec<String> = TYPES
                    .iter()
                    .filter(|(ty, _)| type_ops(ty).contains(&op.name()))
                    .map(|(ty, _)| title(reg, ty, t.code))
                    .collect();
                item(op.name(), types.join(", "))
            });
            push(&mut p.lists, t.wiki_ops, ops.collect());
        }
        "core.access_atoms" => atoms(t, p),
        _ => {}
    }
}

/// The platform's atoms with the names the roles editor shows and the narrowest object
/// each can be given on.
fn atoms(t: &Strings, p: &mut Page) {
    let ui = Lang::from_tag(t.code).unwrap_or(Lang::Ru).ui();
    let levels = [
        t.wiki_level_workspace,
        t.wiki_level_section,
        t.wiki_level_table,
        t.wiki_level_field,
    ];
    let items = ATOMS.iter().map(|(atom, level)| {
        let key = format!("atom_{}", atom.replace('.', "_"));
        let name = ui
            .iter()
            .find(|(k, _)| *k == key)
            .map_or(*atom, |(_, v)| *v);
        let level = levels.get(usize::from(*level)).copied().unwrap_or_default();
        item(name, format!("{atom} · {level}"))
    });
    push(&mut p.lists, t.wiki_atoms, items.collect());
}
