//! Preflight: the refusals and the lifts that run on a diagram source before
//! anything reads it. In order: the bytes are normalised, the caps are held,
//! statements and substrings are refused, the accessibility lines and the
//! `%% link` lines are lifted, and the header is read. A refusal carries the
//! file line it stands on.

use std::sync::LazyLock;

use regex::Regex;

use super::model::{Link, Preflighted, Refusal, RefusalKind};
use super::types::{Key, Unsupported, read_header};
use crate::py::re;

/// The spellings Mermaid 12.4.1 draws as `_`: `#95;` with any leading zeros,
/// `#lowbar;` and `#UnderBar;`, with their `&` forms. The hex `#x5f;` is
/// drawn as written; it is matched too, so no spelling of `_` slips by.
static UNDERSCORE: LazyLock<Regex> =
    LazyLock::new(|| re(r"[#&]#?(?:0*95|[xX]0*5[fF]|lowbar|UnderBar);"));

const MAX_BYTES: usize = 16 * 1024;
const MAX_LINES: usize = 300;
const MAX_LINE_BYTES: usize = 2048;
const MAX_TOKENS: usize = 4096;
const MAX_NESTING: usize = 8;

/// First tokens that open a refused statement (lower case).
const REFUSED_STATEMENTS: [&str; 10] = [
    "click",
    "href",
    "call",
    "callback",
    "link",
    "links",
    "style",
    "classdef",
    "linkstyle",
    "cssclass",
];

/// A block that starts on line 1 of its file: [`preflight_at`] with that line.
///
/// # Errors
///
/// As [`preflight_at`].
pub fn preflight(source: &str) -> Result<Preflighted, Refusal> {
    preflight_at(source, 1)
}

/// The source as Mermaid is given it, or the refusal that stops it. The block's
/// first line stands on `first_line` of the record (counted from 1), and every
/// line number out of here, in a refusal, a link or the line map, is a file line.
///
/// # Errors
///
/// The refusal of the first step the source fails: a gate, a cap, or a header
/// outside `TABLE` (kind `Unsupported`).
pub fn preflight_at(source: &str, first_line: u32) -> Result<Preflighted, Refusal> {
    let offset = first_line.saturating_sub(1);
    match run(source) {
        Ok(mut preflighted) => {
            let lines = u32::try_from(preflighted.text.lines().count()).unwrap_or(u32::MAX);
            preflighted.line_map = (1..=lines).map(|k| k.saturating_add(offset)).collect();
            for link in &mut preflighted.links {
                link.line = link.line.saturating_add(offset);
            }
            Ok(preflighted)
        }
        Err(mut refusal) => {
            refusal.line = refusal.line.map(|line| line.saturating_add(offset));
            Err(refusal)
        }
    }
}

/// Every step, each line number counted in the block.
fn run(source: &str) -> Result<Preflighted, Refusal> {
    let body = source.strip_prefix('\u{feff}').unwrap_or(source);
    if let Some((line, what)) = first_offence(body) {
        return Err(refusal(RefusalKind::Gate, line, what));
    }
    // Caps count the text Mermaid is given: CRLF only ever shrinks a source.
    let text = body.replace("\r\n", "\n");
    caps(&text)?;
    let mut preflighted = lift(&text);
    let header = read_header(&preflighted.text);
    nesting(
        &text,
        header.as_ref().is_ok_and(|header| header.key == Key::Er),
    )?;
    statements(&text)?;
    header.map_err(|header| unsupported(&header))?;
    resolve_forms(&mut preflighted, None, None);
    Ok(preflighted)
}

/// Settles the caption and the takeaway: the caption is the fence
/// `title` or the container `caption`, else `accTitle`; the takeaway is the
/// fence `desc`, else `accDescr`. A blank attribute is no source.
pub fn resolve_forms(preflighted: &mut Preflighted, caption: Option<&str>, takeaway: Option<&str>) {
    let authored = |value: Option<&str>| {
        value
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    };
    preflighted.caption = authored(caption).or_else(|| preflighted.title.clone());
    preflighted.takeaway = authored(takeaway).or_else(|| preflighted.descr.clone());
}

/// The label of a line in a pill and a finding: the file line, then
/// the block's own line, given the file line the block starts on.
#[must_use]
pub fn line_label(file_line: u32, first_line: u32) -> String {
    let diagram = file_line.saturating_sub(first_line).saturating_add(1);
    format!("line {file_line} (diagram line {diagram})")
}

