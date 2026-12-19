//! Pages of the interface itself (docs/015): the home page with the user's workspaces,
//! the workspace application, and what its scripts load once per version.

pub mod assets;
mod boot;
pub mod home;
pub mod worker;
pub mod workspace;

use axum::body::to_bytes;
use serde::Serialize;
use serde_json::Value as Json;

use crate::error::ApiResult;

/// What a command run from a page answered: its JSON, or the error code to explain.
pub async fn outcome(resp: ApiResult) -> Result<Json, &'static str> {
    let resp = resp.map_err(|e| e.code)?;
    let bytes = to_bytes(resp.into_body(), 1 << 20)
        .await
        .map_err(|_| "internal")?;
    serde_json::from_slice(&bytes).map_err(|_| "internal")
}

/// JSON for a `<script type="application/json">` block. `<`, `>` and `&` become `\u`
/// escapes, so no value can close the element or open another; JSON still reads the same.
/// This is why the template may print it unescaped.
pub fn script_json(value: &impl Serialize) -> String {
    let text = serde_json::to_string(value).unwrap_or_else(|_| "null".into());
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '<' => out.push_str("\\u003c"),
            '>' => out.push_str("\\u003e"),
            '&' => out.push_str("\\u0026"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn script_json_cannot_close_the_script() {
        let v = serde_json::json!({ "name": "</script><script>alert(1)</script>&" });
        let text = super::script_json(&v);
        assert!(!text.contains('<') && !text.contains('>') && !text.contains('&'));
        let back: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(back, v);
    }
}
