//! Where uploaded files live (docs/034): `<dir>/<workspace>/<file id>`, written first into
//! `<dir>/tmp` and moved in place once the upload is accepted. The limits come from the
//! environment. What a file is, is told by its first bytes, never by the client.

use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Store {
    pub dir: PathBuf,
    /// Bytes one file may have.
    pub max_file: u64,
    /// Bytes all files of one workspace may have.
    pub max_workspace: u64,
}

impl Store {
    pub fn path(&self, ws: &str, id: &str) -> PathBuf {
        self.dir.join(ws).join(id)
    }

    /// Every file of one workspace.
    pub fn workspace_dir(&self, ws: &str) -> PathBuf {
        self.dir.join(ws)
    }

    pub fn tmp_dir(&self) -> PathBuf {
        self.dir.join("tmp")
    }
}

/// The type of a file by its first bytes; `None` for a kind not taken.
pub fn sniff(head: &[u8]) -> Option<&'static str> {
    if head.starts_with(b"%PDF-") {
        Some("application/pdf")
    } else if head.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if head.starts_with(b"\xff\xd8\xff") {
        Some("image/jpeg")
    } else if head.len() >= 12 && &head[..4] == b"RIFF" && &head[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

/// A name safe to keep and to send back: the last part of a path, without control
/// characters, at most 255 characters; "file" when nothing is left.
pub fn clean_name(raw: &str) -> String {
    let last = raw.rsplit(['/', '\\']).next().unwrap_or_default();
    let name: String = last.chars().filter(|c| !c.is_control()).take(255).collect();
    let name = name.trim();
    if name.is_empty() || name == "." || name == ".." {
        "file".into()
    } else {
        name.to_string()
    }
}

/// Remove files from disk; one already gone is not an error.
pub fn remove_all(paths: &[PathBuf]) {
    for p in paths {
        if let Err(e) = std::fs::remove_file(p) {
            if e.kind() != std::io::ErrorKind::NotFound {
                tracing::warn!("file {}: {e}", p.display());
            }
        }
    }
}

/// Make the folder of a path.
pub fn ensure_parent(p: &Path) -> std::io::Result<()> {
    match p.parent() {
        Some(d) => std::fs::create_dir_all(d),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_are_told_by_their_first_bytes() {
        assert_eq!(sniff(b"%PDF-1.7\n..."), Some("application/pdf"));
        assert_eq!(sniff(b"\x89PNG\r\n\x1a\n\0\0"), Some("image/png"));
        assert_eq!(sniff(b"\xff\xd8\xff\xe0"), Some("image/jpeg"));
        assert_eq!(sniff(b"RIFF\0\0\0\0WEBPVP8 "), Some("image/webp"));
        assert_eq!(sniff(b"<html><script>"), None);
        assert_eq!(sniff(b"PK\x03\x04"), None, "docx and zip are not taken");
        assert_eq!(sniff(b""), None);
    }

    #[test]
    fn names_lose_paths_and_control_characters() {
        assert_eq!(clean_name("C:\\Users\\a\\passport.pdf"), "passport.pdf");
        assert_eq!(clean_name("../../etc/passwd"), "passwd");
        assert_eq!(clean_name("a\u{0}b\n.pdf"), "ab.pdf");
        assert_eq!(clean_name(".."), "file");
        assert_eq!(clean_name("   "), "file");
        assert_eq!(clean_name(&"я".repeat(300)).chars().count(), 255);
    }
}
