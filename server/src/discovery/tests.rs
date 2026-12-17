//! The reference must be a well-formed OpenAPI 3.1 document: every `$ref` resolves,
//! every operation has a unique ID and responses, every path parameter is declared.

use serde_json::Value as Json;
use std::collections::BTreeSet;

/// Problems of an OpenAPI document; empty when it is well-formed.
pub fn check(doc: &Json) -> Vec<String> {
    let mut problems = Vec::new();
    if doc["openapi"] != "3.1.0" {
        problems.push("openapi is not 3.1.0".into());
    }
    for key in ["title", "version"] {
        if !doc["info"][key].is_string() {
            problems.push(format!("info.{key} missing"));
        }
    }
    let mut refs = Vec::new();
    collect_refs(doc, &mut refs);
    for r in refs {
        let Some(pointer) = r.strip_prefix('#') else {
            problems.push(format!("external $ref {r}"));
            continue;
        };
        if doc.pointer(&pointer.replace('~', "~0")).is_none() {
            problems.push(format!("$ref {r} does not resolve"));
        }
    }
    let mut ids = BTreeSet::new();
    let Some(paths) = doc["paths"].as_object() else {
        problems.push("no paths".into());
        return problems;
    };
    for (path, item) in paths {
        if !path.starts_with('/') {
            problems.push(format!("path {path} must start with /"));
        }
        let in_path: BTreeSet<&str> = path
            .split('/')
            .filter_map(|p| p.strip_prefix('{')?.strip_suffix('}'))
            .collect();
        for (method, o) in item.as_object().into_iter().flatten() {
            if !["get", "post", "patch", "put", "delete"].contains(&method.as_str()) {
                problems.push(format!("{path}: unknown method {method}"));
                continue;
            }
            let id = o["operationId"].as_str().unwrap_or_default();
            if id.is_empty() || !ids.insert(id.to_string()) {
                problems.push(format!(
                    "{method} {path}: operationId missing or repeated: {id:?}"
                ));
            }
            if o["responses"].as_object().is_none_or(|r| r.is_empty()) {
                problems.push(format!("{method} {path}: no responses"));
            }
            let declared: BTreeSet<&str> = o["parameters"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|p| p["in"] == "path")
                .filter_map(|p| p["name"].as_str())
                .collect();
            if declared != in_path {
                problems.push(format!(
                    "{method} {path}: path parameters {declared:?} vs {in_path:?}"
                ));
            }
        }
    }
    problems
}

fn collect_refs(v: &Json, out: &mut Vec<String>) {
    match v {
        Json::Object(m) => {
            if let Some(Json::String(r)) = m.get("$ref") {
                out.push(r.clone());
            }
            m.values().for_each(|x| collect_refs(x, out));
        }
        Json::Array(a) => a.iter().for_each(|x| collect_refs(x, out)),
        _ => {}
    }
}
