//! A workspace into a file (docs/046), read in one read transaction, so the file is the
//! workspace at one moment. Records go out one at a time; nothing whole is kept in memory
//! but the structure.

use std::collections::{BTreeMap, HashSet};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use rusqlite::Connection;
use serde_json::{Map, Value as Json};
use sha2::{Digest, Sha256};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::format::{self, FieldSig, Line, Manifest, Part, Structure};
use crate::access::atoms::WORKSPACE_EXPORT;
use crate::access::Scope;
use crate::commands::access::{self, Need};
use crate::commands::{Caller, Env};
use crate::db::collections::Collection;
use crate::db::transfer::{self, Row, TABLES};
use crate::db::{collections, now_ms};
use crate::error::ApiError;
use crate::fields::{is_empty, Field};

type Zip = ZipWriter<BufWriter<File>>;

/// A part being written: its size and hash are counted on the way into the archive.
struct Counted<'a> {
    zip: &'a mut Zip,
    size: u64,
    hash: Sha256,
}

impl Write for Counted<'_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let n = self.zip.write(buf)?;
        self.size += n as u64;
        self.hash.update(&buf[..n]);
        Ok(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.zip.flush()
    }
}

fn start<'a>(
    zip: &'a mut Zip,
    name: &str,
    method: CompressionMethod,
) -> anyhow::Result<Counted<'a>> {
    let options = SimpleFileOptions::default()
        .compression_method(method)
        .large_file(true);
    zip.start_file(name, options)?;
    Ok(Counted {
        zip,
        size: 0,
        hash: Sha256::new(),
    })
}

fn part(name: String, c: Counted) -> Part {
    Part {
        name,
        size: c.size,
        sha256: hex::encode(c.hash.finalize()),
        collection: None,
        records: None,
        file: None,
    }
}

/// A grant, role or visibility rule given to one person: people are not in a file.
pub fn about_member(row: &Row) -> bool {
    ["subject", "target", "scope"].iter().any(|k| {
        row.get(*k)
            .and_then(Json::as_str)
            .is_some_and(|s| s.starts_with("member:"))
    })
}

/// Fields of a collection that hold files: schema fields and user fields.
fn file_fields(schema: &[Field], user: &[Field]) -> (Vec<String>, Vec<String>) {
    let ids = |list: &[Field]| {
        list.iter()
            .filter(|f| f.ty.is_file())
            .map(|f| f.id().to_string())
            .collect()
    };
    (ids(schema), ids(user))
}

/// Take the files a value names, or drop it when files stay out.
fn files_of(
    values: &mut Map<String, Json>,
    ids: &[String],
    with: bool,
    found: &mut HashSet<String>,
) {
    for id in ids {
        let Some(v) = values.get_mut(id) else {
            continue;
        };
        if !with {
            *v = Json::Null;
            continue;
        }
        for f in v.as_array().into_iter().flatten() {
            if let Some(file) = f["id"].as_str() {
                found.insert(file.to_string());
            }
        }
    }
}

struct Writer<'a> {
    conn: &'a Connection,
    env: &'a Env,
    ws: &'a str,
    with_files: bool,
    zip: Zip,
    parts: Vec<Part>,
    files: HashSet<String>,
}

