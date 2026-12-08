//! Python-compatible text, path and time helpers. A leaf module: it imports
//! nothing from this crate, so `git` and `state` can both depend on it.
//!
//! Each helper reproduces the Python 3 behaviour its name cites; the tests
//! carry the inputs with the results Python 3.14 gave.

use std::fmt;
use std::path::{Component, Path, PathBuf};

use regex::Regex;

/// Longest symlink chain `resolve` follows before it treats a link as a plain name.
const MAX_HOPS: u32 = 40;

/// Compiles a pattern the caller built: a source literal, or a literal with
/// `regex::escape`-d parts.
#[expect(
    clippy::expect_used,
    reason = "the pattern is a source literal or escaped text"
)]
pub(crate) fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("literal regex compiles")
}

/// Python's `str.isspace` for one character: Unicode white space plus U+001C..U+001F.
#[must_use]
pub(crate) fn is_py_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

/// Python's case-sensitive `str.endswith`.
#[must_use]
pub(crate) fn endswith(text: &str, suffix: &str) -> bool {
    text.ends_with(suffix)
}

/// Python's `str.strip()`.
#[must_use]
pub(crate) fn py_strip(text: &str) -> &str {
    text.trim_matches(is_py_space)
}

/// Python's `str.split()` with no argument.
pub(crate) fn py_split(text: &str) -> impl Iterator<Item = &str> {
    text.split(is_py_space).filter(|word| !word.is_empty())
}

/// Python's `str.splitlines()`: also breaks at VT, FF, FS, GS, RS, NEL, LS and
/// PS, treats `\r\n` as one break, and yields no trailing empty line.
#[must_use]
pub(crate) fn splitlines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        if !matches!(
            c,
            '\n' | '\r'
                | '\u{b}'
                | '\u{c}'
                | '\u{1c}'
                | '\u{1d}'
                | '\u{1e}'
                | '\u{85}'
                | '\u{2028}'
                | '\u{2029}'
        ) {
            continue;
        }
        lines.push(text.get(start..at).unwrap_or_default());
        start = at + c.len_utf8();
        if c == '\r' && chars.next_if(|&(_, next)| next == '\n').is_some() {
            start += 1;
        }
    }
    if start < text.len() {
        lines.push(text.get(start..).unwrap_or_default());
    }
    lines
}

/// Python's universal-newlines translation: `\r\n` and lone `\r` become `\n`.
#[must_use]
pub(crate) fn universal_newlines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// Python's `Path.read_text(encoding="utf-8")`: strict UTF-8, universal newlines.
///
/// # Errors
/// Returns the I/O error when the file is unreadable or not valid UTF-8.
pub(crate) fn read_text(path: &Path) -> std::io::Result<String> {
    std::fs::read_to_string(path).map(|text| universal_newlines(&text))
}

/// Absolute form of `path` like Python's `Path.resolve(strict=False)`: symlinks
/// resolved, including those in the missing tail (a dangling link is followed to
/// its target), the remainder normalised lexically. Never fails for a missing
/// path. A link chain past [`MAX_HOPS`] is kept as a plain name, as Python does.
#[must_use]
pub(crate) fn resolve(path: &Path) -> PathBuf {
    resolve_hops(path, &mut 0)
}

fn resolve_hops(path: &Path, hops: &mut u32) -> PathBuf {
    let mut parts: Vec<Component<'_>> = path.components().collect();
    let mut tail: Vec<Component<'_>> = Vec::new();
    let mut resolved = loop {
        let prefix: PathBuf = parts.iter().collect();
        if let Ok(real) = prefix.canonicalize() {
            break real;
        }
        match parts.pop() {
            Some(last) if !parts.is_empty() => tail.push(last),
            _ => break prefix,
        }
    };
    tail.reverse();
    for (at, part) in tail.iter().enumerate() {
        match part {
            Component::ParentDir => {
                resolved.pop();
            }
            Component::CurDir => {}
            Component::Normal(name) => {
                let next = resolved.join(name);
                if *hops < MAX_HOPS
                    && let Ok(target) = std::fs::read_link(&next)
                {
                    *hops += 1;
                    // `join` lets an absolute target replace the base.
                    let followed = resolved.join(target);
                    let rest: PathBuf = tail.iter().skip(at + 1).collect();
                    return resolve_hops(&followed.join(rest), hops);
                }
                resolved = next;
            }
            other => resolved.push(other),
        }
    }
    resolved
}

