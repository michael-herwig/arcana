//! The envelope text as Python's `json.loads` reads it, for what `serde_json` refuses.

use std::borrow::Cow;

use crate::py::lone_surrogates_to_sub;

/// Stands in for `NaN`, `Infinity` and `-Infinity`: a truthy float that equals no session id.
const FLOAT: &str = "1.5e300";

/// The text with a lone surrogate escape and each bare `NaN`, `Infinity` or `-Infinity`
/// rewritten so `serde_json` accepts what Python does.
///
/// The guard reads the envelope only through `str` checks, truthiness and equality with a
/// string, which a float answers the way `NaN` does; `null` would not, because
/// `raw: NaN` is a truthy non-dict and an `AttributeError` in Python but `{}` for `None`.
pub(super) fn python_json(text: &str) -> String {
    let text = lone_surrogates_to_sub(text);
    nonfinite_to_float(&text).into_owned()
}

fn nonfinite_to_float(text: &str) -> Cow<'_, str> {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let (mut i, mut copied, mut changed) = (0, 0, false);
    // The last byte that is not JSON white space; a value starts after `[`, `,` or `:`.
    let mut last = b'\0';
    while let Some(&byte) = bytes.get(i) {
        if byte == b'"' {
            i += 1;
            while let Some(&inner) = bytes.get(i) {
                i += if inner == b'\\' { 2 } else { 1 };
                if inner == b'"' {
                    break;
                }
            }
            last = b'"';
            continue;
        }
        let rest = bytes.get(i..).unwrap_or_default();
        let token = ["-Infinity", "Infinity", "NaN"]
            .into_iter()
            .find(|t| rest.starts_with(t.as_bytes()));
        if let Some(token) = token
            && matches!(last, b'\0' | b'[' | b',' | b':')
            && matches!(
                bytes.get(i + token.len()),
                None | Some(b' ' | b'\t' | b'\n' | b'\r' | b',' | b']' | b'}')
            )
        {
            out.push_str(text.get(copied..i).unwrap_or_default());
            out.push_str(FLOAT);
            i += token.len();
            copied = i;
            last = b'0';
            changed = true;
            continue;
        }
        if !matches!(byte, b' ' | b'\t' | b'\n' | b'\r') {
            last = byte;
        }
        i += 1;
    }
    if !changed {
        return Cow::Borrowed(text);
    }
    out.push_str(text.get(copied..).unwrap_or_default());
    Cow::Owned(out)
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn parsed(text: &str) -> Value {
        serde_json::from_str(&python_json(text)).expect("JSON after the rewrite")
    }

    #[test]
    fn nan_and_infinity_become_floats_where_python_reads_a_value() {
        let got = parsed(r#"{"a": NaN, "b": [Infinity, -Infinity], "raw":NaN}"#);
        assert!(got["a"].is_f64() && got["raw"].is_f64());
        assert_eq!(got["b"].as_array().map(Vec::len), Some(2));
    }

    #[test]
    fn text_in_strings_and_malformed_tokens_are_left_alone() {
        assert_eq!(
            parsed(r#"{"a": "NaN \" Infinity"}"#),
            json!({"a": "NaN \" Infinity"})
        );
        for bad in [
            r#"{"a": -NaN}"#,
            r#"{"a": --Infinity}"#,
            r#"{"a": NaNx}"#,
            r#"{"a": Infinity1}"#,
            r#"{"a": 1-Infinity}"#,
            r"{NaN: 1}",
        ] {
            assert!(
                serde_json::from_str::<Value>(&python_json(bad)).is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn a_lone_surrogate_escape_is_read() {
        assert_eq!(parsed(r#"{"a": "\ud800"}"#), json!({"a": "\u{1a}"}));
    }
}
