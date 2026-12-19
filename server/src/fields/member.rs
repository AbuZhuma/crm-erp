//! `core.member`: a member of the workspace, by member ID. Here only the form of the ID is
//! checked; that the member is in the workspace is checked by the command. A member who
//! left stays in the records that name them. The filter value `me` means the caller and is
//! put in by the list command, which knows who asks.

use rusqlite::types::Value as Sql;
use serde_json::{json, Value as Json};

use super::reference::parse_id;
use super::{Column, FieldError, FieldType, Op, Options, EQUALITY_OPS, TEXT_COLUMN};

/// The filter value that stands for the caller.
pub const ME: &str = "me";

struct Member;

pub fn member(o: &Options) -> Result<Box<dyn FieldType>, String> {
    o.allow(&[])?;
    Ok(Box::new(Member))
}

fn member_id(s: &str) -> Result<String, FieldError> {
    parse_id(s).map_err(|_| FieldError::invalid("expected a member ID"))
}

impl FieldType for Member {
    fn columns(&self) -> &'static [Column] {
        TEXT_COLUMN
    }

    fn write(&self, value: &Json) -> Result<Vec<Sql>, FieldError> {
        let Json::String(s) = value else {
            return Err(FieldError::invalid("expected a member ID"));
        };
        Ok(vec![Sql::Text(member_id(s)?)])
    }

    fn read(&self, columns: &[Sql]) -> Json {
        match &columns[0] {
            Sql::Text(s) => Json::String(s.clone()),
            _ => Json::Null,
        }
    }

    fn schema(&self) -> Json {
        json!({
            "type": "string",
            "format": "uuid",
            "description": "ID of a member of the workspace (GET /members); `me` in filters",
            "example": "0193d2a4-7c1e-7b3a-9f00-3c2d1e0f4a5b",
        })
    }

    fn ops(&self) -> &'static [Op] {
        EQUALITY_OPS
    }

    /// `me` passes here so view files may filter on it; the list command puts the
    /// caller's ID in its place before it gets here.
    fn filter(&self, raw: &str) -> Result<Sql, FieldError> {
        if raw == ME {
            return Ok(Sql::Text(ME.into()));
        }
        member_id(raw).map(Sql::Text)
    }

    fn is_member(&self) -> bool {
        true
    }
}
