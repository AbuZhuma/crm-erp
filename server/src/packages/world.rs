//! What the checks of processes, rules and actions read about the details around them.
//! The loader answers from the packages; a workspace (docs/058) answers also from its own
//! tables and its own processes, so one set of checks serves both.

use std::sync::Arc;

use super::loader::Loader;
use super::registry::Schema;
use crate::process::Process;
use crate::views::Fields;

pub trait World {
    /// Fields a detail requiring `target` (a schema or an interface) may name.
    fn fields_of(&self, target: &str) -> Option<Fields>;
    /// Does a collection of `schema` fit what requires `target`?
    fn fits(&self, schema: &str, target: &str) -> bool;
    fn process(&self, id: &str) -> Option<&Process>;
    /// Why a detail of `package` may not require `target`, if it may not.
    fn target_problem(&self, package: &str, target: &str) -> Option<String>;
    /// May a detail of `package` name the detail `id`?
    fn visible(&self, package: &str, id: &str) -> bool;
    /// The schemas a process leading `target` may run in.
    fn schemas_fitting(&self, target: &str) -> Vec<Arc<Schema>>;
    /// Must the states of a process be every option of its field? A package says all of
    /// them; an own table may have more options than states (docs/058), so a state is
    /// added in two steps that are each right: the option, then the state.
    fn all_options_are_states(&self) -> bool {
        true
    }
}

impl World for Loader {
    fn fields_of(&self, target: &str) -> Option<Fields> {
        self.reg.fields_of(target)
    }

    fn fits(&self, schema: &str, target: &str) -> bool {
        self.reg.fits(schema, target)
    }

    fn process(&self, id: &str) -> Option<&Process> {
        self.reg.processes.get(id)
    }

    fn target_problem(&self, package: &str, target: &str) -> Option<String> {
        self.check_target(package, target)
    }

    fn visible(&self, package: &str, id: &str) -> bool {
        Loader::visible(self, package, id)
    }

    fn schemas_fitting(&self, target: &str) -> Vec<Arc<Schema>> {
        self.reg
            .schemas_fitting(target)
            .into_iter()
            .cloned()
            .collect()
    }
}
