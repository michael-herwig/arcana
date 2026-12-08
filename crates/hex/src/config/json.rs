//! A reader value as JSON: the envelope's `serde_json::Value`, and the text
//! Python's `json.dumps` prints for a `config resolve` line.

use serde_json::{Map, Value};

use super::yaml::Yaml;
use crate::py::json_str;

/// The value as a JSON document value, keys in reader order.
#[must_use]
pub(crate) fn to_json(value: &Yaml) -> Value {
    match value {
        Yaml::Null => Value::Null,
        Yaml::Int(n) => n.to_json(),
        Yaml::Str(s) => Value::String(s.clone()),
        Yaml::List(items) => Value::Array(items.iter().map(to_json).collect()),
        Yaml::Map(map) => Value::Object(
            map.iter()
                .map(|(k, v)| (k.clone(), to_json(v)))
                .collect::<Map<_, _>>(),
        ),
    }
}

/// Python's `json.dumps(value)`: `", "` and `": "` separators, every non-ASCII character as `\uXXXX`.
#[must_use]
pub(crate) fn dumps(value: &Yaml) -> String {
    match value {
        Yaml::Null => "null".to_string(),
        Yaml::Int(n) => n.to_string(),
        Yaml::Str(s) => json_str(s),
        Yaml::List(items) => {
            let shown: Vec<_> = items.iter().map(dumps).collect();
            format!("[{}]", shown.join(", "))
        }
        Yaml::Map(map) => {
            let shown: Vec<_> = map
                .iter()
                .map(|(k, v)| format!("{}: {}", json_str(k), dumps(v)))
                .collect();
            format!("{{{}}}", shown.join(", "))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::int::Int;

    #[test]
    fn dumps_like_python_json_dumps() {
        let mut map = super::super::yaml::YMap::default();
        map.insert(
            "k\u{e9}".to_string(),
            Yaml::Str("a\"b\\\n\u{1}\u{1f600}".into()),
        );
        map.insert("n".to_string(), Yaml::Null);
        let value = Yaml::List(vec![
            Yaml::Map(map),
            Yaml::Int(Int::from(-3)),
            Yaml::List(vec![]),
            Yaml::Map(super::super::yaml::YMap::default()),
        ]);
        assert_eq!(
            dumps(&value),
            "[{\"k\\u00e9\": \"a\\\"b\\\\\\n\\u0001\\ud83d\\ude00\", \"n\": null}, -3, [], {}]"
        );
        assert_eq!(dumps(&Yaml::Str("\u{7f}".into())), "\"\\u007f\"");
    }

    #[test]
    fn to_json_keeps_reader_order() {
        let mut map = super::super::yaml::YMap::default();
        map.insert("b".to_string(), Yaml::Int(Int::from(1)));
        map.insert("a".to_string(), Yaml::Null);
        assert_eq!(
            serde_json::to_string(&to_json(&Yaml::Map(map))).unwrap_or_default(),
            "{\"b\":1,\"a\":null}"
        );
    }
}
