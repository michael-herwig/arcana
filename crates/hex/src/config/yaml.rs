//! The restricted YAML reader for the `hex.md` Preferences block, ported line
//! by line from `parse_yaml` in `config.py`. No YAML crate: the accepted
//! subset and every error message are the Python reader's.
//!
//! Accepted: block mappings by indentation, `# comments`, block lists (`- scalar`,
//! `- key: value` items holding a mapping), flow lists `[a, b]`, the empty flow
//! map `{}`, plain, single- and double-quoted scalars, ints, `~`/`null`. Anything
//! else is a [`YamlError`]. `on`/`off`/`true` stay strings.
//!
//! A double-quoted scalar decodes as a JSON string, like Python's
//! `json.JSONDecoder().raw_decode`. A lone `\ud800`-style surrogate has no Rust
//! `char`, so it reads as U+FFFD where Python keeps the surrogate.

use std::collections::HashMap;
use std::fmt;

use super::int::Int;
use crate::py::{is_py_space, py_strip, repr, splitlines};

/// A value of the reader, the Python `dict`/`list`/`str`/`int`/`None` of `parse_yaml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Yaml {
    Null,
    Int(Int),
    Str(String),
    List(Vec<Yaml>),
    Map(YMap),
}

impl Yaml {
    /// Python's `repr(value)`, the `%r` of a message.
    #[must_use]
    pub(crate) fn py_repr(&self) -> String {
        match self {
            Self::Null => "None".to_string(),
            Self::Int(n) => n.to_string(),
            Self::Str(s) => repr(s),
            Self::List(items) => {
                let shown: Vec<_> = items.iter().map(Self::py_repr).collect();
                format!("[{}]", shown.join(", "))
            }
            Self::Map(map) => {
                let shown: Vec<_> = map
                    .iter()
                    .map(|(k, v)| format!("{}: {}", repr(k), v.py_repr()))
                    .collect();
                format!("{{{}}}", shown.join(", "))
            }
        }
    }

    /// Python's `str(value)`, the `%s` of a message: a string as written, the rest as `repr`.
    #[must_use]
    pub(crate) fn py_str(&self) -> String {
        match self {
            Self::Str(s) => s.clone(),
            other => other.py_repr(),
        }
    }
}

/// A mapping in insertion order; writing an existing key replaces the value in place, like a `dict`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct YMap(Vec<(String, Yaml)>);

impl YMap {
    #[must_use]
    pub(crate) fn get(&self, key: &str) -> Option<&Yaml> {
        self.0.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    #[must_use]
    pub(crate) fn contains_key(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (&String, &Yaml)> {
        self.0.iter().map(|(k, v)| (k, v))
    }

    #[must_use]
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn insert(&mut self, key: String, value: Yaml) {
        match self.0.iter_mut().find(|(k, _)| *k == key) {
            Some(slot) => slot.1 = value,
            None => self.0.push((key, value)),
        }
    }

    fn get_mut(&mut self, key: &str) -> Option<&mut Yaml> {
        self.0.iter_mut().find(|(k, _)| k == key).map(|(_, v)| v)
    }
}

/// One step of a key path: a mapping key as written, or a list item's index.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Seg {
    Key(String),
    Idx(usize),
}

impl fmt::Display for Seg {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Key(key) => f.write_str(key),
            Self::Idx(idx) => write!(f, "{idx}"),
        }
    }
}

/// The 1-based line in `hex.md` of every key and list item, by path. A key
/// written twice keeps the later line.
pub(crate) type Lines = HashMap<Vec<Seg>, usize>;

/// A key written twice in one mapping (the later value wins): its path and the later line.
pub(crate) type Dup = (Vec<Seg>, usize);

/// What [`parse_yaml`] returns.
#[derive(Debug, Default)]
pub(crate) struct Parsed {
    pub(crate) data: YMap,
    pub(crate) lines: Lines,
    pub(crate) dups: Vec<Dup>,
}

