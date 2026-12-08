//! Readers and scanners `kb` shares: header fields, front matter, and the
//! hand-written forms of the Python lookaround patterns.

use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use crate::py::{endswith, is_py_space, py_split, py_strip, re, read_text, splitlines};

/// A `kb` step that failed the way the Python spine raises (unreadable file).
pub(super) type Res<T> = Result<T, String>;

/// Python's `Path.read_text(encoding="utf-8")`; the error is the stderr line.
pub(super) fn read(path: &Path) -> Res<String> {
    read_text(path).map_err(|e| format!("Error: cannot read {}: {e}", path.display()))
}

/// The lines of a file, as `str.splitlines()` yields them.
pub(super) fn read_lines(path: &Path) -> Res<Vec<String>> {
    Ok(splitlines(&read(path)?)
        .into_iter()
        .map(str::to_owned)
        .collect())
}

static DIGIT: LazyLock<Regex> = LazyLock::new(|| re(r"^\d$"));

/// Python's `\d` for one character: a Unicode decimal digit.
pub(super) fn is_digit(c: char) -> bool {
    DIGIT.is_match(c.encode_utf8(&mut [0; 4]))
}

/// Python's `\w` for one character.
pub(super) fn is_word(c: char) -> bool {
    c == '_' || c.is_alphanumeric()
}

/// A file name that ends in `.md`, case-sensitively like the glob.
pub(super) fn is_md(name: &str) -> bool {
    endswith(name, ".md")
}

/// A `**Name:** value` header line.
#[derive(Debug, Clone)]
pub(super) struct Field {
    /// The stripped value.
    pub(super) value: String,
    /// 1-based line.
    pub(super) line: usize,
    /// 0-based line index.
    pub(super) idx: usize,
}

/// The first `**Name:** value` line.
pub(super) fn field<S: AsRef<str>>(lines: &[S], name: &str) -> Option<Field> {
    let pat = re(&format!(r"^\*\*{}:\*\*[ \t]*(.*)", regex::escape(name)));
    lines.iter().enumerate().find_map(|(idx, line)| {
        let caps = pat.captures(line.as_ref())?;
        Some(Field {
            value: py_strip(caps.get(1).map_or("", |m| m.as_str())).to_owned(),
            line: idx + 1,
            idx,
        })
    })
}

/// A field value plus its continuation lines (until blank, `**` or `#`).
pub(super) fn block<S: AsRef<str>>(lines: &[S], idx: usize, first: &str) -> String {
    let mut parts = vec![first.to_owned()];
    for line in lines.iter().skip(idx + 1) {
        let line = line.as_ref();
        if py_strip(line).is_empty() || line.starts_with("**") || line.starts_with('#') {
            break;
        }
        parts.push(py_strip(line).to_owned());
    }
    parts.join(" ")
}

fn chars_of(text: &str) -> Vec<char> {
    text.chars().collect()
}

fn is_digit_at(c: &[char], at: usize) -> bool {
    c.get(at).copied().is_some_and(is_digit)
}

/// `(?<![\d-])(?:adr_)?(\d{4})(?![\d-])` as a findall of group 1.
pub(super) fn adr_id_scan(text: &str) -> Vec<String> {
    let c = chars_of(text);
    let n = c.len();
    let digits4 = |at: usize| (0..4).all(|k| is_digit_at(&c, at + k));
    let ok_after = |end: usize| c.get(end).is_none_or(|&x| !(is_digit(x) || x == '-'));
    let mut out = Vec::new();
    let mut i = 0;
    while i < n {
        let before_ok = i == 0 || c.get(i - 1).is_none_or(|&x| !(is_digit(x) || x == '-'));
        let prefixed = c.get(i..i + 4).is_some_and(|w| w == ['a', 'd', 'r', '_']);
        let mut found = false;
        if before_ok {
            let starts: &[usize] = if prefixed { &[i + 4, i] } else { &[i] };
            for &s in starts {
                if digits4(s) && ok_after(s + 4) {
                    out.push(c.get(s..s + 4).unwrap_or_default().iter().collect());
                    i = s + 4;
                    found = true;
                    break;
                }
            }
        }
        if !found {
            i += 1;
        }
    }
    out
}

/// `(?<!\d)<needle>(?!\d)` found anywhere in `text`.
pub(super) fn has_standalone(text: &str, needle: &str) -> bool {
    let c = chars_of(text);
    let want = chars_of(needle);
    let k = want.len();
    (0..c.len()).any(|i| {
        c.get(i..i + k) == Some(want.as_slice())
            && (i == 0 || !is_digit_at(&c, i - 1))
            && !is_digit_at(&c, i + k)
    })
}

