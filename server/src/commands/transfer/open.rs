//! Reading a workspace file before anything is written (docs/046): the archive and its
//! limits, the manifest, every part against its size and hash, the schemas against the
//! server's, the structure, and the IDs of every record. File bytes go straight to their
//! place on disk under new IDs; a refusal removes them.

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

use serde_json::Value as Json;
use sha2::{Digest, Sha256};

use super::archive::{archive, entries, manifest, parts_agree, small_json, Archive, Reader};
use super::check;
use super::format::{self, Line, Manifest, Problems, Structure};
use super::remap::{is_id, Ids};
use crate::db::transfer::TABLES;
use crate::error::ApiError;
use crate::files::{ensure_parent, sniff, Store};
use crate::packages::Registry;

/// A file read and checked, ready to be written.
pub struct Opened {
    pub path: PathBuf,
    pub manifest: Manifest,
    pub structure: Structure,
    pub ids: Ids,
    /// Old record ID → old collection ID.
    pub records: HashMap<String, String>,
    /// Records parts by old collection ID.
    pub parts: HashMap<String, String>,
    /// The new workspace's folder of files, filled already.
    pub files_dir: PathBuf,
    pub fresh: Fresh,
}

/// What the new workspace will be, known before the file is read.
pub struct Fresh {
    pub workspace: String,
    pub member: String,
}

/// Read the file and check everything that needs no database.
pub fn open(path: &Path, reg: &Registry, store: &Store, fresh: Fresh) -> Result<Opened, ApiError> {
    let (mut zip, len) = archive(path)?;
    let names = entries(&mut zip, len)?;
    let m = manifest(&mut zip)?;
    let mut p = Problems::default();
    parts_agree(&m, &names, &mut p);
    check::schemas(reg, &m, &mut p);
    let part_of = |name: &str| m.parts.iter().find(|x| x.name == name);
    let Some(sp) = part_of(format::STRUCTURE) else {
        p.add(format::STRUCTURE, "missing");
        return Err(p.into_error());
    };
    let (structure, bytes) =
        small_json::<Structure>(&mut zip, format::STRUCTURE, format::MAX_STRUCTURE)?;
    if bytes.len() as u64 != sp.size || hex::encode(Sha256::digest(&bytes)) != sp.sha256 {
        p.add(
            format::STRUCTURE,
            "damaged: its hash differs from the manifest",
        );
    }
    let mut ids = new_ids(reg, &m, &structure, &fresh, &mut p);
    let records = record_ids(&mut zip, &m, &mut ids, &mut p);
    let files_dir = store.dir.join(&fresh.workspace);
    if p.is_empty() {
        extract_files(
            &mut zip,
            &m,
            &structure,
            &ids,
            store,
            &fresh.workspace,
            &mut p,
        );
    }
    if !p.is_empty() {
        let _ = std::fs::remove_dir_all(&files_dir);
        return Err(p.into_error());
    }
    let parts = m
        .parts
        .iter()
        .filter_map(|x| Some((x.collection.clone()?, x.name.clone())))
        .collect();
    Ok(Opened {
        path: path.to_path_buf(),
        manifest: m,
        structure,
        ids,
        records,
        parts,
        files_dir,
        fresh,
    })
}

/// New IDs for every entity of the structure, and the structure checked.
fn new_ids(
    reg: &Registry,
    m: &Manifest,
    structure: &Structure,
    fresh: &Fresh,
    p: &mut Problems,
) -> Ids {
    let mut ids = Ids::new(&structure.members, &fresh.member);
    ids.set(&structure.workspace, &fresh.workspace);
    for (table, rows) in &structure.tables {
        if !TABLES.contains(&table.as_str()) {
            p.add(format::STRUCTURE, format!("unknown table `{table}`"));
            continue;
        }
        for (n, row) in rows.iter().enumerate() {
            let id = row.get("id").and_then(Json::as_str).unwrap_or_default();
            if ids.fresh(id).is_none() {
                p.add(format!("{table}.{n}"), "no ID, or the same ID twice");
            }
        }
    }
    check::structure(reg, m, structure, p);
    ids
}