/// [`line_label`] of a line of the preflighted text, from its line map.
#[must_use]
pub fn locate(preflighted: &Preflighted, diagram_line: u32) -> Option<String> {
    let file_line = preflighted.file_line(diagram_line)?;
    let first_line = preflighted.file_line(1)?;
    Some(line_label(file_line, first_line))
}

/// The refusal of a header outside `TABLE`; the pill words the rest.
fn unsupported(header: &Unsupported) -> Refusal {
    let what = match (header.token.is_empty(), header.pointer) {
        (true, _) => "no diagram type header".to_owned(),
        (false, Some(pointer)) => format!("`{}` is not supported: {pointer}", header.token),
        (false, None) => format!("`{}` is not supported", header.token),
    };
    refusal(RefusalKind::Unsupported, header.line, what)
}

/// What a lifted line carried.
enum Lifted {
    Title(String),
    Descr(String),
    Link { node: String, target: String },
}

/// Each `accTitle`, `accDescr` and `%% link` line, or braced
/// `accDescr` block, is read into the model and replaced by one empty line per
/// line it spanned. The last title and description win, as in Mermaid.
fn lift(text: &str) -> Preflighted {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut kept: Vec<&str> = Vec::with_capacity(lines.len());
    let mut preflighted = Preflighted::default();
    let mut index = 0;
    while let Some(rest) = lines.get(index..).filter(|rest| !rest.is_empty()) {
        let Some((lifted, span)) = lift_at(rest) else {
            kept.extend(rest.first());
            index += 1;
            continue;
        };
        match lifted {
            Lifted::Title(value) => preflighted.title = Some(value).filter(|v| !v.is_empty()),
            Lifted::Descr(value) => preflighted.descr = Some(value).filter(|v| !v.is_empty()),
            Lifted::Link { node, target } => preflighted.links.push(Link {
                node,
                target,
                line: u32::try_from(index + 1).unwrap_or(u32::MAX),
            }),
        }
        kept.extend(std::iter::repeat_n("", span));
        index += span;
    }
    preflighted.text = kept.join("\n");
    preflighted
}

/// The lift that starts at the first of `rest`, and the lines it spans.
fn lift_at(rest: &[&str]) -> Option<(Lifted, usize)> {
    let line = rest.first()?.trim_start();
    if let Some(value) = strip_prefix_ignore_case(line, "acctitle") {
        let value = value.trim_start().strip_prefix(':')?;
        return Some((Lifted::Title(value.trim().to_owned()), 1));
    }
    if let Some(after) = strip_prefix_ignore_case(line, "accdescr") {
        let after = after.trim_start();
        if let Some(value) = after.strip_prefix(':') {
            return Some((Lifted::Descr(value.trim().to_owned()), 1));
        }
        return descr_block(after.strip_prefix('{')?, rest);
    }
    link_line(line)
}

/// `line` without `keyword` (lower case) at its start, compared without case.
fn strip_prefix_ignore_case<'a>(line: &'a str, keyword: &str) -> Option<&'a str> {
    let (head, tail) = line.split_at_checked(keyword.len())?;
    head.eq_ignore_ascii_case(keyword).then_some(tail)
}

/// A braced `accDescr` block whose first line holds `opening` after the brace.
/// It ends at the first `}`, which must end its line: an unclosed block, or text
/// after the brace, is left for Mermaid to refuse rather than lifted in part.
fn descr_block(opening: &str, rest: &[&str]) -> Option<(Lifted, usize)> {
    let mut parts: Vec<&str> = Vec::new();
    for (offset, line) in rest.iter().enumerate() {
        let piece = if offset == 0 { opening } else { line };
        let (inside, after) = piece.split_once('}').unwrap_or((piece, ""));
        parts.extend(Some(inside.trim()).filter(|inside| !inside.is_empty()));
        if piece.contains('}') {
            return after
                .trim()
                .is_empty()
                .then(|| (Lifted::Descr(parts.join("\n")), offset + 1));
        }
    }
    None
}