/// `(?<![\w-])(?:C-\d+|S-\d{3,}|I\d{2})(?!\w)` as a findall.
pub(super) fn contract_ids(text: &str) -> Vec<String> {
    let c = chars_of(text);
    let n = c.len();
    let digits_end = |from: usize, min: usize| {
        let mut e = from;
        while is_digit_at(&c, e) {
            e += 1;
        }
        (e - from >= min).then_some(e)
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i < n {
        let blocked = i > 0 && c.get(i - 1).is_some_and(|&x| is_word(x) || x == '-');
        let next = c.get(i + 1).copied();
        let end = if blocked {
            None
        } else {
            match c.get(i).copied() {
                Some('C') if next == Some('-') => digits_end(i + 2, 1),
                Some('S') if next == Some('-') => digits_end(i + 2, 3),
                Some('I') if is_digit_at(&c, i + 1) && is_digit_at(&c, i + 2) => Some(i + 3),
                _ => None,
            }
        };
        match end {
            Some(e) if c.get(e).is_none_or(|&x| !is_word(x)) => {
                out.push(c.get(i..e).unwrap_or_default().iter().collect());
                i = e;
            }
            _ => i += 1,
        }
    }
    out
}

/// Python's `bytes.decode("utf-8", "ignore")`.
pub(super) fn decode_ignore(bytes: &[u8]) -> String {
    let mut out = String::new();
    let mut rest = bytes;
    loop {
        match std::str::from_utf8(rest) {
            Ok(text) => {
                out.push_str(text);
                return out;
            }
            Err(e) => {
                let (good, bad) = rest.split_at(e.valid_up_to());
                out.push_str(std::str::from_utf8(good).unwrap_or_default());
                match e.error_len() {
                    Some(len) => rest = bad.get(len..).unwrap_or_default(),
                    None => return out,
                }
            }
        }
    }
}

// --- bare "never" sentences ---------------------------------------------------

static FENCE: LazyLock<Regex> = LazyLock::new(|| re(r"(?s)```.*?```"));
static ABBREV: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:e\.g|i\.e|vs)\."));
static NEVER: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\bnever\b"));
static REASON: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)\b(because|since|so that|otherwise|unless|or else|which|as|when|while|if)\b")
});

/// After a newline: `\s*(?:[-*]|\d+\.)\s`.
fn list_item_follows(c: &[char], from: usize) -> bool {
    let mut p = from;
    while c.get(p).is_some_and(|&x| is_py_space(x)) {
        p += 1;
    }
    let space_at = |at: usize| c.get(at).is_some_and(|&x| is_py_space(x));
    if matches!(c.get(p), Some('-' | '*')) {
        return space_at(p + 1);
    }
    let mut q = p;
    while is_digit_at(c, q) {
        q += 1;
    }
    q > p && c.get(q) == Some(&'.') && space_at(q + 1)
}

/// The matches of `(?<=[.!?])\s+|\n{2,}|\n(?=\s*(?:[-*]|\d+\.)\s)` as
/// `(start, end)` character offsets.
fn sentence_ends(c: &[char]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(&here) = c.get(i) {
        let after_stop = i > 0 && matches!(c.get(i - 1), Some('.' | '!' | '?'));
        let end = if after_stop && is_py_space(here) {
            let mut j = i;
            while c.get(j).is_some_and(|&x| is_py_space(x)) {
                j += 1;
            }
            Some(j)
        } else if here == '\n' && c.get(i + 1) == Some(&'\n') {
            let mut j = i;
            while c.get(j) == Some(&'\n') {
                j += 1;
            }
            Some(j)
        } else if here == '\n' && list_item_follows(c, i + 1) {
            Some(i + 1)
        } else {
            None
        };
        match end {
            Some(j) => {
                out.push((i, j));
                i = j;
            }
            None => i += 1,
        }
    }
    out
}

