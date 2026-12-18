//! Checks of the interface strings and language choice.

use super::*;

#[test]
fn every_language_is_complete_and_consistent() {
    let reference = Lang::En.strings().entries();
    for lang in Lang::ALL {
        let s = lang.strings();
        assert_eq!(Lang::from_tag(s.code), Some(lang));
        for ((key, value), (_, ref_value)) in s.entries().iter().zip(&reference) {
            assert!(!value.trim().is_empty(), "{lang:?}.{key} is empty");
            assert_eq!(
                value.matches("{}").count(),
                ref_value.matches("{}").count(),
                "{lang:?}.{key}: placeholders differ from English"
            );
        }
        assert!(s.months.iter().all(|m| !m.is_empty()));
    }
}

/// `{name}` placeholders in a string, sorted.
fn placeholders(s: &str) -> Vec<&str> {
    let mut out: Vec<&str> = s
        .split('{')
        .skip(1)
        .filter_map(|p| p.split_once('}').map(|(name, _)| name))
        .collect();
    out.sort_unstable();
    out
}

#[test]
fn script_strings_match_in_every_language() {
    let reference = Lang::En.ui();
    for lang in Lang::ALL {
        let ui = lang.ui();
        let keys: Vec<&str> = ui.iter().map(|(k, _)| *k).collect();
        let ref_keys: Vec<&str> = reference.iter().map(|(k, _)| *k).collect();
        assert_eq!(keys, ref_keys, "{lang:?}: keys differ from English");
        for ((key, value), (_, ref_value)) in ui.iter().zip(reference) {
            assert!(!value.trim().is_empty(), "{lang:?}.{key} is empty");
            assert_eq!(
                placeholders(value),
                placeholders(ref_value),
                "{lang:?}.{key}"
            );
        }
        let mut sorted = keys.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), keys.len(), "{lang:?}: a key repeats");
    }
}

/// Every `t("key")` in the scripts that use `core/i18n.js` has a string.
#[test]
fn scripts_use_only_known_strings() {
    let known: std::collections::HashSet<&str> = Lang::En.ui().iter().map(|(k, _)| *k).collect();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../web/js");
    let mut missing = Vec::new();
    let mut stack = vec![root];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            if path.extension().is_none_or(|e| e != "js") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            // Only modules on the shared strings; the API reference page has its own.
            if !text.contains("i18n.js\"") {
                continue;
            }
            for (at, _) in text.match_indices("t(\"") {
                // `t(` itself, not the end of `get(` or `.closest(`.
                let before = text[..at].chars().next_back();
                if before.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.') {
                    continue;
                }
                let rest = &text[at + 3..];
                let Some((key, _)) = rest.split_once('"') else {
                    continue;
                };
                let is_key = !key.is_empty()
                    && key
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
                if is_key && !known.contains(key) {
                    missing.push(format!("{}: {key}", path.display()));
                }
            }
        }
    }
    assert!(
        missing.is_empty(),
        "strings missing in i18n/ui_*.rs:\n{}",
        missing.join("\n")
    );
}

#[test]
fn negotiation() {
    assert_eq!(Lang::negotiate("en-US,en;q=0.9,ru;q=0.8"), Some(Lang::En));
    assert_eq!(Lang::negotiate("de;q=1,ru;q=0.5"), Some(Lang::Ru));
    assert_eq!(Lang::negotiate("de"), None);
}

#[test]
fn dates() {
    assert_eq!(
        Lang::Ru.strings().date("2026-12-17T06:00:00Z"),
        "17 декабря 2026"
    );
    assert_eq!(
        Lang::En.strings().date("2026-12-17T06:00:00Z"),
        "December 17, 2026"
    );
}

#[test]
fn next_is_local_only() {
    assert_eq!(safe_next(Some("/profile")), "/profile");
    assert_eq!(safe_next(Some("//evil.com")), "/");
    assert_eq!(safe_next(Some("https://evil.com")), "/");
    assert_eq!(safe_next(None), "/");
}
