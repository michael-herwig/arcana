//! The ER reader: `erDiagram`. A line reads as Mermaid's ER lexer reads it:
//! no `;` separator, keywords in any case, cardinality words and symbols
//! tried in the lexer's order. A statement is parsed whole before any of it
//! enters the outline, an entity block with all its lines, so one it
//! cannot read leaves nothing behind.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use regex::Regex;

use super::boxes::{Boxes, Link};
use super::{Statement, keyword, unquote, unread};
use crate::console::diagram::model::{Head, LineStyle, MemberKind, NodeKind, Outline};
use crate::console::diagram::types::Key;
use crate::py::re;

/// A line naming a direction anywhere is that direction and nothing else,
/// as Mermaid's lexer reads it.
static DIRECTION: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)direction\s+(?:tb|bt|rl|lr)"));

/// The cardinalities in the order Mermaid's lexer tries them, each with
/// whether a word boundary must follow. The digit rules fall between the
/// words and the last four symbols, and no symbol starts with a digit.
const CARDS: [(&str, Head, bool); 20] = [
    ("one or zero", Head::ZeroOrOne, true),
    ("one or more", Head::OneOrMore, true),
    ("one or many", Head::OneOrMore, true),
    ("1+", Head::OneOrMore, false),
    ("|o", Head::ZeroOrOne, true),
    ("zero or one", Head::ZeroOrOne, true),
    ("zero or more", Head::ZeroOrMore, true),
    ("zero or many", Head::ZeroOrMore, true),
    ("0+", Head::ZeroOrMore, false),
    ("}o", Head::ZeroOrMore, true),
    ("many(0)", Head::ZeroOrMore, false),
    ("many(1)", Head::OneOrMore, false),
    ("many", Head::ZeroOrMore, true),
    ("}|", Head::OneOrMore, false),
    ("one", Head::ExactlyOne, true),
    ("only one", Head::ExactlyOne, true),
    ("||", Head::ExactlyOne, false),
    ("o|", Head::ZeroOrOne, false),
    ("o{", Head::ZeroOrMore, false),
    ("|{", Head::OneOrMore, false),
];

/// The relationship lines in the lexer's order: `--` and `to` identify,
/// the rest do not.
const LINES: [(&str, LineStyle, bool); 6] = [
    ("..", LineStyle::Dotted, false),
    ("--", LineStyle::Solid, false),
    ("to", LineStyle::Solid, true),
    ("optionally to", LineStyle::Dotted, true),
    (".-", LineStyle::Dotted, false),
    ("-.", LineStyle::Dotted, false),
];

/// A token outside an entity block.
#[derive(Clone, Copy)]
enum Tok<'a> {
    /// A name, unquoted, or quoted without its quotes.
    Name(&'a str),
    /// A quoted text no name may be: a role only.
    Quoted(&'a str),
    Card(Head),
    Line(LineStyle),
    Colon,
    /// `[`, before an alias.
    Sqs,
    /// `]`, after an alias.
    Sqe,
    /// `{`, which opens a block.
    Brace,
    Other,
}

/// A token inside an entity block, with where it stands.
#[derive(Clone, Copy)]
struct Placed<'a> {
    tok: Btok<'a>,
    line: u32,
    /// The text the token was read from, and its span in it.
    text: &'a str,
    start: usize,
    end: usize,
}

/// A token inside an entity block; a word is a type or a name.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Btok<'a> {
    Word,
    Key(&'a str),
    Comment,
    Comma,
    Question,
    Close,
    Other,
}

/// One statement of a line.
enum Line<'a> {
    /// Read, and adds nothing: a direction.
    Nothing,
    /// An entity, perhaps with an alias; `block` is the text after its `{`.
    Entity {
        name: &'a str,
        alias: Option<&'a str>,
        block: Option<&'a str>,
    },
    Relationship(Link<'a>),
    /// `subgraph id`, `subgraph "title"` or `subgraph id [title]`.
    Subgraph {
        id: &'a str,
        title: &'a str,
    },
    /// The `end` that closes the innermost subgraph.
    End,
}

/// An entity block whose `}` is still to come.
struct Block<'a> {
    name: &'a str,
    alias: Option<&'a str>,
    toks: Vec<Placed<'a>>,
    lines: Vec<Statement<'a>>,
}

struct Reader<'a> {
    boxes: Boxes,
    /// Entities whose label an alias set; a later one does not replace it.
    aliased: BTreeSet<String>,
    block: Option<Block<'a>>,
}