/// The reader refused the text: Python's `YamlError(line, message)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct YamlError {
    pub(crate) line: usize,
    pub(crate) message: String,
}

impl YamlError {
    fn new(line: usize, message: &str) -> Self {
        Self {
            line,
            message: message.to_string(),
        }
    }
}

impl fmt::Display for YamlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for YamlError {}

/// Python's `_strip_comment`: the line without a `#` comment that starts at
/// the line start or after a blank, outside quotes.
fn strip_comment(s: &str) -> String {
    let mut quote: Option<char> = None;
    let mut prev: Option<char> = None;
    let mut it = s.char_indices().peekable();
    while let Some((at, c)) = it.next() {
        let mut consumed = c;
        if let Some(q) = quote {
            if c == '\\' && q == '"' {
                if let Some((_, escaped)) = it.next() {
                    consumed = escaped;
                }
            } else if c == q && q == '\'' && it.peek().is_some_and(|&(_, n)| n == '\'') {
                it.next(); // `''` is an escaped quote
                consumed = '\'';
            } else if c == q {
                quote = None;
            }
        } else if (c == '\'' || c == '"') && prev.is_none_or(|p| " \t[,".contains(p)) {
            quote = Some(c);
        } else if c == '#' && prev.is_none_or(|p| p == ' ' || p == '\t') {
            return s
                .get(..at)
                .unwrap_or_default()
                .trim_end_matches(is_py_space)
                .to_string();
        }
        prev = Some(consumed);
    }
    s.trim_end_matches(is_py_space).to_string()
}

fn collect(chars: &[char]) -> String {
    chars.iter().collect()
}

/// Python's `_split_key`: `key: rest` as `(key, rest)`; `None` when the text is not a mapping entry.
fn split_key(c: &str) -> Option<(String, String)> {
    let chars: Vec<char> = c.chars().collect();
    if chars.first().is_none_or(|&f| f == '[' || f == '{') {
        return None;
    }
    let (mut quote, mut skip) = (None, false);
    for (i, &ch) in chars.iter().enumerate() {
        let next = chars.get(i + 1);
        if skip {
            skip = false;
        } else if let Some(q) = quote {
            if ch == '\'' && q == '\'' && next == Some(&'\'') {
                skip = true;
            } else if ch == q {
                quote = None;
            }
        } else if (ch == '\'' || ch == '"') && i == 0 {
            quote = Some(ch);
        } else if ch == ':' && next.is_none_or(|&n| n == ' ') {
            let key = collect(chars.get(..i).unwrap_or_default());
            let rest = collect(chars.get(i + 1..).unwrap_or_default());
            return Some((py_strip(&key).to_string(), py_strip(&rest).to_string()));
        }
    }
    None
}

/// Python's `_flow_items`: the comma-separated items of a flow list body.
fn flow_items(inner: &str, ln: usize) -> Result<Vec<String>, YamlError> {
    let chars: Vec<char> = inner.chars().collect();
    let (mut items, mut cur): (Vec<String>, Vec<char>) = (Vec::new(), Vec::new());
    let (mut quote, mut skip) = (None, false);
    for (n, &c) in chars.iter().enumerate() {
        if skip {
            skip = false;
            cur.push(c);
        } else if let Some(q) = quote {
            cur.push(c);
            if c == '\'' && q == '\'' && chars.get(n + 1) == Some(&'\'') {
                skip = true;
            } else if c == q {
                quote = None;
            }
        } else if (c == '\'' || c == '"') && cur.iter().all(|&x| is_py_space(x)) {
            quote = Some(c);
            cur.push(c);
        } else if c == ',' {
            items.push(py_strip(&collect(&cur)).to_string());
            cur.clear();
        } else if "[]{}".contains(c) {
            return Err(YamlError::new(
                ln,
                "nested flow collections are not supported",
            ));
        } else {
            cur.push(c);
        }
    }
    let last = py_strip(&collect(&cur)).to_string();
    if !last.is_empty() {
        items.push(last);
    }
    if items.iter().any(String::is_empty) {
        return Err(YamlError::new(ln, "empty item in a flow list"));
    }
    Ok(items)
}