/// `path` relative to `root` in POSIX form, or `path` itself when it lies elsewhere.
#[must_use]
pub(crate) fn rel(root: &Path, path: &Path) -> String {
    match resolve(path).strip_prefix(resolve(root)) {
        Ok(inner) => inner
            .components()
            .map(|c| c.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/"),
        Err(_) => path.to_string_lossy().replace('\\', "/"),
    }
}

/// Code point ranges Python's `str.isprintable` rejects beyond the C0 and C1
/// controls: categories Cf, Zs, Zl, Zp and Co as of Unicode 16, minus U+0020.
// shortcut: unassigned code points (Cn) print raw where Python escapes them; add a category table when a call site needs it.
const NONPRINTABLE: [(u32, u32); 27] = [
    (0xA0, 0xA0),
    (0xAD, 0xAD),
    (0x600, 0x605),
    (0x61C, 0x61C),
    (0x6DD, 0x6DD),
    (0x70F, 0x70F),
    (0x890, 0x891),
    (0x8E2, 0x8E2),
    (0x1680, 0x1680),
    (0x180E, 0x180E),
    (0x2000, 0x200F),
    (0x2028, 0x202F),
    (0x205F, 0x2064),
    (0x2066, 0x206F),
    (0x3000, 0x3000),
    (0xE000, 0xF8FF),
    (0xFEFF, 0xFEFF),
    (0xFFF9, 0xFFFB),
    (0x110BD, 0x110BD),
    (0x110CD, 0x110CD),
    (0x13430, 0x1343F),
    (0x1BCA0, 0x1BCA3),
    (0x1D173, 0x1D17A),
    (0xE0001, 0xE0001),
    (0xE0020, 0xE007F),
    (0xF0000, 0xFFFFD),
    (0x10_0000, 0x10_FFFD),
];

/// Python's `str.isprintable` for one character.
fn is_printable(c: char) -> bool {
    let code = u32::from(c);
    let noncharacter = (0xFDD0..=0xFDEF).contains(&code) || code & 0xFFFE == 0xFFFE;
    !c.is_control()
        && !noncharacter
        && !NONPRINTABLE
            .iter()
            .any(|&(low, high)| (low..=high).contains(&code))
}

/// Python's `repr(str)`, the `%r` of a string: single quotes unless the text
/// holds `'` and no `"`, backslash escapes, `\xNN`, `\uNNNN`, `\UNNNNNNNN`.
#[must_use]
pub(crate) fn repr(text: &str) -> String {
    let quote = if text.contains('\'') && !text.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::with_capacity(text.len() + 2);
    out.push(quote);
    for c in text.chars() {
        match c {
            _ if c == quote || c == '\\' => {
                out.push('\\');
                out.push(c);
            }
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            ' '..='~' => out.push(c),
            _ if is_printable(c) => out.push(c),
            _ => {
                let code = u32::from(c);
                let escaped = if code <= 0xFF {
                    format!("\\x{code:02x}")
                } else if code <= 0xFFFF {
                    format!("\\u{code:04x}")
                } else {
                    format!("\\U{code:08x}")
                };
                out.push_str(&escaped);
            }
        }
    }
    out.push(quote);
    out
}

/// Python's `shlex.quote`: the text unchanged when every character is safe
/// for a POSIX shell word, else single-quoted with `'` written as `'"'"'`.
#[must_use]
pub(crate) fn shlex_quote(text: &str) -> String {
    if text.is_empty() {
        return "''".to_owned();
    }
    let safe = |c: char| c.is_ascii_alphanumeric() || "_@%+=:,./-".contains(c);
    if text.chars().all(safe) {
        return text.to_owned();
    }
    format!("'{}'", text.replace('\'', "'\"'\"'"))
}

/// The error of [`shlex_split`]: Python's `ValueError` message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShlexError {
    /// A quote is still open at the end of the text.
    NoClosingQuotation,
    /// The text ends in a lone backslash.
    NoEscapedCharacter,
}

impl fmt::Display for ShlexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoClosingQuotation => "No closing quotation",
            Self::NoEscapedCharacter => "No escaped character",
        })
    }
}

impl std::error::Error for ShlexError {}

/// Where `shlex` is while it reads one token.
#[derive(Clone, Copy)]
enum ShlexState {
    Between,
    Word,
    Quote(char),
    /// After a backslash; the state to return to, `None` for a bare word.
    Escape(Option<char>),
}

