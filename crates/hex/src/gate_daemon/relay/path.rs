//! Which paths of a session host the relay serves: the path rules of the
//! session's own pages, then the allowlist.

/// What an allowed path asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Route {
    /// A read of one of the session's pages.
    Page,
    /// The session's console socket.
    Socket,
}

/// The route `raw` names, or `None` when a path rule refuses it or it is
/// not on the allowlist. `raw` is the request path as received: the relay
/// forwards those same bytes, so what is checked is what the session reads.
pub(super) fn classify(raw: &str) -> Option<Route> {
    let rest = raw.strip_prefix('/')?;
    if rest.is_empty() {
        return Some(Route::Page);
    }
    let segments: Vec<String> = rest.split('/').map(decode).collect::<Option<_>>()?;
    let names: Vec<&str> = segments.iter().map(String::as_str).collect();
    match names.as_slice() {
        ["ws", "v1"] => Some(Route::Socket),
        ["r" | "t" | "f" | "assets", _, ..] | ["inbox", ..] | ["activity" | "records"] => {
            Some(Route::Page)
        }
        ["gallery"] if cfg!(debug_assertions) => Some(Route::Page),
        _ => None,
    }
}

/// One path segment decoded once, or `None` when it is empty, is `.` or `..`,
/// is not UTF-8 after decoding, or holds a separator, a backslash, a colon,
/// a control byte or a `~` before a digit, whether written plain or encoded.
fn decode(segment: &str) -> Option<String> {
    if segment.is_empty() {
        return None;
    }
    let mut bytes = Vec::with_capacity(segment.len());
    let mut input = segment.bytes();
    while let Some(byte) = input.next() {
        if byte == b'%' {
            let high = hex_digit(input.next()?)?;
            let low = hex_digit(input.next()?)?;
            bytes.push(u8::try_from(high * 16 + low).ok()?);
        } else {
            bytes.push(byte);
        }
    }
    let forbidden = |byte: &u8| matches!(*byte, b'/' | b'\\' | b':' | 0..=0x1f | 0x7f);
    let short_name = bytes
        .windows(2)
        .any(|pair| matches!(pair, [b'~', digit] if digit.is_ascii_digit()));
    if bytes.iter().any(forbidden) || short_name {
        return None;
    }
    let text = String::from_utf8(bytes).ok()?;
    (text != "." && text != "..").then_some(text)
}

fn hex_digit(byte: u8) -> Option<u32> {
    char::from(byte).to_digit(16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_allowlist_is_exact() {
        for (path, route) in [
            ("/", Some(Route::Page)),
            ("/r/a.md", Some(Route::Page)),
            ("/t/x", Some(Route::Page)),
            ("/f/x.png", Some(Route::Page)),
            ("/assets/a.js", Some(Route::Page)),
            ("/inbox", Some(Route::Page)),
            ("/inbox/4", Some(Route::Page)),
            ("/activity", Some(Route::Page)),
            ("/records", Some(Route::Page)),
            ("/ws/v1", Some(Route::Socket)),
            ("/r", None),
            ("/activity/x", None),
            ("/records/x", None),
            ("/ws", None),
            ("/ws/v1/x", None),
            ("/rr/x", None),
            ("/R/x", None),
            ("/gate/v1/input", None),
        ] {
            assert_eq!(classify(path), route, "{path}");
        }
    }

    #[test]
    fn a_path_rule_refuses_encoded_and_plain_forms_alike() {
        for path in [
            "/r/a%2Fb",
            "/r/a%5cb",
            "/r/a\\b",
            "/r/a%00b",
            "/r/..",
            "/r/%2e%2E",
            "/r/./x",
            "/r/a:b",
            "/r/a%3ab",
            "/r/PROGRA~1",
            "/r//x",
            "/r/x/",
            "//",
            "/r/%zz",
            "/r/%4",
            "/r/%ff",
        ] {
            assert_eq!(classify(path), None, "{path}");
        }
        assert_eq!(classify("/r/a%20b.md"), Some(Route::Page));
        assert_eq!(classify("/r/~x"), Some(Route::Page));
    }
}