impl Writer<'_> {
    fn records(&mut self, n: usize, c: &Collection) -> anyhow::Result<()> {
        let schema = self
            .env
            .reg
            .schema(&c.schema_id)
            .ok_or_else(|| {
                anyhow::anyhow!("collection {} has unknown schema {}", c.id, c.schema_id)
            })?
            .clone();
        let user: Vec<Field> = c
            .fields
            .iter()
            .filter_map(|d| Field::new(d.clone()).ok())
            .collect();
        let (in_schema, in_user) = file_fields(&schema.fields, &user);
        let name = format::records_part(n);
        let (with, mut found) = (self.with_files, std::mem::take(&mut self.files));
        let mut out = start(&mut self.zip, &name, CompressionMethod::Deflated)?;
        let mut count = 0u64;
        transfer::each_record(self.conn, &schema, &c.id, |mut r| {
            files_of(&mut r.fields, &in_schema, with, &mut found);
            files_of(&mut r.extra, &in_user, with, &mut found);
            r.extra.retain(|_, v| !is_empty(v));
            let line = Line {
                id: r.id,
                created_at: r.created_at,
                updated_at: r.updated_at,
                deleted_at: r.deleted_at,
                fields: r.fields,
                extra: r.extra,
            };
            serde_json::to_writer(&mut out, &line)?;
            out.write_all(b"\n")?;
            count += 1;
            Ok(())
        })?;
        let mut p = part(name, out);
        p.collection = Some(c.id.clone());
        p.records = Some(count);
        self.parts.push(p);
        self.files = found;
        Ok(())
    }

    /// Descriptions of the files records name, and their bytes; a file whose bytes are
    /// gone from the disk is left out, and loading drops it from its record.
    fn files(&mut self) -> anyhow::Result<Vec<Row>> {
        let mut kept = Vec::new();
        for row in transfer::rows(self.conn, "files", self.ws)? {
            let id = row["id"].as_str().unwrap_or_default().to_string();
            if !self.files.contains(&id) || !row["deleted_at"].is_null() {
                continue;
            }
            let path = self.env.files.path(self.ws, &id);
            let Ok(mut src) = File::open(&path) else {
                tracing::warn!("export: file {} is missing on disk", path.display());
                continue;
            };
            let name = format::file_part(kept.len());
            let mut out = start(&mut self.zip, &name, CompressionMethod::Stored)?;
            std::io::copy(&mut src, &mut out)?;
            let mut p = part(name, out);
            p.file = Some(id);
            self.parts.push(p);
            kept.push(row);
        }
        Ok(kept)
    }

    fn json(&mut self, name: &str, value: &impl serde::Serialize) -> anyhow::Result<Part> {
        let mut out = start(&mut self.zip, name, CompressionMethod::Deflated)?;
        serde_json::to_writer(&mut out, value)?;
        Ok(part(name.to_string(), out))
    }
}

/// The manifest's packages and schema fields, for the collections written.
fn used(
    env: &Env,
    list: &[Collection],
) -> (BTreeMap<String, String>, BTreeMap<String, Vec<FieldSig>>) {
    let (mut packages, mut schemas) = (BTreeMap::new(), BTreeMap::new());
    for c in list {
        let Some(s) = env.reg.schema(&c.schema_id) else {
            continue;
        };
        if let Some(p) = env.reg.packages.get(&s.package) {
            packages.insert(p.id.clone(), p.version.clone());
        }
        let sigs = s
            .fields
            .iter()
            .map(|f| FieldSig {
                id: f.id().to_string(),
                type_id: f.def.type_id.clone(),
            })
            .collect();
        schemas.insert(s.id.clone(), sigs);
    }
    (packages, schemas)
}

/// Write the workspace to `out`; the name for the download comes back.
pub fn write(
    conn: &Connection,
    env: &Env,
    caller: &Caller,
    ws_id: &str,
    with_files: bool,
    out: &Path,
) -> Result<String, ApiError> {
    let a = access::workspace(conn, env, caller, ws_id, Need::Read)?;
    a.require(WORKSPACE_EXPORT, &Scope::Workspace)?;
    let file = File::create(out).map_err(|e| anyhow::anyhow!("export file: {e}"))?;
    let list = collections::list(conn, ws_id)?;
    let mut w = Writer {
        conn,
        env,
        ws: ws_id,
        with_files,
        zip: ZipWriter::new(BufWriter::new(file)),
        parts: Vec::new(),
        files: HashSet::new(),
    };
    for (n, c) in list.iter().enumerate() {
        w.records(n, c)?;
    }
    let mut tables = BTreeMap::new();
    for t in TABLES.iter().filter(|t| **t != "files") {
        let mut rows = transfer::rows(conn, t, ws_id)?;
        rows.retain(|r| !about_member(r));
        tables.insert(t.to_string(), rows);
    }
    tables.insert("files".to_string(), w.files()?);
    let structure = Structure {
        workspace: ws_id.to_string(),
        members: transfer::member_ids(conn, ws_id)?,
        tables,
    };
    let p = w.json(format::STRUCTURE, &structure)?;
    w.parts.insert(0, p);
    let (packages, schemas) = used(env, &list);
    let now = now_ms();
    let manifest = Manifest {
        format: format::FORMAT.into(),
        version: format::VERSION,
        crm: crate::ASSET_VERSION.into(),
        exported_at: now,
        name: a.ws.name.clone(),
        files: with_files,
        packages,
        schemas,
        parts: std::mem::take(&mut w.parts),
    };
    w.json(format::MANIFEST, &manifest)?;
    w.zip
        .finish()
        .and_then(|b| b.into_inner().map_err(|e| e.into_error().into()))
        .map_err(|e| anyhow::anyhow!("export file: {e}"))?;
    let day = crate::fields::format_datetime(now);
    Ok(format!("{}-{}.crm", a.ws.name, &day[..10]))
}
