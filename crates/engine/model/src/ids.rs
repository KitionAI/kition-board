//! The ids an agent reads and writes (decision D1 of the canvas kits, rule R1 of the agent
//! interface): an element is `shape:<identity>` and a page `page:<identity>`, the identity being
//! the object's id in the KDM state. The schema declares them as the types' tool ids (`toolId`, over
//! the read-only `id` field every element and page holds), so whatever an agent reads (the inspect
//! and query tools, a step's result, a receipt) names them so; this module takes them back in a
//! command's parameters. The editor names its objects by their KDM state ids, as it reads them.
//!
//! [`untyped`] is the one place an agent's parameters are read for ids: every parameter that names
//! an element or a page ([`crate::acts::object_types`]) must hold the typed id, and gets the
//! identity in its place; a bare or wrongly typed id is refused naming the one form.

use serde_json::Value;

/// An element's id: `shape:<identity>`.
pub const SHAPE: &str = "shape:";
/// A page's id: `page:<identity>`.
pub const PAGE: &str = "page:";

/// The prefix of an object type's id.
fn prefix(ty: &str) -> Option<&'static str> {
    match ty {
        "Element" => Some(SHAPE),
        "Page" => Some(PAGE),
        _ => None,
    }
}

/// `id` as an agent reads it: `shape:<identity>`.
pub fn shape(id: &str) -> String {
    format!("{SHAPE}{id}")
}

/// `id` as an agent reads it: `page:<identity>`.
pub fn page(id: &str) -> String {
    format!("{PAGE}{id}")
}

fn words(types: &[&str]) -> String {
    let forms: Vec<String> = types
        .iter()
        .filter_map(|ty| prefix(ty))
        .map(|prefix| match prefix {
            SHAPE => "an element's `shape:…`".to_owned(),
            _ => "a page's `page:…`".to_owned(),
        })
        .collect();
    forms.join(" or ")
}

/// The identity a typed id names, `text` without its prefix; refused when it has none of `types`'.
fn one(text: &str, at: &str, types: &[&str]) -> Result<String, String> {
    for ty in types {
        if let Some(identity) = prefix(ty).and_then(|prefix| text.strip_prefix(prefix)).filter(|identity| !identity.is_empty()) {
            return Ok(identity.to_owned());
        }
    }
    Err(format!("`{at}` is {text:?}: it takes {} id, as board_inspect and board_query read it", words(types)))
}

/// Rewrites the ids at `path` (`a.b`, `a[].b`, a list of ids at its end) in `value`.
fn walk(value: &mut Value, path: &[&str], at: &str, types: &[&str]) -> Result<(), String> {
    let Some((head, rest)) = path.split_first() else {
        return match value {
            Value::String(text) => {
                *text = one(text, at, types)?;
                Ok(())
            }
            Value::Array(items) => {
                for item in items {
                    if let Value::String(text) = item {
                        *text = one(text, at, types)?;
                    }
                }
                Ok(())
            }
            _ => Ok(()),
        };
    };
    let (name, each) = match head.strip_suffix("[]") {
        Some(name) => (name, true),
        None => (*head, false),
    };
    let Some(inner) = value.get_mut(name) else { return Ok(()) };
    let at = if at.is_empty() { name.to_owned() } else { format!("{at}.{name}") };
    if each {
        if let Value::Array(items) = inner {
            for item in items {
                walk(item, rest, &at, types)?;
            }
        }
        Ok(())
    } else {
        walk(inner, rest, &at, types)
    }
}

/// An agent's parameters of `command` with every element and page id it names as the identity
/// the engine reads; refused, naming the one form, when one is not typed as its parameter takes it.
pub fn untyped(command: &str, params: &Value) -> Result<Value, String> {
    let mut out = params.clone();
    for (path, types) in crate::acts::object_types(command) {
        if !types.iter().any(|ty| prefix(ty).is_some()) {
            continue;
        }
        let parts: Vec<&str> = path.split('.').collect();
        walk(&mut out, &parts, "", types)?;
    }
    Ok(out)
}

/// [`untyped`] for what an agent's guard asks about: a typed id is read as its identity and any
/// other value is left as it is (the step itself refuses it when it runs).
pub fn lenient(command: &str, params: &Value) -> Value {
    fn strip(value: &mut Value) {
        match value {
            Value::String(text) => {
                if let Some(identity) = text.strip_prefix(SHAPE).or_else(|| text.strip_prefix(PAGE)).filter(|identity| !identity.is_empty()) {
                    *text = identity.to_owned();
                }
            }
            Value::Array(items) => items.iter_mut().for_each(strip),
            Value::Object(map) => map.values_mut().for_each(strip),
            _ => {}
        }
    }
    let _ = command;
    let mut out = params.clone();
    strip(&mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn typed_ids_are_read_as_identities_and_bare_ones_are_refused() {
        let params = json!({ "ids": ["shape:a", "shape:b"], "page": "page:p" });
        assert_eq!(untyped("edit.delete", &json!({ "ids": ["shape:a", "shape:b"] })).unwrap(), json!({ "ids": ["a", "b"] }));
        assert_eq!(untyped("element.add", &json!({ "page": "page:p", "elements": [{ "parent": "shape:f" }] })).unwrap()["page"], "p");
        let error = untyped("edit.delete", &json!({ "ids": ["a"] })).unwrap_err();
        assert!(error.contains("`ids` is \"a\": it takes an element's `shape:…` id"), "{error}");
        let error = untyped("element.add", &json!({ "page": "shape:p", "elements": [] })).unwrap_err();
        assert!(error.contains("a page's `page:…`"), "{error}");
        assert_eq!(lenient("x", &params), json!({ "ids": ["a", "b"], "page": "p" }));
    }
}