/// Python's `shlex.split(text)` in POSIX mode: words split at white space,
/// quotes and backslashes removed, no comment handling.
///
/// # Errors
/// [`ShlexError`] when a quote or a backslash is left open at the end.
pub(crate) fn shlex_split(text: &str) -> Result<Vec<String>, ShlexError> {
    let mut chars = text.chars();
    let mut words = Vec::new();
    while let Some(word) = shlex_token(&mut chars)? {
        words.push(word);
    }
    Ok(words)
}

fn shlex_token(chars: &mut std::str::Chars<'_>) -> Result<Option<String>, ShlexError> {
    let is_space = |c: char| matches!(c, ' ' | '\t' | '\r' | '\n');
    let mut token = String::new();
    let mut quoted = false;
    let mut state = ShlexState::Between;
    loop {
        let next = chars.next();
        match (state, next) {
            (ShlexState::Between | ShlexState::Word, None) => break,
            (ShlexState::Between | ShlexState::Word, Some(c)) if is_space(c) => {
                state = ShlexState::Between;
                if !token.is_empty() || quoted {
                    break;
                }
            }
            (ShlexState::Between | ShlexState::Word, Some('\\')) => {
                state = ShlexState::Escape(None);
            }
            (ShlexState::Between | ShlexState::Word, Some(c @ ('\'' | '"'))) => {
                state = ShlexState::Quote(c);
            }
            (ShlexState::Between | ShlexState::Word, Some(c)) => {
                token.push(c);
                state = ShlexState::Word;
            }
            (ShlexState::Quote(_), None) => return Err(ShlexError::NoClosingQuotation),
            (ShlexState::Quote(open), Some(c)) => {
                quoted = true;
                if c == open {
                    state = ShlexState::Word;
                } else if c == '\\' && open == '"' {
                    state = ShlexState::Escape(Some(open));
                } else {
                    token.push(c);
                }
            }
            (ShlexState::Escape(_), None) => return Err(ShlexError::NoEscapedCharacter),
            (ShlexState::Escape(from), Some(c)) => {
                // Inside double quotes a backslash survives before any other character.
                if let Some(open) = from
                    && c != open
                    && c != '\\'
                {
                    token.push('\\');
                }
                token.push(c);
                state = from.map_or(ShlexState::Word, ShlexState::Quote);
            }
        }
    }
    Ok((!token.is_empty() || quoted).then_some(token))
}

/// One element of a compiled `fnmatch` pattern.
enum Glob {
    Star,
    Any,
    Literal(char),
    /// A bracket class; an empty, non-negated class matches nothing.
    Class(bool, Vec<(char, char)>),
}

/// Compiles a shell pattern like `fnmatch.translate`: `*`, `?`, `[seq]`,
/// `[!seq]`, a leading `]` literal, an unclosed `[` literal, no escapes.
fn glob_compile(pattern: &str) -> Vec<Glob> {
    let chars: Vec<char> = pattern.chars().collect();
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(&c) = chars.get(at) {
        at += 1;
        match c {
            '*' => {
                if !matches!(out.last(), Some(Glob::Star)) {
                    out.push(Glob::Star);
                }
            }
            '?' => out.push(Glob::Any),
            '[' => {
                let mut end = at;
                if chars.get(end) == Some(&'!') {
                    end += 1;
                }
                if chars.get(end) == Some(&']') {
                    end += 1;
                }
                while end < chars.len() && chars.get(end) != Some(&']') {
                    end += 1;
                }
                if end >= chars.len() {
                    out.push(Glob::Literal('['));
                    continue;
                }
                let mut body = chars.get(at..end).unwrap_or_default();
                at = end + 1;
                let negated = body.first() == Some(&'!');
                if negated {
                    body = body.get(1..).unwrap_or_default();
                }
                out.push(Glob::Class(negated, glob_ranges(body)));
            }
            other => out.push(Glob::Literal(other)),
        }
    }
    out
}

/// The `(low, high)` pairs of a bracket body; `a-z` is a range, a leading or
/// trailing `-` a literal, and a backwards range is empty.
fn glob_ranges(body: &[char]) -> Vec<(char, char)> {
    let mut ranges = Vec::new();
    let mut at = 0;
    while let Some(&low) = body.get(at) {
        if body.get(at + 1) == Some(&'-')
            && let Some(&high) = body.get(at + 2)
        {
            if low <= high {
                ranges.push((low, high));
            }
            at += 3;
        } else {
            ranges.push((low, low));
            at += 1;
        }
    }
    ranges
}

