//! `mermaid`: a tokenizer of Mermaid source for the diagram source view. It
//! colours; it never parses, and it reads one line at a time. Its only
//! dependency is `std`, so `tests/console_t11_tokenizer.rs` compiles this file
//! on its own while the source view is not wired into the code block path.

/// Words that open a diagram, and `direction`; a direction word may follow.
const HEADERS: [&str; 9] = [
    "flowchart",
    "graph",
    "sequenceDiagram",
    "classDiagram",
    "classDiagram-v2",
    "stateDiagram",
    "stateDiagram-v2",
    "erDiagram",
    "direction",
];
const DIRECTIONS: [&str; 5] = ["TB", "TD", "BT", "RL", "LR"];
const KEYWORDS: [&str; 16] = [
    "subgraph",
    "end",
    "participant",
    "actor",
    "alt",
    "else",
    "opt",
    "loop",
    "par",
    "state",
    "class",
    "note",
    "Note",
    "autonumber",
    "accTitle",
    "accDescr",
];
/// Links and arrows; the longest match at a position wins. A marker that
/// ends in a letter must not run into a longer word (`--o`, not `--other`).
const ARROWS: [&str; 29] = [
    "-->", "---", "-.->", "-.-", "==>", "===", "<-->", "~~~", "--x", "--o", "->>", "-->>", "->",
    "-x", "--)", "-)", "<<->>", "<<-->>", "<|--", "--|>", "<|..", "..|>", "*--", "--*", "..>",
    "<..", "<--", "--", "..",
];

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// The longest arrow at the start of `rest`, in bytes.
fn arrow(rest: &str) -> Option<usize> {
    ARROWS
        .iter()
        .filter(|a| {
            let letter_end = a.ends_with(|c: char| c.is_ascii_alphabetic());
            rest.starts_with(**a)
                && !(letter_end
                    && rest
                        .get(a.len()..)
                        .is_some_and(|tail| tail.starts_with(is_word)))
        })
        .map(|a| a.len())
        .max()
}

/// An entity-relationship link such as `||--o{`: a cardinality marker, a line, a marker.
fn er_link(rest: &str) -> Option<usize> {
    let left = matches!(rest.get(..2)?, "||" | "|o" | "}o" | "}|");
    let line = matches!(rest.get(2..4)?, "--" | "..");
    let right = matches!(rest.get(4..6)?, "||" | "o|" | "o{" | "|{");
    (left && line && right).then_some(6)
}

/// The bracket label at the start of `rest`: through the bracket that closes
/// it, quotes aware, or to the end of the line when it never closes.
fn label(rest: &str) -> usize {
    let (mut depth, mut quoted) = (0_usize, false);
    for (at, c) in rest.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '[' | '(' | '{' if !quoted => depth += 1,
            ']' | ')' | '}' if !quoted => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return at + 1;
                }
            }
            _ => {}
        }
    }
    rest.len()
}

/// The span from the opening delimiter `rest` starts with to the next `delim`, or the line end.
fn quoted(rest: &str, delim: char) -> usize {
    rest.get(1..)
        .and_then(|tail| tail.find(delim))
        .map_or(rest.len(), |at| at + 2)
}

/// The token at the start of `rest` as `(class, bytes)`; an empty class is plain text
/// that must not be split. `header` is set after a header keyword, `edge` right after an arrow.
fn token(rest: &str, header: bool, edge: bool) -> Option<(&'static str, usize)> {
    let first = rest.chars().next()?;
    if rest.starts_with("%%") {
        return Some(("comment", rest.len()));
    }
    if first == '"' {
        return Some(("string", quoted(rest, '"')));
    }
    if matches!(first, '[' | '(' | '{') {
        return Some(("string", label(rest)));
    }
    if let Some(len) = er_link(rest).or_else(|| arrow(rest)) {
        return Some(("punct", len));
    }
    if edge && first == '|' {
        return Some(("string", quoted(rest, '|')));
    }
    if let Some(tail) = rest.strip_prefix(":::") {
        let len = 3 + tail.find(|c| !is_word(c)).unwrap_or(tail.len());
        let name = rest.get(3..len);
        return Some((
            if matches!(name, Some("human" | "agent")) {
                "type"
            } else {
                ""
            },
            len,
        ));
    }
    if !(first.is_ascii_alphabetic() || first == '_' || first.is_ascii_digit()) {
        return None;
    }
    let mut len = rest.find(|c| !is_word(c)).unwrap_or(rest.len());
    if matches!(rest.get(..len), Some("stateDiagram" | "classDiagram"))
        && rest.get(len..).is_some_and(|tail| tail.starts_with("-v2"))
    {
        len += 3;
    }
    let word = rest.get(..len)?;
    let class = if first.is_ascii_digit() {
        ""
    } else if HEADERS.contains(&word)
        || KEYWORDS.contains(&word)
        || (header && DIRECTIONS.contains(&word))
    {
        "keyword"
    } else {
        "variable"
    };
    Some((class, len))
}

/// The tokens of one line as `(class, text)`: the `t-` class without its
/// prefix, empty for plain text. The texts join to `line`.
// shortcut: one line at a time, so a multi-line `accDescr { }` body is read as ordinary lines.
pub(crate) fn tokens(line: &str) -> Vec<(&'static str, &str)> {
    let mut out = Vec::new();
    let (mut at, mut plain, mut arrow_end) = (0, 0, usize::MAX);
    let (mut header, mut colon) = (false, false);
    while let Some(first) = line.get(at..).and_then(|rest| rest.chars().next()) {
        let rest = line.get(at..).unwrap_or_default();
        // Text after a lone colon is a label or a message: plain, but for a comment.
        colon |= first == ':' && !rest.starts_with(":::");
        let found = if colon && !rest.starts_with("%%") {
            None
        } else {
            token(rest, header, at == arrow_end)
        };
        let (class, len) = found.unwrap_or(("", first.len_utf8()));
        let text = rest.get(..len).unwrap_or(rest);
        if class == "punct" {
            arrow_end = at + len;
        }
        if class == "keyword" {
            header = HEADERS.contains(&text);
        } else if !(class.is_empty() && first.is_whitespace()) {
            header = false;
        }
        if !class.is_empty() {
            if let Some(before) = line.get(plain..at).filter(|t| !t.is_empty()) {
                out.push(("", before));
            }
            out.push((class, text));
            plain = at + len;
        }
        at += len;
    }
    if let Some(rest) = line.get(plain..).filter(|t| !t.is_empty()) {
        out.push(("", rest));
    }
    out
}
