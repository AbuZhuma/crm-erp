//! The notebook of a table (docs/081): one long text field the record's page shows large
//! and saves as one types. A table has one at most, so giving it to a field takes it from
//! the field that had it.

use serde_json::{json, Map, Value as Json};

use crate::db::collections::Own;
use crate::error::ApiError;
use crate::fields::FieldDef;

const LONG_TEXT: &str = "core.long_text";

/// `true` is kept as is, `false` as no option at all, so a field without it looks the same.
pub fn normal(def: &mut FieldDef) {
    if def.options.notebook == Some(false) {
        def.options.notebook = None;
    }
}

fn is(def: &FieldDef) -> bool {
    def.options.notebook == Some(true)
}

/// A field made again with another type: still a long text, it stays the notebook it was;
/// asked to be one, it takes the notebook from the others.
pub fn keep(own: &mut Own, before: &FieldDef, def: &mut FieldDef) {
    normal(def);
    if def.type_id == LONG_TEXT && is(before) {
        def.options.notebook = Some(true);
    }
    if is(def) {
        only(own, &def.id);
    }
}

/// Take the notebook from every field but `keep`.
pub fn only(own: &mut Own, keep: &str) {
    for f in own.fields.iter_mut().chain(own.removed.iter_mut()) {
        if f.id != keep {
            f.options.notebook = None;
        }
    }
}

/// Give the notebook to field `id` or take it away; `before`/`after` get the change for
/// the journal, the field that lost it included.
pub fn set(
    own: &mut Own,
    id: &str,
    on: bool,
    before: &mut Map<String, Json>,
    after: &mut Map<String, Json>,
) -> Result<(), ApiError> {
    let def = own
        .fields
        .iter()
        .find(|f| f.id == id)
        .ok_or_else(|| ApiError::not_found("field"))?;
    if is(def) == on {
        return Ok(());
    }
    if on && def.type_id != LONG_TEXT {
        return Err(
            ApiError::invalid("invalid_field", "only a long text can be the notebook")
                .field("notebook"),
        );
    }
    let had = own.fields.iter().find(|f| is(f)).map(|f| f.id.clone());
    before.insert("notebook".into(), json!(had));
    after.insert("notebook".into(), json!(on.then_some(id)));
    if on {
        only(own, id);
    }
    for f in own.fields.iter_mut().filter(|f| f.id == id) {
        f.options.notebook = on.then_some(true);
    }
    Ok(())
}
