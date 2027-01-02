//! Tests of the JSON API through the real router (docs/011, "checks").

mod access;
mod accounts;
mod accounts_links;
mod actions;
mod analytics;
mod builder;
mod categories;
mod convert;
mod convert_logic;
mod course;
mod export;
mod field_types;
mod fields;
mod files;
mod finance;
mod flashcards;
mod funding;
mod jobs;
mod kept_blocks;
mod limits;
mod live;
mod locks;
mod market;
mod market_data;
mod market_install;
mod market_rights;
mod market_system;
mod members;
mod metrics;
mod notebook;
mod notebook_blocks;
mod offline;
mod own_interfaces;
mod own_pages;
mod own_processes;
mod own_retype;
mod own_rules;
mod own_tables;
mod own_transfer;
mod page_moves;
mod people;
mod perf;
mod perf_access;
mod pickers;
mod pipeline;
mod processes;
mod reading;
mod records;
mod rights;
mod rules;
mod stopwatch;
mod structure;
mod today;
mod transfer;
mod transfer_bad;
mod transfer_trip;
mod ui;
mod workspace_delete;

/// Is the block a copy of the ready widget `id`? A placed widget is kept whole in its
/// block (docs/070), so it is told by the copy the server makes of that widget.
pub fn copy_of(app: &crate::testkit::TestApp, block: &serde_json::Value, id: &str) -> bool {
    let probe = serde_json::json!({ "widget": id, "targets": {} });
    let Ok(b) = serde_json::from_value(probe) else {
        return false;
    };
    match crate::commands::block_defs::keep(&app.state.registry, b) {
        crate::views::PageBlock::Widget(w) => w
            .def
            .and_then(|d| serde_json::to_value(d).ok())
            .is_some_and(|d| d == block["def"]),
        crate::views::PageBlock::View(_) => false,
    }
}