/// `[(1-based line, sentence)]` for each sentence holding a bare "never".
/// Code fences are blanked in place, so offsets and line numbers hold.
pub(super) fn bare_never_lines(text: &str) -> Vec<(usize, String)> {
    let blanked = FENCE.replace_all(text, |caps: &regex::Captures<'_>| {
        caps.get(0)
            .map_or("", |m| m.as_str())
            .chars()
            .map(|ch| if ch == '\n' { '\n' } else { ' ' })
            .collect::<String>()
    });
    let masked = ABBREV.replace_all(&blanked, |caps: &regex::Captures<'_>| {
        caps.get(0).map_or("", |m| m.as_str()).replace('.', "_")
    });
    let c = chars_of(&masked);
    let mut bounds = sentence_ends(&c);
    bounds.push((c.len(), c.len()));
    let mut out = Vec::new();
    let mut pos = 0;
    for (end, next) in bounds {
        let sentence: String = c.get(pos..end).unwrap_or_default().iter().collect();
        if let Some(hit) = NEVER.find(&sentence)
            && !REASON.is_match(&sentence)
        {
            let at = pos
                + sentence
                    .get(..hit.start())
                    .unwrap_or_default()
                    .chars()
                    .count();
            let line = c
                .get(..at)
                .unwrap_or_default()
                .iter()
                .filter(|&&x| x == '\n')
                .count()
                + 1;
            out.push((line, py_strip(&sentence).to_owned()));
        }
        pos = next;
    }
    out
}

// --- front matter ---------------------------------------------------------------

/// `(front matter lines, index of the first body line)`; `([], 0)` without one.
pub(super) fn front(lines: &[String]) -> (&[String], usize) {
    if lines.first().is_some_and(|l| py_strip(l) == "---")
        && let Some(close) = lines
            .iter()
            .enumerate()
            .skip(1)
            .find_map(|(i, l)| (py_strip(l) == "---").then_some(i))
    {
        return (lines.get(1..close).unwrap_or_default(), close + 1);
    }
    (&[], 0)
}

static DESCRIPTION: LazyLock<Regex> = LazyLock::new(|| re(r"^description:[ \t]*(.*)"));
static BLOCK_SCALAR: LazyLock<Regex> = LazyLock::new(|| re(r"^[>|][+-]?\d*$"));

/// The whitespace-collapsed description and its 1-based line.
pub(super) fn front_description(lines: &[String]) -> Option<(String, usize)> {
    let (fm, _) = front(lines);
    for (i, line) in fm.iter().enumerate() {
        let Some(caps) = DESCRIPTION.captures(line) else {
            continue;
        };
        let first = caps.get(1).map_or("", |m| m.as_str());
        let mut parts: Vec<&str> = if BLOCK_SCALAR.is_match(py_strip(first)) {
            Vec::new()
        } else {
            vec![first]
        };
        for next in fm.iter().skip(i + 1) {
            let indented = next.chars().next().is_some_and(is_py_space);
            if !py_strip(next).is_empty() && !indented {
                break;
            }
            parts.push(next);
        }
        let joined = parts.join(" ");
        let text: Vec<&str> = py_split(&joined).collect();
        let mut text = text.join(" ");
        let chars: Vec<char> = text.chars().collect();
        if let (Some(&a), Some(&z)) = (chars.first(), chars.last())
            && chars.len() > 1
            && (a == '"' || a == '\'')
            && a == z
        {
            text = chars
                .get(1..chars.len() - 1)
                .unwrap_or_default()
                .iter()
                .collect();
        }
        return Some((text, i + 2));
    }
    None
}

/// `", ".join(items[:10]) + (", ..." if more)`.
pub(super) fn listed(items: &[String]) -> String {
    let head = items
        .iter()
        .take(10)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    if items.len() > 10 {
        format!("{head}, ...")
    } else {
        head
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adr_ids_follow_the_lookarounds() {
        assert_eq!(
            adr_id_scan("see adr_0002 and 0003, x-0004 12345 adr_0005-"),
            ["0002", "0003"]
        );
        assert_eq!(adr_id_scan("x-adr_0007"), ["0007"]);
    }

    #[test]
    fn contract_ids_need_clean_edges() {
        assert_eq!(
            contract_ids("C-1 S-001 I10 abc-C-001 I010 S-12 C-1x _C-5 (C-77)"),
            ["C-1", "S-001", "I10", "C-77"]
        );
    }

    #[test]
    fn bare_never_ignores_reasons_and_fences() {
        let text = "Never skip.\nNever skip it because x.\n```\nNever here.\n```\ne.g. never do.\n- Never list\n";
        let got: Vec<usize> = bare_never_lines(text).into_iter().map(|(l, _)| l).collect();
        assert_eq!(got, [1, 6, 7]);
    }

    #[test]
    fn standalone_ids_reject_digit_neighbours() {
        assert!(has_standalone("adr_0001, x", "0001"));
        assert!(!has_standalone("10010", "0001"));
    }
}
