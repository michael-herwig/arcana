//! Finding identity and the checks on refs and paths (`review.py` `# --- identity`).

use std::fmt::Write as _;

use sha2::{Digest, Sha256};

use crate::py::{py_split, py_strip};

/// Longest revision argument, in characters.
const REF_MAX: usize = 255;

/// The anchor with its white space collapsed, stripped and lower-cased.
pub(super) fn norm_anchor(anchor: &str) -> String {
    py_split(anchor)
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// The first 16 hex digits of a sha256 over file, symbol, class and the normalised anchor (NUL-joined).
/// No line number enters it; an empty anchor adds the normalised summary, so two anchorless findings of
/// one symbol stay apart.
pub(super) fn fingerprint(
    file: &str,
    symbol: &str,
    class: &str,
    anchor: &str,
    summary: &str,
) -> String {
    let anchor = norm_anchor(anchor);
    let mut parts = vec![file.to_owned(), symbol.to_owned(), class.to_owned()];
    let anchorless = anchor.is_empty();
    parts.push(anchor);
    if anchorless {
        parts.push(norm_anchor(summary));
    }
    sha_prefix(parts.join("\0").as_bytes(), 16)
}

/// The first `digits` lower-case hex digits of the sha256 of `bytes`.
pub(super) fn sha_prefix(bytes: &[u8], digits: usize) -> String {
    let mut hex = Sha256::digest(bytes)
        .iter()
        .fold(String::new(), |mut out, b| {
            // Writing to a String cannot fail.
            let _ = write!(out, "{b:02x}");
            out
        });
    hex.truncate(digits);
    hex
}

/// True when `text` is a revision the verbs accept: `^[A-Za-z0-9][A-Za-z0-9._/@^~+-]{0,254}$`, no `..`.
pub(super) fn ref_ok(text: &str) -> bool {
    let mut chars = text.chars();
    let first = chars.next().is_some_and(|c| c.is_ascii_alphanumeric());
    first
        && text.chars().count() <= REF_MAX
        && chars.all(|c| c.is_ascii_alphanumeric() || "._/@^~+-".contains(c))
        && !text.contains("..")
}

/// A character `_path_ok` refuses in a path: `"`, backslash, a control character.
fn odd(c: char) -> bool {
    c == '"' || c == '\\' || c <= '\u{1f}' || c == '\u{7f}'
}

/// A repo-relative path a finding may carry: not absolute, no drive letter, no `..` component and no
/// `"`, backslash or control character.
pub(super) fn path_ok(path: &str) -> bool {
    let mut chars = path.chars();
    let drive =
        matches!((chars.next(), chars.next()), (Some(a), Some(':')) if a.is_ascii_alphabetic());
    !path.is_empty()
        && !path.starts_with('/')
        && !drive
        && !path.split('/').any(|part| part == "..")
        && !path.chars().any(odd)
}

/// A changed path as listed (files.txt, text output, anchor paths, gate findings): one `path_ok` refuses
/// has each `..`, `"`, backslash and control character replaced by `?`, and a leading `/` too.
pub(super) fn shown(path: &str) -> String {
    if path_ok(path) {
        return path.to_owned();
    }
    let chars: Vec<char> = path.chars().collect();
    let mut out = String::with_capacity(path.len());
    let mut at = 0;
    while let Some(&c) = chars.get(at) {
        if c == '.' && chars.get(at + 1) == Some(&'.') {
            out.push('?');
            at += 2;
        } else {
            out.push(if odd(c) { '?' } else { c });
            at += 1;
        }
    }
    match out.strip_prefix('/') {
        Some(rest) => format!("?{rest}"),
        None => out,
    }
}

/// `text` with control characters as spaces and `"` as `'`, stripped and cut to `n` characters plus `…`.
pub(super) fn clip(text: &str, n: usize) -> String {
    let spaced: String = text
        .chars()
        .map(|c| {
            if c <= '\u{1f}' || c == '\u{7f}' {
                ' '
            } else {
                c
            }
        })
        .collect::<String>()
        .replace('"', "'");
    let t = py_strip(&spaced);
    if t.chars().count() > n {
        let head: String = t.chars().take(n).collect();
        format!("{head}\u{2026}")
    } else {
        t.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fingerprint_matches_the_spine() {
        assert_eq!(
            fingerprint("a.py", "alpha", "correctness", "  X = 1 \t", ""),
            "edcca74ca88c9456"
        );
        assert_eq!(
            fingerprint("a.py", "", "quality", "", "  The  Summary "),
            "8d79da601900ea67"
        );
    }

    #[test]
    fn the_fingerprint_ignores_case_and_spacing_and_an_anchor_ignores_the_summary() {
        let a = fingerprint("f", "s", "test", "Foo   BAR", "one");
        assert_eq!(a, fingerprint("f", "s", "test", " foo bar\n", "two"));
        assert_ne!(
            fingerprint("f", "s", "test", "", "one"),
            fingerprint("f", "s", "test", "", "two")
        );
        assert_ne!(a, fingerprint("f", "t", "test", "foo bar", ""));
    }

    #[test]
    fn a_revision_is_a_bounded_plain_name() {
        for good in ["main", "HEAD~1", "v1.2/x@1", "a", "9f", &"a".repeat(255)] {
            assert!(ref_ok(good), "{good}");
        }
        for bad in [
            "",
            "-x",
            "/x",
            ".x",
            "a..b",
            "a b",
            "a\n",
            "a;b",
            "é",
            "a:b",
            "a\\b",
            &"a".repeat(256),
        ] {
            assert!(!ref_ok(bad), "{bad:?}");
        }
    }

    #[test]
    fn a_finding_path_is_relative_and_clean() {
        for good in ["a/b.py", "a/..b", "...", "a b", "é.py"] {
            assert!(path_ok(good), "{good}");
        }
        for bad in [
            "", "/a", "C:x", "a/../b", "..", "a\"b", "a\\b", "a\u{1}b", "a\u{7f}", "a\nb",
        ] {
            assert!(!path_ok(bad), "{bad:?}");
        }
    }

    #[test]
    fn a_shown_path_replaces_what_path_ok_refuses() {
        assert_eq!(shown("/a/../b\"c\\d\u{1}"), "?a/?/b?c?d?");
        assert_eq!(shown("a..b"), "a..b");
        assert_eq!(shown("..."), "...");
        assert_eq!(shown("C:x"), "C:x");
        assert_eq!(shown(".."), "?");
        assert_eq!(shown("x/..."), "x/...");
        assert_eq!(shown("x/../..."), "x/?/?.");
        assert_eq!(shown("/"), "?");
    }

    #[test]
    fn a_clip_cleans_and_cuts() {
        let text = "  a\"b\u{0}c  ".repeat(10);
        assert_eq!(clip(&text, 20), "a'b c    a'b c    a'\u{2026}");
        assert_eq!(clip("  short \n", 60), "short");
        assert_eq!(clip("abc", 3), "abc");
        assert_eq!(clip("abcd", 3), "abc\u{2026}");
    }
}