/// Reads the statements after the header, one line each.
pub(super) fn read<'a>(statements: impl Iterator<Item = Statement<'a>>) -> Outline {
    let mut reader = Reader {
        boxes: Boxes::new(Key::Er, NodeKind::Entity),
        aliased: BTreeSet::new(),
        block: None,
    };
    for statement in statements {
        if let Some(open) = reader.block.as_mut() {
            open.lines.push(statement);
            let closed = block_tokens(statement.text, statement.line, &mut open.toks);
            reader.step(closed);
            continue;
        }
        match parse(statement.text, reader.boxes.depth()) {
            Some(Line::Entity {
                name,
                alias,
                block: Some(rest),
            }) => {
                let mut toks = Vec::new();
                let closed = block_tokens(rest, statement.line, &mut toks);
                let lines = vec![statement];
                reader.block = Some(Block {
                    name,
                    alias,
                    toks,
                    lines,
                });
                reader.step(closed);
            }
            Some(line) => reader.commit(line, statement.line),
            None => unread(&mut reader.boxes.outline, statement),
        }
    }
    reader.fail();
    reader.boxes.outline
}

impl Reader<'_> {
    /// Goes on after a line of the open block: closes it when `closed` says
    /// its `}` came, fails it when the line cannot be read.
    fn step(&mut self, closed: Option<bool>) {
        match closed {
            Some(false) => {}
            Some(true) => {
                let Some(block) = self.block.take() else {
                    return;
                };
                let Some(rows) = attributes(&block.toks) else {
                    return self.unread_lines(block.lines);
                };
                let line = block.lines.first().map_or(0, |s| s.line);
                self.entity(block.name, block.alias, line);
                for (line, text, keys) in rows {
                    self.boxes
                        .member(block.name, MemberKind::Attribute, &text, keys, line);
                }
            }
            None => self.fail(),
        }
    }

    /// Keeps every line of the open block as unread.
    fn fail(&mut self) {
        if let Some(block) = self.block.take() {
            self.unread_lines(block.lines);
        }
    }

    fn unread_lines(&mut self, lines: Vec<Statement<'_>>) {
        for statement in lines {
            unread(&mut self.boxes.outline, statement);
        }
    }

    fn commit(&mut self, parsed: Line<'_>, at: u32) {
        match parsed {
            Line::Nothing => {}
            Line::Entity { name, alias, .. } => self.entity(name, alias, at),
            Line::Relationship(link) => {
                self.boxes.node(link.from, at);
                self.boxes.node(link.to, at);
                self.boxes.edge(&link, at);
            }
            Line::Subgraph { id, title } => self.boxes.open(id, title, at),
            Line::End => {
                self.boxes.close();
            }
        }
    }

    /// Adds `name` when new; its first alias is its label, as in Mermaid's
    /// model.
    fn entity(&mut self, name: &str, alias: Option<&str>, line: u32) {
        if !self.boxes.node(name, line) {
            return;
        }
        if let Some(alias) = alias.filter(|alias| !alias.is_empty())
            && self.aliased.insert(name.to_owned())
        {
            self.boxes.label(name, alias);
        }
    }
}

/// The statement of a line `depth` subgraphs deep; none when Mermaid's
/// lexer or parser would stop on it, or when it is styling.
fn parse(text: &str, depth: usize) -> Option<Line<'_>> {
    if DIRECTION.is_match(text) {
        return Some(Line::Nothing);
    }
    if let Some(rest) = keyword(text, "subgraph") {
        return subgraph(rest);
    }
    if keyword(text, "end").is_some_and(str::is_empty) {
        return (depth > 0).then_some(Line::End);
    }
    if ["style", "classDef", "class"]
        .iter()
        .any(|word| keyword(text, word).is_some())
    {
        return None;
    }
    let (toks, block) = tokens(text)?;
    match (toks.as_slice(), block) {
        (&[Tok::Name(name)], _) => Some(Line::Entity {
            name,
            alias: None,
            block,
        }),
        (&[Tok::Name(name), Tok::Sqs, Tok::Name(alias), Tok::Sqe], _) => Some(Line::Entity {
            name,
            alias: Some(alias),
            block,
        }),
        (
            &[
                Tok::Name(from),
                Tok::Card(tail),
                Tok::Line(style),
                Tok::Card(head),
                Tok::Name(to),
                Tok::Colon,
                Tok::Name(role) | Tok::Quoted(role),
            ],
            None,
        ) => Some(Line::Relationship(Link {
            from,
            to,
            label: Some(role),
            style,
            tail,
            head,
            from_count: None,
            to_count: None,
        })),
        _ => None,
    }
}

