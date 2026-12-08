//! Path globs for `blocks.paths` and the door rules.
//!
//! Patterns and paths are `/`-separated and repository-relative. `**` as a
//! whole segment matches any number of segments, none included; `*` matches
//! any run of characters inside one segment, `?` one character of it. Any
//! other character, `[` and `\` included, matches itself.

/// True when `pattern` is well formed: non-empty, relative, no empty, `.` or
/// `..` segment, no NUL, and `**` only as a whole segment.
#[must_use]
pub fn is_valid(pattern: &str) -> bool {
    !pattern.is_empty()
        && !pattern.contains('\0')
        && pattern.split('/').all(|segment| {
            !segment.is_empty()
                && segment != "."
                && segment != ".."
                && (segment == "**" || !segment.contains("**"))
        })
}

/// True when `path` matches `pattern`; a malformed pattern matches nothing.
/// With `fold_case` both sides compare lower-cased, for a case-insensitive
/// file system.
#[must_use]
pub fn matches(pattern: &str, path: &str, fold_case: bool) -> bool {
    if !is_valid(pattern) {
        return false;
    }
    if fold_case {
        segments_match(&pattern.to_lowercase(), &path.to_lowercase())
    } else {
        segments_match(pattern, path)
    }
}

/// Segment-by-segment match; row `i` of the table says which prefixes of the
/// path the first `i` pattern segments match.
fn segments_match(pattern: &str, path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    let start: Vec<bool> = std::iter::once(true)
        .chain(parts.iter().map(|_| false))
        .collect();
    let end = pattern.split('/').fold(start, |row, segment| {
        if segment == "**" {
            row.iter()
                .scan(false, |seen, &reached| {
                    *seen |= reached;
                    Some(*seen)
                })
                .collect()
        } else {
            std::iter::once(false)
                .chain(
                    row.iter()
                        .zip(&parts)
                        .map(|(&reached, part)| reached && segment_matches(segment, part)),
                )
                .collect()
        }
    });
    end.last().copied().unwrap_or(false)
}

/// One segment against a pattern of literals, `*` and `?`.
fn segment_matches(pattern: &str, text: &str) -> bool {
    let text: Vec<char> = text.chars().collect();
    let start: Vec<bool> = std::iter::once(true)
        .chain(text.iter().map(|_| false))
        .collect();
    let end = pattern.chars().fold(start, |row, symbol| match symbol {
        '*' => row
            .iter()
            .scan(false, |seen, &reached| {
                *seen |= reached;
                Some(*seen)
            })
            .collect(),
        _ => std::iter::once(false)
            .chain(
                row.iter()
                    .zip(&text)
                    .map(|(&reached, &c)| reached && (symbol == '?' || symbol == c)),
            )
            .collect(),
    });
    end.last().copied().unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn yes(pattern: &str, path: &str) {
        assert!(
            matches(pattern, path, false),
            "{pattern} should match {path}"
        );
    }

    fn no(pattern: &str, path: &str) {
        assert!(
            !matches(pattern, path, false),
            "{pattern} should not match {path}"
        );
    }

    #[test]
    fn a_literal_matches_only_itself() {
        yes("Cargo.toml", "Cargo.toml");
        no("Cargo.toml", "crates/Cargo.toml");
        no("Cargo.toml", "Cargo.toml.bak");
        no("Cargo.toml", "Cargo.tom");
    }

    #[test]
    fn star_stays_inside_a_segment() {
        yes("*.lock", "Cargo.lock");
        yes("a*c", "abbbc");
        yes("a*c", "ac");
        yes("src/*.rs", "src/lib.rs");
        no("*.lock", "crates/Cargo.lock");
        no("src/*.rs", "src/a/lib.rs");
        no("*", "a/b");
    }

    #[test]
    fn question_mark_is_one_character_of_a_segment() {
        yes("a?c", "abc");
        no("a?c", "ac");
        no("a?c", "abbc");
        no("a?c", "a/c");
        yes("é?", "éa");
    }

    #[test]
    fn double_star_spans_any_depth_including_none() {
        yes(".claude/**", ".claude/rules/a.md");
        yes(".claude/**", ".claude/a.md");
        yes("**/Cargo.toml", "Cargo.toml");
        yes("**/Cargo.toml", "crates/hex/Cargo.toml");
        yes("a/**/b", "a/b");
        yes("a/**/b", "a/x/y/b");
        yes("**", "anything/at/all");
        yes("a/**/**/b", "a/b");
        no(".claude/**", ".claudeX/a.md");
        no("a/**/b", "a/x/c");
        no("**/Cargo.toml", "Cargo.toml.bak");
    }

    #[test]
    fn a_trailing_double_star_needs_the_directory_prefix_only() {
        no("a/**", "b/a/c");
        yes("a/**", "a/c");
        no("a/**/b", "ab");
    }

    #[test]
    fn case_folding_is_opt_in() {
        no("Cargo.toml", "cargo.toml");
        assert!(matches("Cargo.toml", "cargo.TOML", true));
        assert!(matches(".Claude/**", ".claude/Rules/A.md", true));
        assert!(!matches("a", "b", true));
    }

    #[test]
    fn a_malformed_pattern_is_invalid_and_matches_nothing() {
        for bad in [
            "", "/abs", "a//b", "a/", "a/../b", "./a", "a/b**", "**a", "a\0b",
        ] {
            assert!(!is_valid(bad), "{bad:?}");
            assert!(!matches(bad, "a/b", false), "{bad:?}");
        }
        for good in ["**", "a/**/b", "*.lock", "a?", "[x]", "a\\b"] {
            assert!(is_valid(good), "{good:?}");
        }
        yes("[x]", "[x]");
    }
}
