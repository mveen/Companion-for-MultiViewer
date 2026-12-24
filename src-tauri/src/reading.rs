//! Reads single values from the data of MultiViewer. The F1 feed is loose about their form: a number or
//! a yes/no can also be text, and a list can be an object with digits as keys. Every part of the core
//! reads them here, so that they all understand the same forms.

use serde_json::Value;

/// The text, or empty.
pub fn text(value: Option<&Value>) -> &str {
    value.and_then(Value::as_str).unwrap_or("")
}

/// A whole number: `12` or `"12"`.
pub fn number(value: Option<&Value>) -> Option<u32> {
    match value? {
        Value::Number(n) => n.as_u64().and_then(|n| u32::try_from(n).ok()),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

/// Yes or no: `true` or `"true"`; anything else is no.
pub fn flag(value: Option<&Value>) -> bool {
    match value {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => s == "true",
        _ => false,
    }
}

/// Element `i` of a list, or of an object with digits as keys.
pub fn item(value: Option<&Value>, i: usize) -> Option<&Value> {
    match value? {
        Value::Array(items) => items.get(i),
        Value::Object(map) => map.get(&i.to_string()),
        _ => None,
    }
}

/// All elements in order, of a list or of an object with digits as keys.
pub fn items(value: Option<&Value>) -> Vec<&Value> {
    match value {
        Some(Value::Array(items)) => items.iter().collect(),
        Some(Value::Object(map)) => {
            let mut items: Vec<(u32, &Value)> =
                map.iter().filter_map(|(k, v)| k.parse().ok().map(|i| (i, v))).collect();
            items.sort_by_key(|(i, _)| *i);
            items.into_iter().map(|(_, v)| v).collect()
        }
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn numbers_and_flags_can_also_be_text() {
        assert_eq!(number(Some(&json!(12))), Some(12));
        assert_eq!(number(Some(&json!(" 12 "))), Some(12));
        for bad in [json!(-1), json!(1.5), json!("LAP 12"), json!(null), json!(5_000_000_000_u64)] {
            assert_eq!(number(Some(&bad)), None, "{bad}");
        }
        assert!(flag(Some(&json!(true))) && flag(Some(&json!("true"))));
        for no in [json!(false), json!("false"), json!(1), json!(null)] {
            assert!(!flag(Some(&no)), "{no}");
        }
        assert_eq!((text(None), number(None), flag(None)), ("", None, false));
    }

    #[test]
    fn a_list_can_be_an_object_with_digits() {
        let list = json!(["a", "b"]);
        let object = json!({ "10": "c", "1": "b", "0": "a", "_kf": true });
        assert_eq!(item(Some(&list), 1), item(Some(&object), 1));
        assert_eq!(items(Some(&list)), [&json!("a"), &json!("b")]);
        // 10 comes after 1, and what is not a digit does not count.
        assert_eq!(items(Some(&object)), [&json!("a"), &json!("b"), &json!("c")]);
        assert!(items(Some(&json!("a"))).is_empty() && item(None, 0).is_none());
    }
}