/// What follows `subgraph`: an id, perhaps quoted, and a title in brackets.
fn subgraph(text: &str) -> Option<Line<'_>> {
    let (id, title) = match text.strip_suffix(']').and_then(|rest| rest.split_once('[')) {
        Some((id, title)) => (unquote(id), title.trim()),
        None => (unquote(text), unquote(text)),
    };
    (!id.is_empty()).then_some(Line::Subgraph { id, title })
}

/// Whether no ASCII word character starts `text`: a regex `\b` after a
/// word ending.
fn bounded(text: &str) -> bool {
    !text.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
}

/// `text` after `pattern`, matched without regard to case.
fn strip_ci<'a>(text: &'a str, pattern: &str) -> Option<&'a str> {
    let head = text.get(..pattern.len())?;
    head.eq_ignore_ascii_case(pattern)
        .then(|| text.get(pattern.len()..))
        .flatten()
}

/// The tokens of a line up to a `{`, and the text after the `{`. None on a
/// quote that never closes.
fn tokens(text: &str) -> Option<(Vec<Tok<'_>>, Option<&str>)> {
    let mut toks = Vec::new();
    let mut rest = text.trim_start();
    while !rest.is_empty() {
        let (tok, len) = token(rest)?;
        let next = rest.get(len..)?;
        if matches!(tok, Tok::Brace) {
            return Some((toks, Some(next)));
        }
        toks.push(tok);
        rest = next.trim_start();
    }
    Some((toks, None))
}

/// The token `text` starts with and its byte length.
fn token(text: &str) -> Option<(Tok<'_>, usize)> {
    if let Some(quoted) = text.strip_prefix('"') {
        let (inner, _) = quoted.split_once('"')?;
        let len = inner.len() + 2;
        let name = !inner.is_empty() && !inner.contains(['%', '\\', '\u{b}', '\u{8}']);
        let tok = if name {
            Tok::Name(inner)
        } else {
            Tok::Quoted(inner)
        };
        return Some((tok, len));
    }
    let single = match text.chars().next()? {
        ':' if text.starts_with(":::") => Some((Tok::Other, 3)),
        ':' => Some((Tok::Colon, 1)),
        '[' => Some((Tok::Sqs, 1)),
        ']' => Some((Tok::Sqe, 1)),
        '{' => Some((Tok::Brace, 1)),
        _ => None,
    };
    if single.is_some() {
        return single;
    }
    for (pattern, head, edge) in CARDS {
        if let Some(rest) = strip_ci(text, pattern)
            && (!edge || bounded(rest))
        {
            return Some((Tok::Card(head), pattern.len()));
        }
    }
    if let Some(tok) = number(text) {
        return Some(tok);
    }
    if text.starts_with(['u', 'U'])
        && text
            .get(1..)
            .is_some_and(|rest| rest.starts_with(['.', '-', '|']))
    {
        // A parent cardinality, which no `Head` names.
        return Some((Tok::Other, 1));
    }
    for (pattern, style, edge) in LINES {
        if let Some(rest) = strip_ci(text, pattern)
            && (!edge || bounded(rest))
        {
            return Some((Tok::Line(style), pattern.len()));
        }
    }
    let len = text
        .find(|c: char| {
            c.is_ascii() && !(c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '*' | '.'))
        })
        .unwrap_or(text.len());
    if len == 0 {
        let len = text.chars().next().map_or(1, char::len_utf8);
        return Some((Tok::Other, len));
    }
    Some((Tok::Name(text.get(..len)?), len))
}

/// A token starting with a digit: a decimal name, `1` as a cardinality
/// where a name, a digit or a line follows, else a run of digits as a name.
fn number(text: &str) -> Option<(Tok<'_>, usize)> {
    let digits = text.len() - text.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if digits == 0 {
        return None;
    }
    let rest = text.get(digits..)?;
    if let Some(fraction) = rest.strip_prefix('.') {
        let more = fraction.len()
            - fraction
                .trim_start_matches(|c: char| c.is_ascii_digit())
                .len();
        if more > 0 {
            let len = digits + 1 + more;
            return Some((Tok::Name(text.get(..len)?), len));
        }
    }
    if let Some(after) = text.strip_prefix('1') {
        let spaced = after.trim_start();
        let gap = spaced.len() < after.len();
        let word = spaced
            .starts_with(|c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '"' | '\''));
        let line = ["--", "..", ".-", "-."]
            .iter()
            .any(|line| after.starts_with(line));
        if (gap && word) || line {
            return Some((Tok::Card(Head::ExactlyOne), 1));
        }
    }
    Some((Tok::Name(text.get(..digits)?), digits))
}