/// Four hex digits at `at`, as the C JSON scanner reads a `\u` escape.
fn hex4(chars: &[char], at: usize) -> Option<u32> {
    chars
        .get(at..at + 4)?
        .iter()
        .try_fold(0u32, |acc, c| Some(acc * 16 + c.to_digit(16)?))
}

/// Python's `json.JSONDecoder().raw_decode` of a string starting with `"`:
/// the decoded text and the number of characters consumed. Strict: a control
/// character below U+0020 inside the string is an error.
fn json_string(chars: &[char]) -> Option<(String, usize)> {
    let mut out = String::new();
    let mut i = 1;
    loop {
        let c = *chars.get(i)?;
        i += 1;
        match c {
            '"' => return Some((out, i)),
            '\\' => {
                let escape = *chars.get(i)?;
                i += 1;
                match escape {
                    '"' | '\\' | '/' => out.push(escape),
                    'b' => out.push('\u{8}'),
                    'f' => out.push('\u{c}'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    'u' => {
                        let mut code = hex4(chars, i)?;
                        i += 4;
                        if (0xD800..0xDC00).contains(&code)
                            && i + 6 < chars.len()
                            && chars.get(i) == Some(&'\\')
                            && chars.get(i + 1) == Some(&'u')
                        {
                            let low = hex4(chars, i + 2)?;
                            if (0xDC00..0xE000).contains(&low) {
                                code = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
                                i += 6;
                            }
                        }
                        out.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
                    }
                    _ => return None,
                }
            }
            c if u32::from(c) < 0x20 => return None,
            c => out.push(c),
        }
    }
}

/// Python's `_scalar`: one scalar or flow list from non-empty text.
fn scalar(s: &str, ln: usize) -> Result<Yaml, YamlError> {
    let chars: Vec<char> = s.chars().collect();
    let first = chars.first().copied().unwrap_or(' ');
    let last = chars.last().copied().unwrap_or(' ');
    match first {
        '"' => match json_string(&chars) {
            Some((text, end)) if end == chars.len() => Ok(Yaml::Str(text)),
            _ => Err(YamlError::new(ln, "bad double-quoted scalar")),
        },
        '\'' => {
            let inner = collect(
                chars
                    .get(1..chars.len().saturating_sub(1))
                    .unwrap_or_default(),
            );
            if chars.len() < 2 || last != '\'' || inner.replace("''", "").contains('\'') {
                return Err(YamlError::new(ln, "bad single-quoted scalar"));
            }
            Ok(Yaml::Str(inner.replace("''", "'")))
        }
        '[' => {
            if last != ']' {
                return Err(YamlError::new(ln, "unterminated flow list"));
            }
            let inner = collect(chars.get(1..chars.len() - 1).unwrap_or_default());
            flow_items(&inner, ln)?
                .iter()
                .map(|item| scalar(item, ln))
                .collect::<Result<_, _>>()
                .map(Yaml::List)
        }
        '{' => {
            if s.replace(' ', "") == "{}" {
                Ok(Yaml::Map(YMap::default()))
            } else {
                Err(YamlError::new(ln, "flow maps are not supported"))
            }
        }
        '&' | '*' | '!' | '|' | '>' | '%' | '@' | '`' => Err(YamlError {
            line: ln,
            message: format!("unsupported YAML construct '{first}'"),
        }),
        _ => Ok(if let Some(n) = Int::parse(s) {
            Yaml::Int(n)
        } else if s == "~" || s == "null" {
            Yaml::Null
        } else {
            Yaml::Str(s.to_string())
        }),
    }
}

fn is_dash(content: &str) -> bool {
    content == "-" || content.starts_with("- ")
}

#[derive(Clone)]
struct Tok {
    indent: usize,
    content: String,
    line: usize,
}

struct Reader {
    toks: Vec<Tok>,
    i: usize,
    lines: Lines,
    dups: Vec<Dup>,
}

fn child(path: &[Seg], seg: Seg) -> Vec<Seg> {
    let mut out = path.to_vec();
    out.push(seg);
    out
}

impl Reader {
    fn value(&mut self, indent: usize, path: &[Seg]) -> Result<Yaml, YamlError> {
        if self.toks.get(self.i).is_some_and(|t| is_dash(&t.content)) {
            self.list(indent, path).map(Yaml::List)
        } else {
            self.mapping(indent, path).map(Yaml::Map)
        }
    }

    /// A scalar entry may not be followed by a deeper line.
    fn no_continuation(&self, indent: usize) -> Result<(), YamlError> {
        match self.toks.get(self.i) {
            Some(next) if next.indent > indent => Err(YamlError::new(
                next.line,
                "multi-line values are not supported",
            )),
            _ => Ok(()),
        }
    }

    fn mapping(&mut self, indent: usize, path: &[Seg]) -> Result<YMap, YamlError> {
        let mut out = YMap::default();
        while let Some(tok) = self.toks.get(self.i).cloned() {
            if tok.indent < indent {
                break;
            }
            if tok.indent > indent {
                return Err(YamlError::new(tok.line, "unexpected indentation"));
            }
            if is_dash(&tok.content) {
                return Err(YamlError::new(
                    tok.line,
                    "list item where a key was expected",
                ));
            }
            let Some((raw_key, rest)) = split_key(&tok.content) else {
                return Err(YamlError::new(tok.line, "expected 'key: value'"));
            };
            let key = unquote_key(&raw_key);
            if key.is_empty() {
                return Err(YamlError::new(tok.line, "empty key"));
            }
            self.i += 1;
            let kp = child(path, Seg::Key(key.clone()));
            self.lines.insert(kp.clone(), tok.line);
            let val = if rest.is_empty() {
                match self.toks.get(self.i) {
                    Some(next) if next.indent > indent => {
                        let deeper = next.indent;
                        self.value(deeper, &kp)?
                    }
                    Some(next) if next.indent == indent && is_dash(&next.content) => {
                        Yaml::List(self.list(indent, &kp)?)
                    }
                    _ => Yaml::Null,
                }
            } else {
                let val = scalar(&rest, tok.line)?;
                self.no_continuation(indent)?;
                val
            };
            // a key written twice merges per leaf
            let merge_into = matches!(out.get(&key), Some(Yaml::Map(_)));
            match (merge_into, val) {
                (true, Yaml::Map(incoming)) => {
                    if let Some(Yaml::Map(existing)) = out.get_mut(&key) {
                        self.merge(existing, incoming, &kp);
                    }
                }
                (_, val) => {
                    if out.contains_key(&key) {
                        self.dups.push((kp, tok.line));
                    }
                    out.insert(key, val);
                }
            }
        }
        Ok(out)
    }

    fn merge(&mut self, a: &mut YMap, b: YMap, path: &[Seg]) {
        for (k, v) in b.0 {
            let kp = child(path, Seg::Key(k.clone()));
            let nested = matches!(a.get(&k), Some(Yaml::Map(_)));
            match (nested, v) {
                (true, Yaml::Map(incoming)) => {
                    if let Some(Yaml::Map(existing)) = a.get_mut(&k) {
                        self.merge(existing, incoming, &kp);
                    }
                }
                (_, v) => {
                    if a.contains_key(&k) {
                        let line = self.lines.get(&kp).copied().unwrap_or(0);
                        self.dups.push((kp, line));
                    }
                    a.insert(k, v);
                }
            }
        }
    }

    fn list(&mut self, indent: usize, path: &[Seg]) -> Result<Vec<Yaml>, YamlError> {
        let mut out = Vec::new();
        while let Some(tok) = self.toks.get(self.i).cloned() {
            if tok.indent < indent {
                break;
            }
            if tok.indent > indent {
                return Err(YamlError::new(tok.line, "unexpected indentation"));
            }
            if !is_dash(&tok.content) {
                break;
            }
            let after = tok
                .content
                .strip_prefix('-')
                .unwrap_or_default()
                .trim_start_matches(is_py_space)
                .to_string();
            let off = tok.content.chars().count() - after.chars().count();
            let ip = child(path, Seg::Idx(out.len()));
            self.lines.insert(ip.clone(), tok.line);
            let val = if after.is_empty() {
                self.i += 1;
                match self.toks.get(self.i) {
                    Some(next) if next.indent > indent => {
                        let deeper = next.indent;
                        self.value(deeper, &ip)?
                    }
                    _ => Yaml::Null,
                }
            } else if split_key(&after).is_some() {
                if let Some(slot) = self.toks.get_mut(self.i) {
                    *slot = Tok {
                        indent: indent + off,
                        content: after,
                        line: tok.line,
                    };
                }
                Yaml::Map(self.mapping(indent + off, &ip)?)
            } else {
                self.i += 1;
                let val = scalar(&after, tok.line)?;
                self.no_continuation(indent)?;
                val
            };
            out.push(val);
        }
        Ok(out)
    }
}

/// A key wrapped in one pair of matching quotes loses them; nothing inside is unescaped.
fn unquote_key(key: &str) -> String {
    let chars: Vec<char> = key.chars().collect();
    match (chars.first(), chars.last()) {
        (Some(&f), Some(&l)) if (f == '\'' || f == '"') && chars.len() > 1 && f == l => {
            collect(chars.get(1..chars.len() - 1).unwrap_or_default())
        }
        _ => key.to_string(),
    }
}

/// Python's `parse_yaml(text, line_offset)`: the data, the line of every key and
/// list item (plus `line_offset`), and the keys written twice in one mapping.
///
/// # Errors
/// [`YamlError`] on anything outside the accepted subset (merge rule 10: the
/// caller skips the whole block).
pub(crate) fn parse_yaml(text: &str, line_offset: usize) -> Result<Parsed, YamlError> {
    let mut toks = Vec::new();
    for (n, raw) in splitlines(text).into_iter().enumerate() {
        let line = n + 1 + line_offset;
        let body = raw.trim_start_matches(' ');
        if body.starts_with('\t') {
            return Err(YamlError::new(line, "tabs are not allowed for indentation"));
        }
        let content = strip_comment(body);
        if !content.is_empty() {
            toks.push(Tok {
                indent: raw.len() - body.len(),
                content,
                line,
            });
        }
    }
    let Some(first) = toks.first().cloned() else {
        return Ok(Parsed::default());
    };
    if is_dash(&first.content) {
        return Err(YamlError::new(first.line, "the block must be a mapping"));
    }
    let mut reader = Reader {
        toks,
        i: 0,
        lines: Lines::new(),
        dups: Vec::new(),
    };
    let data = reader.mapping(first.indent, &[])?;
    if let Some(rest) = reader.toks.get(reader.i) {
        return Err(YamlError::new(rest.line, "unexpected indentation"));
    }
    Ok(Parsed {
        data,
        lines: reader.lines,
        dups: reader.dups,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(k: &str) -> Seg {
        Seg::Key(k.to_string())
    }

    fn s(text: &str) -> Yaml {
        Yaml::Str(text.to_string())
    }

    fn int(n: i64) -> Yaml {
        Yaml::Int(Int::from(n))
    }

    fn map(entries: Vec<(&str, Yaml)>) -> Yaml {
        let mut m = YMap::default();
        for (k, v) in entries {
            m.insert(k.to_string(), v);
        }
        Yaml::Map(m)
    }

    fn fail(text: &str) -> (usize, String) {
        let e = parse_yaml(text, 0).expect_err("refused");
        (e.line, e.message)
    }

    #[test]
    fn reads_the_shipped_subset_with_lines() {
        let got = parse_yaml(
            "a:\n  b: [x, 'y z']  # c\n  c:\n    - k: 1\n      m: two\n",
            0,
        )
        .expect("parses");
        let want = map(vec![(
            "a",
            map(vec![
                ("b", Yaml::List(vec![s("x"), s("y z")])),
                (
                    "c",
                    Yaml::List(vec![map(vec![("k", int(1)), ("m", s("two"))])]),
                ),
            ]),
        )]);
        assert_eq!(Yaml::Map(got.data), want);
        assert_eq!(got.lines.get([key("a"), key("b")].as_slice()), Some(&2));
        assert_eq!(
            got.lines
                .get([key("a"), key("c"), Seg::Idx(0), key("m")].as_slice()),
            Some(&5)
        );
        assert_eq!(got.dups.len(), 0);
        let shifted = parse_yaml("a: 1", 6).expect("parses");
        assert_eq!(shifted.lines.get([key("a")].as_slice()), Some(&7));
    }

    #[test]
    fn scalars_follow_the_python_reader() {
        let got = parse_yaml(
            "a: ~\nb: null\nc: on\nd: true\ne: -3\nf: '' \ng: 'it''s'\nh: \"a\\u00e9\\n\"\ni: {}\nj: []\nk: 1.5\nl:\n",
            0,
        )
        .expect("parses");
        let want = map(vec![
            ("a", Yaml::Null),
            ("b", Yaml::Null),
            ("c", s("on")),
            ("d", s("true")),
            ("e", int(-3)),
            ("f", s("")),
            ("g", s("it's")),
            ("h", s("a\u{e9}\n")),
            ("i", map(vec![])),
            ("j", Yaml::List(vec![])),
            ("k", s("1.5")),
            ("l", Yaml::Null),
        ]);
        assert_eq!(Yaml::Map(got.data), want);
        let big = parse_yaml("n: \u{662}\nm: 99999999999999999999999\n", 0).expect("parses");
        assert_eq!(big.data.get("n"), Some(&int(2)));
        assert_eq!(
            big.data.get("m").map(Yaml::py_repr).as_deref(),
            Some("99999999999999999999999")
        );
    }

    #[test]
    fn comments_start_after_a_blank_outside_quotes() {
        let got = parse_yaml(
            "a: x#y # c\nb: 'p # q' # c\nc: \"p \\\" # q\" # c\n# only\n",
            0,
        )
        .expect("parses");
        assert_eq!(got.data.get("a"), Some(&s("x#y")));
        assert_eq!(got.data.get("b"), Some(&s("p # q")));
        assert_eq!(got.data.get("c"), Some(&s("p \" # q")));
    }

    #[test]
    fn refuses_what_the_python_reader_refuses() {
        for (text, line, message) in [
            ("a: {b: 1}", 1, "flow maps are not supported"),
            ("a: &x 1", 1, "unsupported YAML construct '&'"),
            ("a: |\n  x", 1, "unsupported YAML construct '|'"),
            ("a:\n\tb: 1", 2, "tabs are not allowed for indentation"),
            ("- a", 1, "the block must be a mapping"),
            ("a: x\n  b: y", 2, "multi-line values are not supported"),
            ("a:\n    b: 1\n  c: 2", 3, "unexpected indentation"),
            ("  a: 1\nb: 2", 2, "unexpected indentation"),
            ("a: 1\nb", 2, "expected 'key: value'"),
            ("a:\n  - x\n  b: 1", 3, "unexpected indentation"),
            (
                "a: [x, [y]]",
                1,
                "nested flow collections are not supported",
            ),
            ("a: [x,, y]", 1, "empty item in a flow list"),
            ("a: [x", 1, "unterminated flow list"),
            ("a: 'x", 1, "bad single-quoted scalar"),
            ("a: 'x' y'", 1, "bad single-quoted scalar"),
            ("a: \"x", 1, "bad double-quoted scalar"),
            ("a: \"x\" y", 1, "bad double-quoted scalar"),
            ("a: \"\\q\"", 1, "bad double-quoted scalar"),
            ("a: \"\\u12\"", 1, "bad double-quoted scalar"),
            ("a: \"x\ty\"", 1, "bad double-quoted scalar"),
            ("'': 1", 1, "empty key"),
            ("a: 1\n- b", 2, "list item where a key was expected"),
            ("a: {}\n[x]: 1", 2, "expected 'key: value'"),
        ] {
            assert_eq!(fail(text), (line, message.to_string()), "{text:?}");
        }
        assert_eq!(
            parse_yaml("a: [x,, y]", 4)
                .expect_err("refused")
                .to_string(),
            "line 5: empty item in a flow list"
        );
    }

    #[test]
    fn keys_written_twice_merge_per_leaf_and_report_the_later_line() {
        let got =
            parse_yaml("a:\n  x: 1\n  y: 2\na:\n  y: 3\n  z: 4\nb: 1\nb: 2\n", 0).expect("parses");
        let want = map(vec![
            ("a", map(vec![("x", int(1)), ("y", int(3)), ("z", int(4))])),
            ("b", int(2)),
        ]);
        assert_eq!(Yaml::Map(got.data), want);
        assert_eq!(
            got.dups,
            vec![(vec![key("a"), key("y")], 5), (vec![key("b")], 8)]
        );
        assert_eq!(got.lines.get([key("a"), key("y")].as_slice()), Some(&5));
    }

    #[test]
    fn list_items_hold_scalars_nested_blocks_and_mappings() {
        let got = parse_yaml(
            "a:\n- x\n- - y\n-\n  k: 1\n- \"q\": 2\n  r: 3\nb:\n  -\n",
            0,
        )
        .expect("parses");
        let want = map(vec![
            (
                "a",
                Yaml::List(vec![
                    s("x"),
                    s("- y"),
                    map(vec![("k", int(1))]),
                    map(vec![("q", int(2)), ("r", int(3))]),
                ]),
            ),
            ("b", Yaml::List(vec![Yaml::Null])),
        ]);
        assert_eq!(Yaml::Map(got.data), want);
        assert_eq!(
            got.lines.get([key("a"), Seg::Idx(3), key("r")].as_slice()),
            Some(&7)
        );
    }

    #[test]
    fn quotes_in_keys_and_flow_lists() {
        let got = parse_yaml("'a b': [ 'x, y' , \"z\" ]\n\"c:d\": 1\n", 0).expect("parses");
        assert_eq!(
            got.data.get("a b"),
            Some(&Yaml::List(vec![s("x, y"), s("z")]))
        );
        assert_eq!(got.data.get("c:d"), Some(&int(1)));
    }

    #[test]
    fn json_strings_decode_like_python() {
        let got = parse_yaml("a: \"\\ud83d\\ude00\\/\\b\"\nb: \"\\ud800\"\n", 0).expect("parses");
        assert_eq!(got.data.get("a"), Some(&s("\u{1f600}/\u{8}")));
        assert_eq!(got.data.get("b"), Some(&s("\u{fffd}")));
    }

    #[test]
    fn values_print_as_python_str_and_repr() {
        let v = map(vec![
            ("a", Yaml::List(vec![s("x'y"), int(2), Yaml::Null])),
            ("b", map(vec![])),
        ]);
        assert_eq!(v.py_repr(), "{'a': [\"x'y\", 2, None], 'b': {}}");
        assert_eq!(s("x").py_str(), "x");
        assert_eq!(s("x").py_repr(), "'x'");
        assert_eq!(Yaml::Null.py_str(), "None");
    }

    #[test]
    fn empty_and_comment_only_text_is_an_empty_mapping() {
        for text in ["", "\n  \n# c\n"] {
            let got = parse_yaml(text, 0).expect("parses");
            assert!(got.data.is_empty() && got.lines.is_empty() && got.dups.is_empty());
        }
    }

    #[test]
    fn unicode_line_breaks_split_lines_like_str_splitlines() {
        let got = parse_yaml("a: 1\u{2028}b: 2\u{85}c:\n  d: 3\r  e: 4", 0).expect("parses");
        assert_eq!(got.lines.get([key("b")].as_slice()), Some(&2));
        assert_eq!(got.lines.get([key("c"), key("e")].as_slice()), Some(&5));
    }
}