/// Python's `fnmatch.fnmatchcase(name, pattern)`: case-sensitive, `*` crosses
/// `/`, `?` matches any one character including a newline.
#[must_use]
pub(crate) fn fnmatchcase(name: &str, pattern: &str) -> bool {
    let glob = glob_compile(pattern);
    let name: Vec<char> = name.chars().collect();
    let (mut g, mut n) = (0, 0);
    // Where the last `*` stands in the pattern, and the name position it has consumed to.
    let mut retry: Option<(usize, usize)> = None;
    while n < name.len() {
        let matched = match (glob.get(g), name.get(n)) {
            (Some(Glob::Star), _) => {
                retry = Some((g, n));
                g += 1;
                continue;
            }
            (Some(Glob::Any), _) => true,
            (Some(Glob::Literal(want)), Some(got)) => want == got,
            (Some(Glob::Class(negated, ranges)), Some(&got)) => {
                let inside = ranges
                    .iter()
                    .any(|&(low, high)| (low..=high).contains(&got));
                inside != *negated
            }
            _ => false,
        };
        if matched {
            g += 1;
            n += 1;
        } else if let Some((star, consumed)) = retry {
            retry = Some((star, consumed + 1));
            g = star + 1;
            n = consumed + 1;
        } else {
            return false;
        }
    }
    glob.get(g..)
        .is_some_and(|rest| rest.iter().all(|part| matches!(part, Glob::Star)))
}

/// Python's `urllib.parse.quote(text, safe="")`: every byte outside
/// `A-Za-z0-9_.-~` as `%XX` in upper case.
#[must_use]
pub(crate) fn url_quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push('%');
            for nibble in [byte >> 4, byte & 0xF] {
                out.extend(char::from_digit(u32::from(nibble), 16).map(|c| c.to_ascii_uppercase()));
            }
        }
    }
    out
}

/// Python's `repr(float)`: shortest round-trip digits, `4.0` not `4`, an
/// exponent form from `1e+16` and below `1e-04`, `inf` and `nan` in lower case.
#[must_use]
pub(crate) fn repr_float(value: f64) -> String {
    if value.is_nan() {
        return "nan".to_owned();
    }
    let sign = if value.is_sign_negative() { "-" } else { "" };
    if value.is_infinite() {
        return format!("{sign}inf");
    }
    if value == 0.0 {
        return format!("{sign}0.0");
    }
    // `{:e}` gives the shortest digits that round-trip: `1.2345e-7`, `4e0`.
    let scientific = format!("{:e}", value.abs());
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    // The value is 0.<digits> * 10^point.
    let point = exponent + 1;
    let len = i32::try_from(digits.len()).unwrap_or(i32::MAX);
    let body = if point <= -4 || point > 16 {
        let (head, tail) = digits.split_at(1);
        let dot = if tail.is_empty() { "" } else { "." };
        format!("{head}{dot}{tail}e{:+03}", point - 1)
    } else if point <= 0 {
        format!(
            "0.{}{digits}",
            "0".repeat(usize::try_from(-point).unwrap_or(0))
        )
    } else if point >= len {
        format!(
            "{digits}{}.0",
            "0".repeat(usize::try_from(point - len).unwrap_or(0))
        )
    } else {
        let (whole, fraction) = digits.split_at(usize::try_from(point).unwrap_or(0));
        format!("{whole}.{fraction}")
    };
    format!("{sign}{body}")
}

/// Python's `json.dumps` of one string: `ensure_ascii`, so every character outside
/// space..`~` (DEL too) is a `\uXXXX` escape, astral ones as a surrogate pair.
#[must_use]
pub(crate) fn json_str(text: &str) -> String {
    use fmt::Write as _;
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            ' '..='~' => out.push(c),
            _ => {
                let mut units = [0u16; 2];
                for unit in c.encode_utf16(&mut units) {
                    // Writing to a String cannot fail.
                    let _ = write!(out, "\\u{unit:04x}");
                }
            }
        }
    }
    out.push('"');
    out
}

/// Python's `json.dumps(value)` (`indent` `None`: `", "` and `": "`) or
/// `json.dumps(value, indent=n)` (`","` and a newline, `": "`), with `ensure_ascii`.
/// Floats print as `repr(float)`; integers print exactly.
#[must_use]
pub(crate) fn json_dumps(value: &serde_json::Value, indent: Option<usize>) -> String {
    let mut out = String::new();
    json_write(&mut out, value, indent, 0);
    out
}

