//! `core.file` (docs/034): files attached to a record. The value is a list of
//! `{ id, name, size, type }`; the files themselves are on disk and in the table `files`.
//! A client sends file IDs it uploaded; the record commands turn them into this form
//! before the type checks it (commands/files.rs), so a value here is always complete.
//! Options: `multiple` (without it, one file) and `accept` (kinds of files).

use rusqlite::types::Value as Sql;
use serde_json::{json, Value as Json};

use super::{Column, FieldError, FieldType, Op, Options, TEXT_COLUMN};

/// Files one field holds at most.
pub const MAX_FILES: usize = 10;
const MAX_NAME: usize = 255;
const FILE_OPS: &[Op] = &[Op::Empty, Op::NotEmpty];

/// Kinds a schema may name in `accept`, and the types each lets in.
const KINDS: &[(&str, &[&str])] = &[
    ("pdf", &["application/pdf"]),
    ("image", &["image/png", "image/jpeg", "image/webp"]),
    ("png", &["image/png"]),
    ("jpeg", &["image/jpeg"]),
    ("webp", &["image/webp"]),
];

/// Every type a file may have (commands/files.rs tells it from the first bytes).
pub const TYPES: &[&str] = &["application/pdf", "image/png", "image/jpeg", "image/webp"];

struct File {
    multiple: bool,
    accept: Vec<&'static str>,
}

pub fn file(o: &Options) -> Result<Box<dyn FieldType>, String> {
    o.allow(&["multiple", "accept"])?;
    let accept = match &o.accept {
        None => TYPES.to_vec(),
        Some(kinds) if kinds.is_empty() => return Err("`accept` lists no kinds".into()),
        Some(kinds) => {
            let mut types = Vec::new();
            for k in kinds {
                let (_, list) = KINDS.iter().find(|(name, _)| name == k).ok_or_else(|| {
                    format!("`accept`: unknown kind `{k}`; use pdf, image, png, jpeg or webp")
                })?;
                for t in *list {
                    if !types.contains(t) {
                        types.push(*t);
                    }
                }
            }
            types
        }
    };
    Ok(Box::new(File {
        multiple: o.multiple == Some(true),
        accept,
    }))
}

impl File {
    fn most(&self) -> usize {
        if self.multiple {
            MAX_FILES
        } else {
            1
        }
    }

    fn item(&self, v: &Json) -> Result<Json, FieldError> {
        let bad = || FieldError::invalid("expected { id, name, size, type } of an uploaded file");
        let id = v["id"]
            .as_str()
            .filter(|s| uuid::Uuid::parse_str(s).is_ok())
            .ok_or_else(bad)?;
        let name = v["name"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or_else(bad)?;
        let size = v["size"].as_u64().ok_or_else(bad)?;
        let ty = v["type"].as_str().ok_or_else(bad)?;
        if name.chars().count() > MAX_NAME {
            return Err(FieldError::invalid(format!(
                "a file name is at most {MAX_NAME} characters"
            )));
        }
        if !self.accept.contains(&ty) {
            return Err(FieldError::new(
                "file_type",
                format!("this field takes {}, not {ty}", self.accept.join(", ")),
            ));
        }
        Ok(json!({ "id": id, "name": name, "size": size, "type": ty }))
    }
}

impl FieldType for File {
    fn columns(&self) -> &'static [Column] {
        TEXT_COLUMN
    }

    fn write(&self, value: &Json) -> Result<Vec<Sql>, FieldError> {
        let Json::Array(items) = value else {
            return Err(FieldError::invalid("expected a list of files"));
        };
        if items.len() > self.most() {
            return Err(FieldError::new(
                "too_many_files",
                format!("at most {} file(s) here", self.most()),
            ));
        }
        let mut out: Vec<Json> = Vec::with_capacity(items.len());
        for v in items {
            let item = self.item(v)?;
            if out.iter().any(|o| o["id"] == item["id"]) {
                return Err(FieldError::invalid("a file is listed twice"));
            }
            out.push(item);
        }
        Ok(vec![Sql::Text(Json::Array(out).to_string())])
    }

    fn read(&self, columns: &[Sql]) -> Json {
        match &columns[0] {
            Sql::Text(s) => serde_json::from_str(s).unwrap_or(Json::Null),
            _ => Json::Null,
        }
    }

    fn schema(&self) -> Json {
        json!({
            "type": "array",
            "maxItems": self.most(),
            "description": "Send IDs from POST /workspaces/{ws}/files (or the objects as read); the server returns the objects",
            "items": {
                "type": "object",
                "properties": {
                    "id": { "type": "string", "format": "uuid" },
                    "name": { "type": "string" },
                    "size": { "type": "integer", "description": "Bytes" },
                    "type": { "type": "string", "enum": self.accept },
                },
            },
            "example": [{ "id": "01890a5d-ac96-774b-bcce-b302099a8057", "name": "passport.pdf", "size": 182044, "type": "application/pdf" }],
        })
    }

    fn ops(&self) -> &'static [Op] {
        FILE_OPS
    }

    fn filter(&self, _raw: &str) -> Result<Sql, FieldError> {
        Err(FieldError::invalid(
            "files are filtered by empty and notempty only",
        ))
    }

    fn is_file(&self) -> bool {
        true
    }
}