/// A structure without records or files, held in memory: a build of the marketplace
/// (docs/072), checked as a file's structure is. `fresh` names the workspace it goes
/// to, which may be one that exists, and the member who installs it.
pub fn from_structure(
    reg: &Registry,
    m: Manifest,
    structure: Structure,
    fresh: Fresh,
) -> Result<Opened, ApiError> {
    let mut p = Problems::default();
    check::schemas(reg, &m, &mut p);
    let ids = new_ids(reg, &m, &structure, &fresh, &mut p);
    if !p.is_empty() {
        return Err(p.into_error());
    }
    Ok(Opened {
        path: PathBuf::new(),
        manifest: m,
        structure,
        ids,
        records: HashMap::new(),
        parts: HashMap::new(),
        files_dir: PathBuf::new(),
        fresh,
    })
}

/// Pass one over the records: each line is a record with a new ID; the parts match
/// the manifest.
fn record_ids(
    zip: &mut Archive,
    m: &Manifest,
    ids: &mut Ids,
    p: &mut Problems,
) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for part in m.parts.iter().filter(|x| x.collection.is_some()) {
        let coll = part.collection.clone().unwrap_or_default();
        if ids.get(&coll).is_none() {
            p.add(&part.name, "its collection is not in the structure");
            continue;
        }
        let Ok(e) = zip.by_name(&part.name) else {
            continue;
        };
        let mut r = BufReader::new(Reader::new(e, part));
        let (mut line, mut n) = (Vec::new(), 0u64);
        loop {
            line.clear();
            match r.read_until(b'\n', &mut line) {
                Ok(0) => break,
                Ok(_) => {}
                Err(_) => {
                    p.add(&part.name, "cannot be read");
                    break;
                }
            }
            n += 1;
            if line.len() as u64 > format::MAX_LINE {
                p.add(format!("{} line {n}", part.name), "too long");
                continue;
            }
            match serde_json::from_slice::<Line>(&line) {
                Ok(l) if is_id(&l.id) && ids.fresh(&l.id).is_some() => {
                    out.insert(l.id, coll.clone());
                }
                Ok(_) => p.add(
                    format!("{} line {n}", part.name),
                    "no ID, or the same ID twice",
                ),
                Err(e) => p.add(format!("{} line {n}", part.name), e),
            }
        }
        if part.records != Some(n) {
            p.add(
                &part.name,
                "the number of records differs from the manifest",
            );
        }
        if !r.into_inner().matches(part) {
            p.add(&part.name, "damaged: its hash differs from the manifest");
        }
    }
    out
}

/// File bytes into the new workspace's folder under new IDs; each is told by its first
/// bytes, as an upload is.
fn extract_files(
    zip: &mut Archive,
    m: &Manifest,
    s: &Structure,
    ids: &Ids,
    store: &Store,
    ws: &str,
    p: &mut Problems,
) {
    for part in m.parts.iter().filter(|x| x.file.is_some()) {
        let old = part.file.as_deref().unwrap_or_default();
        let Some(new) = ids.get(old) else {
            p.add(&part.name, "its file is not described in the structure");
            continue;
        };
        if part.size > store.max_file {
            p.add(&part.name, "larger than a file may be on this server");
            continue;
        }
        let declared = s
            .tables
            .get("files")
            .into_iter()
            .flatten()
            .find(|r| r.get("id").and_then(Json::as_str) == Some(old))
            .and_then(|r| r.get("type").and_then(Json::as_str));
        let dest = store.path(ws, new);
        let done = (|| -> anyhow::Result<bool> {
            ensure_parent(&dest)?;
            let e = zip.by_name(&part.name)?;
            let mut r = Reader::new(e, part);
            let mut out = File::create(&dest)?;
            let mut head = Vec::with_capacity(16);
            (&mut r).take(16).read_to_end(&mut head)?;
            if sniff(&head).is_none() || sniff(&head) != declared {
                return Ok(false);
            }
            std::io::Write::write_all(&mut out, &head)?;
            std::io::copy(&mut r, &mut out)?;
            Ok(r.matches(part))
        })();
        match done {
            Ok(true) => {}
            Ok(false) => p.add(&part.name, "damaged, or not a PDF, PNG, JPEG or WebP file"),
            Err(e) => p.add(&part.name, e),
        }
    }
}