fn json_write(out: &mut String, value: &serde_json::Value, indent: Option<usize>, depth: usize) {
    use serde_json::Value;
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => match n.as_f64() {
            Some(f) if n.is_f64() => out.push_str(&repr_float(f)),
            _ => out.push_str(&n.to_string()),
        },
        Value::String(s) => out.push_str(&json_str(s)),
        Value::Array(items) if items.is_empty() => out.push_str("[]"),
        Value::Object(map) if map.is_empty() => out.push_str("{}"),
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                json_break(out, indent, depth + 1, i == 0);
                json_write(out, item, indent, depth + 1);
            }
            json_close(out, indent, depth, ']');
        }
        Value::Object(map) => {
            out.push('{');
            for (i, (key, item)) in map.iter().enumerate() {
                json_break(out, indent, depth + 1, i == 0);
                out.push_str(&json_str(key));
                out.push_str(": ");
                json_write(out, item, indent, depth + 1);
            }
            json_close(out, indent, depth, '}');
        }
    }
}

/// The separator before an item: `", "` compact, else `","` and a line break (none before the first).
fn json_break(out: &mut String, indent: Option<usize>, depth: usize, first: bool) {
    match indent {
        None if !first => out.push_str(", "),
        None => {}
        Some(width) => {
            if !first {
                out.push(',');
            }
            out.push('\n');
            out.push_str(&" ".repeat(width * depth));
        }
    }
}

fn json_close(out: &mut String, indent: Option<usize>, depth: usize, close: char) {
    if let Some(width) = indent {
        out.push('\n');
        out.push_str(&" ".repeat(width * depth));
    }
    out.push(close);
}

/// Today's date in the local time zone, as Python's `datetime.date.today()`.
#[must_use]
pub(crate) fn today() -> jiff::civil::Date {
    jiff::ZonedDateTime::now().date()
}

/// `%Y-%m-%dT%H:%M:%SZ` of `moment` in UTC.
#[must_use]
pub(crate) fn utc_stamp_of(moment: jiff::Timestamp) -> String {
    moment.strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
}

