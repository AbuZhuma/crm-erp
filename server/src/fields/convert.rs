//! A value of one field type as a value of another, for a type change of an own table's
//! field (docs/056). A value the new type takes as it is stays as it is; otherwise plain
//! rules apply: numbers and text into each other, an option by its title (either way),
//! one option into a list of one and back, money into its amount. Nothing is guessed
//! beyond that: a value no rule fits makes the change fail, and nothing changes.

use serde_json::Value as Json;

use super::{Choice, Field};

fn options(f: &Field) -> &[Choice] {
    f.def.options.options.as_deref().unwrap_or_default()
}

fn is_choice(f: &Field) -> bool {
    matches!(f.def.type_id.as_str(), "core.choice" | "core.multi")
}

/// The option whose ID or title (in either language) is `text`, case aside.
fn option_for(f: &Field, text: &str) -> Option<String> {
    let text = text.trim().to_lowercase();
    options(f)
        .iter()
        .find(|o| {
            o.id.to_lowercase() == text
                || o.title.get("ru").to_lowercase() == text
                || o.title.get("en").to_lowercase() == text
        })
        .map(|o| o.id.clone())
}

/// The title of an option of `f`, as text.
fn title_of(f: &Field, id: &str) -> Option<String> {
    options(f)
        .iter()
        .find(|o| o.id == id)
        .map(|o| o.title.get("ru").to_string())
}

/// What the value could be in the new type, the likeliest first.
fn candidates(old: &Field, new: &Field, v: &Json) -> Vec<Json> {
    let mut out = Vec::new();
    // An option means its title to anything that is not a choice.
    if is_choice(old) && !is_choice(new) {
        match v {
            Json::String(id) => out.extend(title_of(old, id).map(Json::String)),
            Json::Array(ids) if ids.len() == 1 => out.extend(
                ids[0]
                    .as_str()
                    .and_then(|id| title_of(old, id))
                    .map(Json::String),
            ),
            _ => {}
        }
    }
    out.push(v.clone());
    match v {
        Json::String(s) => {
            let s = s.trim();
            if let Ok(n) = s.parse::<i64>() {
                out.push(Json::from(n));
            } else if let Some(n) = s
                .replace(',', ".")
                .parse::<f64>()
                .ok()
                .and_then(serde_json::Number::from_f64)
            {
                out.push(Json::Number(n));
            }
            if is_choice(new) {
                if let Some(id) = option_for(new, s) {
                    out.push(Json::Array(vec![Json::String(id.clone())]));
                    out.push(Json::String(id));
                }
            }
            out.push(Json::String(s.to_string()));
            out.push(Json::String(s.replace(',', ".")));
        }
        Json::Number(n) => out.push(Json::String(n.to_string())),
        Json::Bool(b) => out.push(Json::String(b.to_string())),
        Json::Array(a) if a.len() == 1 => out.push(a[0].clone()),
        Json::Object(o) => out.extend(o.get("amount").cloned()),
        _ => {}
    }
    if let Json::String(s) = v {
        if new.def.type_id == "core.multi" {
            out.push(Json::Array(vec![Json::String(s.clone())]));
        }
    }
    out
}

/// The value in the new type, as the server stores it; `None` if no rule fits.
pub fn convert(old: &Field, new: &Field, v: &Json) -> Option<Json> {
    candidates(old, new, v)
        .into_iter()
        .find_map(|c| new.canonical(&c).ok().filter(|x| !x.is_null()))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::fields::FieldDef;

    fn field(type_id: &str, options: Json) -> Field {
        let mut map = options.as_object().cloned().unwrap_or_default();
        map.insert("id".into(), json!("f1"));
        map.insert("type".into(), json!(type_id));
        map.insert("title".into(), json!("F"));
        Field::new(FieldDef::from_json(map, false).unwrap()).unwrap()
    }

    #[test]
    fn values_change_type_by_plain_rules() {
        let text = field("core.text", json!({}));
        let int = field("core.integer", json!({}));
        let dec = field("core.decimal", json!({ "scale": 2 }));
        let net = json!({ "options": [{ "id": "tg", "title": "Telegram" }, { "id": "ig", "title": "Instagram" }] });
        let choice = field("core.choice", net.clone());
        let multi = field("core.multi", net);

        assert_eq!(convert(&text, &int, &json!("42")), Some(json!(42)));
        assert_eq!(convert(&text, &int, &json!("4 2")), None);
        assert_eq!(convert(&text, &dec, &json!("12,5")), Some(json!("12.50")));
        assert_eq!(convert(&int, &text, &json!(7)), Some(json!("7")));
        assert_eq!(
            convert(&text, &choice, &json!("telegram")),
            Some(json!("tg"))
        );
        assert_eq!(convert(&text, &choice, &json!("VK")), None);
        assert_eq!(
            convert(&choice, &text, &json!("ig")),
            Some(json!("Instagram"))
        );
        assert_eq!(convert(&choice, &multi, &json!("ig")), Some(json!(["ig"])));
        assert_eq!(convert(&multi, &choice, &json!(["tg"])), Some(json!("tg")));
        assert_eq!(convert(&multi, &choice, &json!(["tg", "ig"])), None);
    }
}
