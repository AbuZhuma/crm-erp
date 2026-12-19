//! `asset-strip <from> <to>`: copies the web client, with comments, indentation and empty
//! lines taken out of JavaScript and CSS. Run when the Docker image is built (docs/023):
//! the repository keeps the commented source, users download the short one.

mod css;
mod js;
mod out;

use std::fs;
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [from, to] = args.as_slice() else {
        eprintln!("usage: asset-strip <from> <to>");
        return ExitCode::from(2);
    };
    let mut sizes = (0, 0);
    match copy(Path::new(from), Path::new(to), &mut sizes) {
        Ok(()) => {
            println!("asset-strip: {} → {} bytes of JS and CSS", sizes.0, sizes.1);
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("asset-strip: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Text in, shorter text or the reason it could not be read.
type Strip = fn(&str) -> Result<String, String>;

fn copy(from: &Path, to: &Path, sizes: &mut (usize, usize)) -> Result<(), String> {
    fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
    let mut entries: Vec<_> = fs::read_dir(from)
        .map_err(|e| format!("{}: {e}", from.display()))?
        .collect::<Result<_, _>>()
        .map_err(|e| format!("{}: {e}", from.display()))?;
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let src = entry.path();
        let dst = to.join(entry.file_name());
        if src.is_dir() {
            copy(&src, &dst, sizes)?;
            continue;
        }
        let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("");
        let strip: Option<Strip> = match ext {
            "js" | "mjs" => Some(js::strip),
            "css" => Some(css::strip),
            _ => None,
        };
        let Some(strip) = strip else {
            fs::copy(&src, &dst).map_err(|e| format!("{}: {e}", src.display()))?;
            continue;
        };
        let text = fs::read_to_string(&src).map_err(|e| format!("{}: {e}", src.display()))?;
        let short = strip(&text).map_err(|e| format!("{}: {e}", src.display()))?;
        sizes.0 += text.len();
        sizes.1 += short.len();
        fs::write(&dst, short).map_err(|e| format!("{}: {e}", dst.display()))?;
    }
    Ok(())
}