/// Appends the block tokens of `text`, a line or what follows a `{` on it:
/// `Some(true)` when the block's `}` came, `Some(false)` when it goes on,
/// none when anything follows the `}` or a backtick never closes.
fn block_tokens<'a>(text: &'a str, line: u32, toks: &mut Vec<Placed<'a>>) -> Option<bool> {
    let mut at = 0;
    while let Some(rest) = text.get(at..) {
        let trimmed = rest.trim_start();
        at += rest.len() - trimmed.len();
        if trimmed.is_empty() {
            return Some(false);
        }
        let (tok, start, end) = block_token(text, at)?;
        toks.push(Placed {
            tok,
            line,
            text,
            start,
            end,
        });
        at = end;
        if tok == Btok::Close {
            return text
                .get(at..)
                .is_some_and(|rest| rest.trim().is_empty())
                .then_some(true);
        }
    }
    Some(false)
}

/// The block token at byte `at` of `text`, in the order Mermaid's block
/// lexer tries them, with its span.
fn block_token(text: &str, at: usize) -> Option<(Btok<'_>, usize, usize)> {
    let rest = text.get(at..)?;
    let word_char = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let before = text.get(..at).and_then(|head| head.chars().next_back());
    let key = ["PK", "FK", "UK"]
        .iter()
        .find(|key| strip_ci(rest, key).is_some_and(bounded));
    if let Some(key) = key
        && !before.is_some_and(word_char)
    {
        let end = at + key.len();
        return Some((Btok::Key(text.get(at..end)?), at, end));
    }
    let run = rest.find(char::is_whitespace).unwrap_or(rest.len());
    if let Some(tilde) = rest.get(..run).and_then(|run| run.find('~')) {
        // A generic type runs to the last `~` of the line and the word after it.
        let last = rest.rfind('~').filter(|&last| last > tilde);
        if let Some(last) = last {
            let tail = rest.get(last..)?;
            let end = at + last + tail.find(char::is_whitespace).unwrap_or(tail.len());
            return Some((Btok::Word, at, end));
        }
    }
    let first = rest.chars().next()?;
    let wide = |c: char| c >= '\u{c0}';
    if first.is_ascii_alphabetic() || matches!(first, '*' | '_') || wide(first) {
        let len = rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || wide(c) || "-_[]().,*".contains(c)))
            .unwrap_or(rest.len());
        return Some((Btok::Word, at, at + len));
    }
    if let Some(quoted) = rest.strip_prefix('`') {
        let (inner, _) = quoted.split_once('`')?;
        return Some((Btok::Word, at, at + inner.len() + 2));
    }
    if let Some(quoted) = rest.strip_prefix('"')
        && let Some((inner, _)) = quoted.split_once('"')
    {
        return Some((Btok::Comment, at, at + inner.len() + 2));
    }
    let tok = match first {
        '}' => Btok::Close,
        ',' => Btok::Comma,
        '?' => Btok::Question,
        _ => Btok::Other,
    };
    Some((tok, at, at + first.len_utf8()))
}

/// The attributes of a block's tokens, each with its line, its text as
/// written and its keys; none when one cannot be read.
fn attributes(toks: &[Placed<'_>]) -> Option<Vec<(u32, String, Vec<String>)>> {
    let mut rows = Vec::new();
    let mut at = 0;
    let tok = |at: usize| toks.get(at).map(|placed| placed.tok);
    loop {
        match tok(at)? {
            Btok::Close => return Some(rows),
            Btok::Word => {}
            _ => return None,
        }
        let first = at;
        at += 1;
        if tok(at) == Some(Btok::Question) {
            at += 1;
        }
        (tok(at)? == Btok::Word).then_some(())?;
        at += 1;
        let mut keys = Vec::new();
        while let Some(Btok::Key(key)) = tok(at) {
            keys.push(key.to_owned());
            at += 1;
            if tok(at) != Some(Btok::Comma) {
                break;
            }
            at += 1;
            matches!(tok(at), Some(Btok::Key(_))).then_some(())?;
        }
        if tok(at) == Some(Btok::Comment) {
            at += 1;
        }
        let span = toks.get(first..at)?;
        rows.push((span.first()?.line, row_text(span)?, keys));
    }
}

/// An attribute's tokens as written: the source between them when they
/// stand in one text, else each token's text joined by spaces.
fn row_text(span: &[Placed<'_>]) -> Option<String> {
    let (first, last) = (span.first()?, span.last()?);
    if std::ptr::eq(first.text, last.text) {
        return first.text.get(first.start..last.end).map(str::to_owned);
    }
    let words: Option<Vec<&str>> = span
        .iter()
        .map(|placed| placed.text.get(placed.start..placed.end))
        .collect();
    Some(words?.join(" "))
}
