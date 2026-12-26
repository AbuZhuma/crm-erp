//! The archive of a workspace file (docs/046) and its limits: parts unpacked no further
//! than their declared sizes, hashed on the way, the manifest read first.

use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use serde_json::Value as Json;
use sha2::{Digest, Sha256};
use zip::ZipArchive;

use super::format::{self, Manifest, Part, Problems};
use crate::error::ApiError;

/// A part read through: unpacked no further than its declared size, hashed.
pub struct Reader<R: Read> {
    inner: std::io::Take<R>,
    size: u64,
    hash: Sha256,
}

impl<R: Read> Read for Reader<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.size += n as u64;
        self.hash.update(&buf[..n]);
        Ok(n)
    }
}

impl<R: Read> Reader<R> {
    pub fn new(inner: R, part: &Part) -> Self {
        Reader {
            inner: inner.take(part.size + 1),
            size: 0,
            hash: Sha256::new(),
        }
    }

    /// The part was what the manifest says.
    pub fn matches(self, part: &Part) -> bool {
        self.size == part.size && hex::encode(self.hash.finalize()) == part.sha256
    }
}

pub fn bad_file(message: &str) -> ApiError {
    let mut p = Problems::default();
    p.add("file", message);
    p.into_error()
}

pub type Archive = ZipArchive<File>;

pub fn archive(path: &Path) -> Result<(Archive, u64), ApiError> {
    let file = File::open(path).map_err(|e| anyhow::anyhow!("import file: {e}"))?;
    let len = file
        .metadata()
        .map_err(|e| anyhow::anyhow!("import file: {e}"))?
        .len();
    let zip = ZipArchive::new(file).map_err(|_| bad_file("not a crm workspace file"))?;
    Ok((zip, len))
}

/// Names and unpacked sizes of the parts, within the limits.
pub fn entries(zip: &mut Archive, len: u64) -> Result<HashMap<String, u64>, ApiError> {
    if zip.len() > format::MAX_PARTS + 2 {
        return Err(bad_file("too many parts"));
    }
    let most = (len * format::MAX_RATIO).max(256 << 20);
    let (mut out, mut total) = (HashMap::new(), 0u64);
    for i in 0..zip.len() {
        let e = zip
            .by_index(i)
            .map_err(|_| bad_file("a part cannot be read"))?;
        total = total.saturating_add(e.size());
        let name = e
            .name()
            .map_err(|_| bad_file("a part has a bad name"))?
            .into_owned();
        out.insert(name, e.size());
    }
    if total > most {
        return Err(bad_file("the file unpacks to too much"));
    }
    Ok(out)
}

pub fn small_json<T: serde::de::DeserializeOwned>(
    zip: &mut Archive,
    name: &str,
    max: u64,
) -> Result<(T, Vec<u8>), ApiError> {
    let e = zip
        .by_name(name)
        .map_err(|_| bad_file(&format!("{name} is missing")))?;
    let mut bytes = Vec::new();
    e.take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| bad_file(&format!("{name} cannot be read")))?;
    if bytes.len() as u64 > max {
        return Err(bad_file(&format!("{name} is too large")));
    }
    let value = serde_json::from_slice(&bytes).map_err(|e| bad_file(&format!("{name}: {e}")))?;
    Ok((value, bytes))
}

pub fn manifest(zip: &mut Archive) -> Result<Manifest, ApiError> {
    let (head, _) = small_json::<Json>(zip, format::MANIFEST, format::MAX_MANIFEST)?;
    if head["format"] != format::FORMAT {
        return Err(bad_file("not a crm workspace file"));
    }
    match head["version"].as_u64() {
        Some(v) if v == u64::from(format::VERSION) => {}
        Some(v) if v > u64::from(format::VERSION) => {
            return Err(bad_file("made by a newer crm; update this server first"))
        }
        _ => return Err(bad_file("unknown version of the format")),
    }
    serde_json::from_value(head).map_err(|e| bad_file(&format!("{}: {e}", format::MANIFEST)))
}

/// Every part the archive has is in the manifest, and the other way round.
pub fn parts_agree(m: &Manifest, names: &HashMap<String, u64>, p: &mut Problems) {
    for part in &m.parts {
        match names.get(&part.name) {
            None => p.add(&part.name, "missing from the file"),
            Some(size) if *size != part.size => p.add(&part.name, "size differs from the manifest"),
            Some(_) => {}
        }
    }
    for name in names.keys() {
        if name != format::MANIFEST && !m.parts.iter().any(|x| &x.name == name) {
            p.add(name, "not in the manifest");
        }
    }
}
