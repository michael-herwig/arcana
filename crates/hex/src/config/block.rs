//! Finding the config block in `hex.md`: Python's `block()` in `config.py`.

use crate::py::{is_py_space, py_strip, splitlines};

/// Why no block was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reason {
    /// No `## Preferences` heading outside a code fence.
    NoSection,
    /// The heading is not followed by a terminated yaml fence.
    NoBlock,
}

/// The carrier of the config block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Block {
    Absent(Reason),
    Present {
        /// The fence body, lines joined by `\n`.
        text: String,
        /// 1-based line in `hex.md` of the first body line.
        line: usize,
    },
}

/// An opening fence, up to three spaces then three or more of one fence character: the character and its run length.
fn fence_open(line: &str) -> Option<(char, usize)> {
    let rest = line.trim_start_matches(' ');
    if line.len() - rest.len() > 3 {
        return None;
    }
    let fence = rest.chars().next().filter(|&c| c == '`' || c == '~')?;
    let run = rest.chars().take_while(|&c| c == fence).count();
    (run >= 3).then_some((fence, run))
}

/// `^\s*<fence>{run,}\s*$`: a line that closes a fence of `run` characters.
fn fence_close(line: &str, fence: char, run: usize) -> bool {
    let rest = line.trim_start_matches(is_py_space);
    let len = rest.chars().take_while(|&c| c == fence).count();
    len >= run && rest.chars().skip(len).all(is_py_space)
}

/// A fence line with at most an info word of letters, digits, `_` and `-`, and no indent: the fence and its lower-cased info word.
fn yaml_fence(line: &str) -> Option<(char, usize, String)> {
    let (fence, run) = fence_open(line).filter(|_| !line.starts_with(' '))?;
    let rest: String = line.chars().skip(run).collect();
    let rest = rest.trim_start_matches(is_py_space);
    let info: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect();
    let tail = rest.get(info.len()..).unwrap_or_default();
    tail.chars()
        .all(is_py_space)
        .then(|| (fence, run, info.to_ascii_lowercase()))
}

/// `^##\s+Preferences\s*$`.
fn is_preferences_heading(line: &str) -> bool {
    line.strip_prefix("##")
        .is_some_and(|rest| rest.starts_with(is_py_space) && py_strip(rest) == "Preferences")
}

/// The first fenced yaml block, when it is the first content under `## Preferences`
/// (blank lines may precede it). A yaml block later in the section is not the
/// carrier; an unterminated fence is [`Reason::NoBlock`].
#[must_use]
pub(crate) fn block(memory_text: &str) -> Block {
    let lines = splitlines(memory_text);
    let mut start = None;
    let mut fence: Option<(char, usize)> = None;
    for (i, line) in lines.iter().enumerate() {
        if let Some((ch, run)) = fence {
            if fence_close(line, ch, run) {
                fence = None;
            }
        } else if let Some(open) = fence_open(line) {
            fence = Some(open);
        } else if is_preferences_heading(line) {
            start = Some(i + 1);
            break;
        }
    }
    let Some(start) = start else {
        return Block::Absent(Reason::NoSection);
    };
    let Some(j) =
        (start..lines.len()).find(|&j| lines.get(j).is_some_and(|l| !py_strip(l).is_empty()))
    else {
        return Block::Absent(Reason::NoBlock);
    };
    let Some((ch, run, info)) = lines.get(j).and_then(|l| yaml_fence(l)) else {
        return Block::Absent(Reason::NoBlock);
    };
    if info != "yaml" && info != "yml" {
        return Block::Absent(Reason::NoBlock);
    }
    let body = lines.get(j + 1..).unwrap_or_default();
    match body.iter().position(|l| fence_close(l, ch, run)) {
        Some(end) => Block::Present {
            text: body.get(..end).unwrap_or_default().join("\n"),
            line: j + 2,
        },
        None => Block::Absent(Reason::NoBlock),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn present(text: &str, line: usize) -> Block {
        Block::Present {
            text: text.to_string(),
            line,
        }
    }

    #[test]
    fn finds_the_fence_under_the_heading() {
        let md = "# M\n\n## Preferences\n\n```yaml\na: 1\nb: 2\n```\n";
        assert_eq!(block(md), present("a: 1\nb: 2", 6));
        assert_eq!(block("## Preferences\n```YML\n```\n"), present("", 3));
        assert_eq!(
            block("##\tPreferences \n~~~yaml\nx\n~~~~\n"),
            present("x", 3)
        );
    }

    #[test]
    fn refuses_what_python_refuses() {
        for (md, reason) in [
            ("", Reason::NoSection),
            ("# Preferences\n```yaml\n```\n", Reason::NoSection),
            ("### Preferences\n", Reason::NoSection),
            ("```\n## Preferences\n```\n", Reason::NoSection),
            ("## Preferences\n", Reason::NoBlock),
            (
                "## Preferences\n\ntext\n```yaml\na: 1\n```\n",
                Reason::NoBlock,
            ),
            ("## Preferences\n ```yaml\na: 1\n```\n", Reason::NoBlock),
            ("## Preferences\n```json\na: 1\n```\n", Reason::NoBlock),
            (
                "## Preferences\n```yaml extra\na: 1\n```\n",
                Reason::NoBlock,
            ),
            ("## Preferences\n```yaml\na: 1\n``\n", Reason::NoBlock),
            ("## Preferences\n````yaml\na: 1\n```\n", Reason::NoBlock),
        ] {
            assert_eq!(block(md), Block::Absent(reason), "{md:?}");
        }
    }

    #[test]
    fn closing_fence_may_be_indented_and_longer() {
        assert_eq!(
            block("## Preferences\n```yaml\na: 1\n      ````  \n"),
            present("a: 1", 3)
        );
        assert_eq!(
            block("```text\n## Preferences\n```\n## Preferences\n```yaml\nq\n```\n"),
            present("q", 6)
        );
    }

    #[test]
    fn line_breaks_follow_splitlines() {
        let md = "## Preferences\r\n\r\n```yaml\r\na: 1\rb: 2\u{2028}c: 3\r\n```\r\n";
        assert_eq!(block(md), present("a: 1\nb: 2\nc: 3", 4));
    }
}
