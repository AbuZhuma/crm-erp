//! Page blocks keep what they named from packages (docs/076), as on stage 3 (docs/070),
//! and what a kept widget needs from a table is said without package schemas: the
//! interface of the core its table implements when the widget reads only that
//! interface's fields, else the table's own schema.

use crate::commands::block_defs::{keep, kept_reads};
use crate::db::pages::Page;
use crate::metrics::widget::WidgetBlock;
use crate::views::PageBlock;
use crate::wiki::core_interface;

use super::plan::Plan;

/// The page's blocks as they become, or `None` if nothing changes.
pub(super) fn page(plan: &Plan, p: &Page) -> Option<Vec<PageBlock>> {
    let blocks: Vec<PageBlock> = p
        .blocks
        .iter()
        .cloned()
        .map(|b| match keep(plan.reg, b) {
            PageBlock::Widget(w) => PageBlock::Widget(needs(plan, w)),
            other => other,
        })
        .collect();
    let same = serde_json::to_value(&blocks).ok() == serde_json::to_value(&p.blocks).ok();
    (!same).then_some(blocks)
}

fn needs(plan: &Plan, mut b: WidgetBlock) -> WidgetBlock {
    let Some(spec) = &b.def else {
        return b;
    };
    let wanted: Vec<(usize, String)> = spec
        .targets
        .iter()
        .enumerate()
        .filter_map(|(n, t)| Some((n, requires(plan, &b, &t.key, &t.requires)?)))
        .collect();
    if let Some(spec) = b.def.as_mut() {
        for (n, r) in wanted {
            spec.targets[n].requires = r;
        }
    }
    b
}

/// What a target of a package schema needs once its table moved; `None`: it stays.
fn requires(plan: &Plan, b: &WidgetBlock, key: &str, was: &str) -> Option<String> {
    let schema = plan.reg.schema(was)?;
    let coll = b.targets.get(key)?;
    let own_id = plan.moving.get(coll)?;
    let reads: Vec<&str> = schema
        .fields
        .iter()
        .map(|f| f.id())
        .filter(|f| kept_reads(b, coll, f))
        .collect();
    let interface = schema
        .implements
        .iter()
        .filter(|i| core_interface(i))
        .find(|i| {
            plan.reg.interfaces.get(*i).is_some_and(|iface| {
                reads
                    .iter()
                    .all(|f| iface.fields.iter().any(|x| x.id == *f))
            })
        });
    Some(interface.cloned().unwrap_or_else(|| own_id.clone()))
}
