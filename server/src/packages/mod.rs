//! Packages: details (interfaces, schemas, datasets, ...) written by the owner in
//! `packages/<id>/` as TOML, with wiki texts. See docs/004.
//!
//! Loading is strict: any problem in any file stops the server with the full list of
//! problems. The same check runs in `cargo test` on the real `packages/` folder.

mod actions;
mod display;
mod loader;
mod manifest;
mod metrics;
pub mod own;
pub mod own_logic;
mod process_checks;
mod processes;
pub mod registry;
mod roles;
mod rule_checks;
mod rules;
pub mod spaces;
mod templates;
mod validate;
mod widgets;
mod wiki;
mod world;

pub use manifest::InterfaceField;
pub use registry::{Registry, Schema};
pub use world::World;

/// The checks of processes, rules and actions, for own ones too (docs/058).
pub(crate) mod checks {
    pub(crate) use super::actions::action_def_problems;
    pub(crate) use super::process_checks::process_problems;
    pub(crate) use super::rule_checks::rule_problems;
}
pub use widgets::decimal_ok;

use std::path::Path;

pub struct LoadError(pub Vec<String>);

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        writeln!(f, "packages have {} problem(s):", self.0.len())?;
        for e in &self.0 {
            writeln!(f, "  - {e}")?;
        }
        Ok(())
    }
}

pub fn load(dir: &Path) -> Result<Registry, LoadError> {
    let mut loader = loader::Loader::new();
    loader.load_dir(dir);
    loader.validate();
    if loader.errors.is_empty() {
        Ok(loader.reg)
    } else {
        Err(LoadError(loader.errors))
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_display;
#[cfg(test)]
mod tests_metrics;
#[cfg(test)]
mod tests_processes;
#[cfg(test)]
mod tests_rules;