/// [`utc_stamp_of`] for the current time.
#[must_use]
pub(crate) fn utc_stamp() -> String {
    utc_stamp_of(jiff::Timestamp::now())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Inputs and the results Python 3.14.10 printed for them.
    #[test]
    fn repr_matches_python() {
        let table: [(&str, &str); 19] = [
            ("abc", "'abc'"),
            ("it's", "\"it's\""),
            ("say \"hi\"", "'say \"hi\"'"),
            ("it's \"x\"", "'it\\'s \"x\"'"),
            ("a\\b", "'a\\\\b'"),
            ("tab\t nl\n cr\r", "'tab\\t nl\\n cr\\r'"),
            ("\0\u{7}\u{1f}\u{7f}", "'\\x00\\x07\\x1f\\x7f'"),
            ("é", "'é'"),
            ("\u{85}", "'\\x85'"),
            ("\u{a0}", "'\\xa0'"),
            ("\u{2028}", "'\\u2028'"),
            ("\u{200b}", "'\\u200b'"),
            ("\u{e000}", "'\\ue000'"),
            ("日本", "'日本'"),
            ("😀", "'😀'"),
            ("\u{e0001}", "'\\U000e0001'"),
            ("\u{ad}", "'\\xad'"),
            ("", "''"),
            ("'", "\"'\""),
        ];
        for (input, want) in table {
            assert_eq!(repr(input), want, "repr of {input:?}");
        }
    }

    #[test]
    fn shlex_quote_matches_python() {
        let table = [
            ("", "''"),
            ("abc", "abc"),
            ("a b", "'a b'"),
            ("it's", "'it'\"'\"'s'"),
            ("a/b-c.d=e:f,g@h%i+j", "a/b-c.d=e:f,g@h%i+j"),
            ("x;y", "'x;y'"),
            ("ünï", "'ünï'"),
            ("$HOME", "'$HOME'"),
            ("a\nb", "'a\nb'"),
            ("~", "'~'"),
        ];
        for (input, want) in table {
            assert_eq!(shlex_quote(input), want, "quote of {input:?}");
        }
    }

    #[test]
    fn shlex_split_matches_python() {
        let table: [(&str, &[&str]); 14] = [
            ("a b  c", &["a", "b", "c"]),
            ("a 'b c' d", &["a", "b c", "d"]),
            ("a \"b c\" d", &["a", "b c", "d"]),
            ("a\\ b", &["a b"]),
            ("\"a\\\"b\"", &["a\"b"]),
            ("'a\\b'", &["a\\b"]),
            ("a'b'c", &["abc"]),
            ("''", &[""]),
            ("a \"\" b", &["a", "", "b"]),
            ("", &[]),
            ("  ", &[]),
            ("\"a\\nb\"", &["a\\nb"]),
            ("a\tb\nc", &["a", "b", "c"]),
            ("x\\\ny", &["x\ny"]),
        ];
        for (input, want) in table {
            let got = shlex_split(input).expect("splits");
            assert_eq!(got, want, "split of {input:?}");
        }
        assert_eq!(shlex_split("a 'b"), Err(ShlexError::NoClosingQuotation));
        assert_eq!(shlex_split("a \"b"), Err(ShlexError::NoClosingQuotation));
        assert_eq!(shlex_split("a \\"), Err(ShlexError::NoEscapedCharacter));
        assert_eq!(
            ShlexError::NoClosingQuotation.to_string(),
            "No closing quotation"
        );
        assert_eq!(
            ShlexError::NoEscapedCharacter.to_string(),
            "No escaped character"
        );
    }

    #[test]
    fn fnmatchcase_matches_python() {
        let table = [
            ("a/b/c.md", "*.md", true),
            ("a.md", "*.md", true),
            ("abc", "a?c", true),
            ("a/c", "a?c", true),
            ("abc", "[a-c]bc", true),
            ("dbc", "[!a-c]bc", true),
            ("]", "[]]", true),
            ("a", "[]a]", true),
            ("!", "[!]]", true),
            ("b", "[!]]", true),
            ("a", "[a", false),
            ("[a", "[a", true),
            ("-", "[a-]", true),
            ("x-", "[a-]x", false),
            ("b", "[z-a]", false),
            ("^", "[^a]", true),
            ("a", "[^a]", true),
            ("A", "a", false),
            ("a.b", "a.b", true),
            ("axb", "a.b", false),
            ("a\\b", "a\\b", true),
            ("a\nb", "a*b", true),
            ("", "*", true),
            ("", "?", false),
            ("ab", "[a-b]*", true),
            ("é", "[à-ÿ]", true),
        ];
        for (name, pattern, want) in table {
            assert_eq!(
                fnmatchcase(name, pattern),
                want,
                "{name:?} against {pattern:?}"
            );
        }
    }

    #[test]
    fn url_quote_matches_python() {
        let table = [
            ("abc", "abc"),
            ("a b", "a%20b"),
            ("a/b", "a%2Fb"),
            ("é", "%C3%A9"),
            ("a+b~c.d-e_f", "a%2Bb~c.d-e_f"),
            ("100%", "100%25"),
            ("😀", "%F0%9F%98%80"),
            ("", ""),
            ("?&=#", "%3F%26%3D%23"),
        ];
        for (input, want) in table {
            assert_eq!(url_quote(input), want, "quote of {input:?}");
        }
    }

    #[test]
    fn repr_float_matches_python() {
        let table = [
            (4.0, "4.0"),
            (0.5, "0.5"),
            (1.5, "1.5"),
            (100.0, "100.0"),
            (1e15, "1000000000000000.0"),
            (1e16, "1e+16"),
            (1.5e16, "1.5e+16"),
            (123_456_789_012_345_678.0, "1.2345678901234568e+17"),
            (1e-4, "0.0001"),
            (1e-5, "1e-05"),
            (0.00012, "0.00012"),
            (1.2345e-7, "1.2345e-07"),
            (0.1, "0.1"),
            (1.0 / 3.0, "0.3333333333333333"),
            (2.5, "2.5"),
            (8.0, "8.0"),
            (16.0, "16.0"),
            (f64::INFINITY, "inf"),
            (f64::NEG_INFINITY, "-inf"),
            (f64::NAN, "nan"),
            (-0.0, "-0.0"),
            (5e-324, "5e-324"),
            (f64::MAX, "1.7976931348623157e+308"),
            (99.99, "99.99"),
            (5.5, "5.5"),
            (1e22, "1e+22"),
            (1e100, "1e+100"),
            (12345.678, "12345.678"),
        ];
        for (input, want) in table {
            assert_eq!(repr_float(input), want, "repr of {input:e}");
        }
    }

    /// Results Python 3.14 gave for `json.dumps` (checked with `python3 -c`).
    #[test]
    fn json_dumps_matches_python() {
        let value: serde_json::Value = serde_json::from_str(
            r#"{"z": [1, 1.0, 1e-7, 1e22, -0.5, 12345678901234567890, []], "a\u007f": "\u007f\u00e9\ud83d\ude00\u0001/", "e": {}, "n": null, "t": true}"#,
        )
        .expect("valid json");
        assert_eq!(
            json_dumps(&value, None),
            r#"{"z": [1, 1.0, 1e-07, 1e+22, -0.5, 12345678901234567890, []], "a\u007f": "\u007f\u00e9\ud83d\ude00\u0001/", "e": {}, "n": null, "t": true}"#
        );
        assert_eq!(
            json_dumps(&value, Some(2)),
            "{\n  \"z\": [\n    1,\n    1.0,\n    1e-07,\n    1e+22,\n    -0.5,\n    12345678901234567890,\n    []\n  ],\n  \"a\\u007f\": \"\\u007f\\u00e9\\ud83d\\ude00\\u0001/\",\n  \"e\": {},\n  \"n\": null,\n  \"t\": true\n}"
        );
        assert_eq!(
            json_str("\u{7f}\u{8}\u{c}\"\\"),
            "\"\\u007f\\b\\f\\\"\\\\\""
        );
    }

    #[test]
    fn utc_stamp_formats_like_strftime() {
        let epoch = jiff::Timestamp::from_second(0).expect("the epoch is in range");
        assert_eq!(utc_stamp_of(epoch), "1970-01-01T00:00:00Z");
        let later = jiff::Timestamp::from_second(1_700_000_000).expect("in range");
        assert_eq!(utc_stamp_of(later), "2023-11-14T22:13:20Z");
        let now = utc_stamp();
        assert_eq!(now.len(), 20, "{now}");
        assert!(now.ends_with('Z'), "{now}");
    }

    #[test]
    fn today_is_a_plausible_local_date() {
        assert!(today().year() >= 2026);
    }

    #[test]
    fn splitlines_matches_python() {
        assert_eq!(splitlines(""), Vec::<&str>::new());
        assert_eq!(splitlines("a\n"), ["a"]);
        assert_eq!(splitlines("a\n\nb"), ["a", "", "b"]);
        assert_eq!(splitlines("a\r\nb\rc"), ["a", "b", "c"]);
        assert_eq!(
            splitlines("a\u{2028}b\u{85}c\u{c}d\u{b}e\u{1c}f\u{2029}g"),
            ["a", "b", "c", "d", "e", "f", "g"]
        );
        assert_eq!(splitlines("\r\n"), [""]);
        assert_eq!(splitlines("é\r"), ["é"]);
        assert_eq!(splitlines("x\r"), ["x"]);
        assert_eq!(splitlines("\u{1f}"), ["\u{1f}"]);
        assert_eq!(
            splitlines("a\r\nb\rc\nd\u{b}e\u{c}f\u{1c}g\u{1d}h\u{1e}i\u{85}j\u{2028}k\u{2029}l"),
            ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l"]
        );
    }

    #[test]
    fn strip_and_split_follow_python_space() {
        assert_eq!(py_strip("\u{1c} x \u{a0}"), "x");
        // CPython 3.14: Cf characters (U+200B, U+FEFF) are not white space.
        assert_eq!(py_strip("\u{2003}a\u{3000}"), "a");
        assert_eq!(py_strip("\u{1f}\u{1e}a\u{b}\u{c}"), "a");
        assert_eq!(py_strip("\u{200b}z\u{200b}"), "\u{200b}z\u{200b}");
        assert_eq!(py_strip("\u{feff}z"), "\u{feff}z");
        assert_eq!(py_strip("\u{85}z\u{85}"), "z");
        assert_eq!(py_split("a\u{1f}b  c").collect::<Vec<_>>(), ["a", "b", "c"]);
    }

    #[test]
    fn universal_newlines_folds_cr() {
        assert_eq!(universal_newlines("a\r\nb\rc\n"), "a\nb\nc\n");
    }

    #[test]
    fn resolve_keeps_a_missing_tail_and_folds_dots() {
        let base = std::env::temp_dir()
            .canonicalize()
            .expect("the temp dir resolves");
        let got = resolve(&base.join("no-such-a").join("..").join("no-such-b"));
        assert_eq!(got, base.join("no-such-b"));
    }

    #[test]
    fn rel_is_posix_or_the_path_itself() {
        let dir = tempfile::tempdir().expect("tempdir");
        let base = resolve(dir.path());
        assert_eq!(rel(&base, &base.join("a").join("b.md")), "a/b.md");
        assert_eq!(
            rel(&base.join("x"), Path::new("/elsewhere/c.md")),
            "/elsewhere/c.md"
        );
    }

    #[cfg(unix)]
    #[test]
    fn resolve_follows_dangling_and_chained_symlinks() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().expect("tempdir");
        let base = resolve(dir.path());
        // Absolute and relative dangling links, then a link to a link.
        symlink(base.join("gone"), base.join("abs")).expect("symlink");
        symlink("gone/../there", base.join("relative")).expect("symlink");
        symlink("abs", base.join("chain")).expect("symlink");
        assert_eq!(resolve(&base.join("abs")), base.join("gone"));
        assert_eq!(resolve(&base.join("abs").join("x")), base.join("gone/x"));
        assert_eq!(resolve(&base.join("relative")), base.join("there"));
        assert_eq!(resolve(&base.join("chain")), base.join("gone"));
    }

    #[cfg(unix)]
    #[test]
    fn resolve_caps_a_symlink_loop() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().expect("tempdir");
        let base = resolve(dir.path());
        symlink("b", base.join("a")).expect("symlink");
        symlink("a", base.join("b")).expect("symlink");
        // Terminates; the exact name Python settles on is not pinned here.
        assert!(resolve(&base.join("a")).starts_with(&base));
    }
}