/// A `%% link <id> <target>` line, the node and the target as written.
fn link_line(line: &str) -> Option<(Lifted, usize)> {
    if !is_link_line(&line.to_lowercase()) {
        return None;
    }
    let rest = line.strip_prefix("%%")?.trim_start();
    // `link` is four characters in the source whenever it lowercases to `link`.
    let mut chars = rest.chars();
    chars.by_ref().take(4).for_each(drop);
    let body = chars.as_str().trim();
    let (node, target) = body
        .split_once(char::is_whitespace)
        .map_or((body, ""), |(node, target)| (node, target.trim()));
    let lifted = Lifted::Link {
        node: node.to_owned(),
        target: target.to_owned(),
    };
    Some((lifted, 1))
}

/// Holds an attribute value (`title`, `desc`, `caption`) to the byte rules of
/// the source; `line` is the file line of its element.
///
/// # Errors
///
/// A gate refusal naming the attribute and the byte.
pub fn check_attribute(name: &str, value: &str, line: u32) -> Result<(), Refusal> {
    match first_offence(value) {
        None => Ok(()),
        Some((offset, what)) => Err(refusal(
            RefusalKind::Gate,
            line.saturating_add(offset - 1),
            format!("`{name}` attribute: {what}"),
        )),
    }
}

fn refusal(kind: RefusalKind, line: u32, what: String) -> Refusal {
    Refusal {
        kind,
        line: Some(line),
        what,
    }
}

fn line_number(index: usize) -> u32 {
    u32::try_from(index + 1).unwrap_or(u32::MAX)
}

/// The line and wording of the first byte the byte rules refuse.
fn first_offence(text: &str) -> Option<(u32, String)> {
    let mut line = 1u32;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if let Some(what) = forbidden(c, chars.peek().copied()) {
            return Some((line, what));
        }
        if c == '\n' {
            line = line.saturating_add(1);
        }
    }
    None
}

/// What is wrong with `c`, followed by `next`: a CR is fine only before an LF.
fn forbidden(c: char, next: Option<char>) -> Option<String> {
    let code = u32::from(c);
    match c {
        '\0' => Some("NUL byte".to_owned()),
        '\r' if next != Some('\n') => Some("lone carriage return (CR)".to_owned()),
        '\u{feff}' => Some("byte-order mark past the start".to_owned()),
        '\u{2028}' | '\u{2029}' => Some(format!("line separator U+{code:04X}")),
        '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => {
            Some(format!("bidi control U+{code:04X}"))
        }
        // C0 and C1 only: DEL (U+007F) is in neither range.
        '\t' | '\n' | '\r' | '\u{7f}' => None,
        c if c.is_control() => Some(format!("control character U+{code:04X}")),
        _ => None,
    }
}

/// The refusals on the raw text, before anything is lifted: front matter, then
/// per line the refused substrings and the refused statements. Work is linear:
/// the caps have already bounded every line.
fn statements(text: &str) -> Result<(), Refusal> {
    let gate = |index: usize, what: &str| {
        Err(refusal(
            RefusalKind::Gate,
            line_number(index),
            what.to_owned(),
        ))
    };
    if let Some((index, _)) = text
        .lines()
        .enumerate()
        .find(|(_, line)| !line.trim().is_empty())
        .filter(|(_, line)| line.trim_start().starts_with("---"))
    {
        return gate(index, "front matter (a leading `---` block)");
    }
    // The header is read as the lift leaves it, so an `accTitle` or `accDescr`
    // line cannot hide a flowchart's header from the `class` check. Class
    // diagrams keep `class`, because they declare classes with it.
    let class_refused = read_header(&lift(text).text)
        .is_ok_and(|header| matches!(header.key, Key::Flowchart | Key::State));
    for (index, line) in text.lines().enumerate() {
        let lower = line.to_lowercase();
        let comment = lower.trim_start().starts_with("%%");
        if let Some(what) = substring_offence(&lower, is_link_line(&lower)) {
            return gate(index, what);
        }
        // An id starting `__` is a gate; refusing every `__` in the source,
        // entity spellings decoded, leaves no spelling of one for the reader
        // to miss.
        let entities = line.contains(';') && UNDERSCORE.replace_all(line, "_").contains("__");
        if line.contains("__") || entities {
            return gate(
                index,
                "two underscores in a row (`__`) are not allowed in a diagram",
            );
        }
        if comment {
            continue;
        }
        for word in lower.split(';').filter_map(|s| s.split_whitespace().next()) {
            if REFUSED_STATEMENTS.contains(&word) || (class_refused && word == "class") {
                return gate(index, &format!("`{word}` statement"));
            }
        }
    }
    Ok(())
}

