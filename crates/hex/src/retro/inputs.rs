//! Reading the JSON file an `import` or `route` verb is given, and Python's `repr` of its values.

use std::io::ErrorKind;
use std::path::Path;

use serde_json::Value;

use super::Die;
use crate::py::{read_text, repr, repr_float};

/// The exception name Python's `read_text` and `json.loads` raise for `error`.
fn exception(error: &std::io::Error) -> &'static str {
    match error.kind() {
        ErrorKind::NotFound => "FileNotFoundError",
        ErrorKind::IsADirectory => "IsADirectoryError",
        ErrorKind::PermissionDenied => "PermissionError",
        ErrorKind::InvalidData => "UnicodeDecodeError",
        _ => "OSError",
    }
}

/// Loads `path` as JSON.
///
/// # Errors
/// Exit 2 when the file is unreadable or not JSON.
pub(super) fn load_json(path: &str) -> Result<Value, Die> {
    let unreadable = |name: &str| Die::invalid(format!("{path}: unreadable JSON ({name})"));
    let text = read_text(Path::new(path)).map_err(|e| unreadable(exception(&e)))?;
    serde_json::from_str(&text).map_err(|e| {
        let deep = e.to_string().starts_with("recursion limit");
        unreadable(if deep {
            "RecursionError"
        } else {
            "JSONDecodeError"
        })
    })
}

/// Python's `repr` of a parsed JSON value.
pub(super) fn py_repr(value: &Value) -> String {
    match value {
        Value::Null => "None".to_owned(),
        Value::Bool(true) => "True".to_owned(),
        Value::Bool(false) => "False".to_owned(),
        Value::Number(n) => n
            .as_f64()
            .filter(|_| n.is_f64())
            .map_or_else(|| n.to_string(), repr_float),
        Value::String(s) => repr(s),
        Value::Array(items) => {
            let shown: Vec<String> = items.iter().map(py_repr).collect();
            format!("[{}]", shown.join(", "))
        }
        Value::Object(map) => {
            let shown: Vec<String> = map
                .iter()
                .map(|(k, v)| format!("{}: {}", repr(k), py_repr(v)))
                .collect();
            format!("{{{}}}", shown.join(", "))
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn repr_follows_python() {
        assert_eq!(
            py_repr(&json!({"a": [1, 2.0, null, true, "x"]})),
            "{'a': [1, 2.0, None, True, 'x']}"
        );
    }

    #[test]
    fn a_missing_file_and_bad_json_name_their_exception() {
        let dir = tempfile::tempdir().expect("tempdir");
        let bad = dir.path().join("b.json");
        std::fs::write(&bad, "{").expect("write");
        let msg = |p: &Path| load_json(&p.to_string_lossy()).err().map(|d| d.msg);
        assert!(msg(&bad).is_some_and(|m| m.ends_with("(JSONDecodeError)")));
        assert!(msg(&dir.path().join("none")).is_some_and(|m| m.ends_with("(FileNotFoundError)")));
        // Python's open() on a directory raises PermissionError on Windows.
        let dir_error = if cfg!(windows) {
            "(PermissionError)"
        } else {
            "(IsADirectoryError)"
        };
        assert!(msg(dir.path()).is_some_and(|m| m.ends_with(dir_error)));
    }
}