/// JSON text with each unpaired `\uD800`-`\uDFFF` escape replaced by `\u001a`.
///
/// Python's `json` reads a lone surrogate into a `str`; `serde_json` refuses the whole document.
/// The control character keeps the record: a `file` holding it is rejected and other text
/// echoes without it, where Python rejects the path and echoes `?`.
pub(crate) fn lone_surrogates_to_sub(json: &str) -> std::borrow::Cow<'_, str> {
    use std::borrow::Cow;
    // The code unit of the `\uXXXX` escape starting at byte `i`, if one does.
    fn unit_at(bytes: &[u8], i: usize) -> Option<u16> {
        match bytes.get(i..i + 6)? {
            [b'\\', b'u', hex @ ..] => u16::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok(),
            _ => None,
        }
    }
    let bytes = json.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let (mut i, mut changed) = (0, false);
    while let Some(&byte) = bytes.get(i) {
        let step = match (byte, unit_at(bytes, i)) {
            (b'\\', None) => 2, // `\\`, `\"` and the other two-byte escapes
            (_, None) => 1,
            (_, Some(high))
                if (0xD800..0xDC00).contains(&high)
                    && unit_at(bytes, i + 6).is_some_and(|low| (0xDC00..0xE000).contains(&low)) =>
            {
                12
            }
            (_, Some(unit)) if (0xD800..0xE000).contains(&unit) => {
                out.extend_from_slice(b"\\u001a");
                changed = true;
                i += 6;
                continue;
            }
            (_, Some(_)) => 6,
        };
        let end = (i + step).min(bytes.len());
        out.extend_from_slice(bytes.get(i..end).unwrap_or_default());
        i = end;
    }
    if changed {
        // Only ASCII escapes were replaced, so the bytes stay UTF-8 and nothing is lost.
        Cow::Owned(String::from_utf8_lossy(&out).into_owned())
    } else {
        Cow::Borrowed(json)
    }
}

#[cfg(test)]
mod surrogate_tests {
    use super::lone_surrogates_to_sub;

    #[test]
    fn lone_surrogate_escapes_become_a_control_character_and_pairs_stay() {
        let cases = [
            (r#"["a\ud800.py"]"#, r#"["a\u001a.py"]"#),
            (r#"["\udc00x"]"#, r#"["\u001ax"]"#),
            (r#"["😀"]"#, r#"["😀"]"#),
            (r#"["\ud800A"]"#, r#"["\u001aA"]"#),
            (r#"["\\ud800"]"#, r#"["\\ud800"]"#),
            (r#"["\ud800"#, r#"["\u001a"#),
        ];
        for (raw, want) in cases {
            assert_eq!(lone_surrogates_to_sub(raw), want, "{raw}");
        }
        let fixed: serde_json::Value =
            serde_json::from_str(&lone_surrogates_to_sub(r#"["a\ud800.py"]"#))
                .expect("the rewritten text is JSON");
        assert_eq!(fixed, serde_json::json!(["a\u{1a}.py"]));
    }
}