/// The refused substring in a lower-cased line; `javascript:` is left to the
/// link checks on a `%% link` line.
fn substring_offence(lower: &str, link_line: bool) -> Option<&'static str> {
    if lower.contains("%%{") {
        Some("`%%{` directive")
    } else if lower.contains("@{") {
        Some("`@{` shape syntax")
    } else if lower.contains("$$") {
        Some("`$$` delimiter")
    } else if !link_line && lower.contains("javascript:") {
        Some("`javascript:` URL")
    } else {
        None
    }
}

/// A `%% link <id> <target>` line, lower-cased.
fn is_link_line(lower: &str) -> bool {
    lower
        .trim_start()
        .strip_prefix("%%")
        .and_then(|rest| rest.trim_start().strip_prefix("link"))
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace))
}

/// The caps in a fixed order; the refusal stands on the line where the cap is
/// crossed.
fn caps(text: &str) -> Result<(), Refusal> {
    let size = |line: u32, what: String| Err(refusal(RefusalKind::Size, line, what));
    if text.len() > MAX_BYTES {
        let before = text.as_bytes().get(..MAX_BYTES).unwrap_or_default();
        // The segments before the cap byte: one more than its newlines.
        let segments = before.split(|byte| *byte == b'\n').count();
        return size(
            line_number(segments - 1),
            format!("more than {MAX_BYTES} bytes"),
        );
    }
    if text.lines().count() > MAX_LINES {
        return size(
            line_number(MAX_LINES),
            format!("more than {MAX_LINES} lines"),
        );
    }
    if let Some(index) = text.lines().position(|line| line.len() > MAX_LINE_BYTES) {
        return size(
            line_number(index),
            format!("a line of more than {MAX_LINE_BYTES} bytes"),
        );
    }
    let mut tokens = 0usize;
    for (index, line) in text.lines().enumerate() {
        tokens += line
            .split(|c: char| !c.is_alphanumeric())
            .filter(|run| !run.is_empty())
            .count();
        if tokens > MAX_TOKENS {
            return size(line_number(index), format!("more than {MAX_TOKENS} tokens"));
        }
    }
    Ok(())
}

/// An ER relationship: entity, a cardinality marker pair around `--` or
/// `..`, entity; an entity may carry an alias, `A["Alias"]`. Group 1 is the
/// left marker and group 3 the right one.
static ER_RELATION: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r#"^\s*(?:[\w-]+|"[^"]*")(?:\["[^"]*"\])?\s+(\|\||\|o|\}o|\}\|)(--|\.\.)(\|\||o\||o\{|\|\{)\s+(?:[\w-]+|"[^"]*")(?:\["[^"]*"\])?"#,
    )
});

/// The bracket nesting cap, counted across lines: Mermaid shapes and quoted
/// labels can span lines. `er` tells the source is an ER diagram.
fn nesting(text: &str, er: bool) -> Result<(), Refusal> {
    let mut depth = 0usize;
    for (index, line) in text.lines().enumerate() {
        // An ER relationship's cardinality braces (`||--o{`, `}o--o{`) pair with
        // no closer, so counting them refuses a diagram of nine relations; only
        // the braces of a line shaped as a relationship are spared.
        let mut spared = Vec::new();
        if let Some(found) = er.then(|| ER_RELATION.captures(line)).flatten() {
            if let Some(left) = found.get(1).filter(|m| m.as_str().starts_with('}')) {
                spared.push(left.start());
            }
            if let Some(right) = found.get(3).filter(|m| m.as_str().ends_with('{')) {
                spared.push(right.end() - 1);
            }
        }
        for (at, c) in line.char_indices() {
            if spared.contains(&at) {
                continue;
            }
            match c {
                '[' | '(' | '{' => depth += 1,
                ']' | ')' | '}' => depth = depth.saturating_sub(1),
                _ => {}
            }
            if depth > MAX_NESTING {
                return Err(refusal(
                    RefusalKind::Size,
                    line_number(index),
                    format!("bracket nesting deeper than {MAX_NESTING}"),
                ));
            }
        }
    }
    Ok(())
}
