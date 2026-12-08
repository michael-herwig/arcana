//! The sequence reader: participants, messages, notes and frames, counted
//! as Mermaid's model counts them. Keywords are case-insensitive, as in
//! Mermaid's lexer. A statement is parsed whole before any of it enters the
//! outline.

use std::collections::BTreeMap;

use super::{Statement, keyword, ordinal, unread, within};
use crate::console::diagram::model::{
    Frame, FrameKind, Head, LineStyle, Message, NoteSide, Outline, Participant,
};
use crate::console::diagram::types::{CAPS, Key};

/// The arrows: text, line, head. Longer forms come first, so `-->>` is tried
/// before `-->` and `->`.
const ARROWS: [(&str, LineStyle, Head); 10] = [
    ("<<-->>", LineStyle::Dotted, Head::Arrow),
    ("<<->>", LineStyle::Solid, Head::Arrow),
    ("-->>", LineStyle::Dotted, Head::Arrow),
    ("->>", LineStyle::Solid, Head::Arrow),
    ("--x", LineStyle::Dotted, Head::Cross),
    ("--)", LineStyle::Dotted, Head::Open),
    ("-->", LineStyle::Dotted, Head::None),
    ("-x", LineStyle::Solid, Head::Cross),
    ("-)", LineStyle::Solid, Head::Open),
    ("->", LineStyle::Solid, Head::None),
];

/// The frames the outline has a kind for, by their opening word.
const FRAMES: [(&str, FrameKind); 7] = [
    ("loop", FrameKind::Loop),
    ("opt", FrameKind::Opt),
    ("alt", FrameKind::Alt),
    ("par", FrameKind::Par),
    ("par_over", FrameKind::Par),
    ("critical", FrameKind::Critical),
    ("break", FrameKind::Break),
];

/// Blocks closed by `end` that `FrameKind` has no kind for: their opening
/// line is unread, yet each is tracked so its `end` closes it and not the
/// frame around it.
const KINDLESS: [&str; 2] = ["rect", "box"];

/// A message or note as one statement writes it.
struct Said<'a> {
    from: &'a str,
    to: &'a str,
    text: &'a str,
    style: LineStyle,
    head: Head,
    note: Option<NoteSide>,
}

/// An open frame or kindless block.
struct Open {
    /// The kind of its opening word; none for a kindless block.
    opener: Option<FrameKind>,
    /// Its current branch's entry in `Outline::frames`, unless kindless or
    /// past the bound.
    slot: Option<usize>,
    /// The messages before its current branch.
    start: usize,
}

#[derive(Default)]
struct Reader {
    outline: Outline,
    /// Participant id to its entry in `Outline::participants`.
    index: BTreeMap<String, usize>,
    open: Vec<Open>,
}

/// Reads the statements after the header.
pub(super) fn read<'a>(statements: impl Iterator<Item = Statement<'a>>) -> Outline {
    let mut reader = Reader::default();
    reader.outline.family = Key::Sequence;
    for statement in statements {
        if !reader.statement(statement) {
            unread(&mut reader.outline, statement);
        }
    }
    while let Some(open) = reader.open.pop() {
        reader.finish(&open);
    }
    reader.outline
}

impl Reader {
    /// Reads one statement; false when it is not one the reader knows.
    fn statement(&mut self, statement: Statement<'_>) -> bool {
        let (text, line) = (statement.text, statement.line);
        if let Some(rest) = keyword(text, "create") {
            return self.declare(rest, line);
        }
        if let Some(rest) = keyword(text, "note") {
            let Some(said) = note(rest) else {
                return false;
            };
            self.say(&said, line);
            return true;
        }
        if let Some(read) = self.frame(text, line) {
            return read;
        }
        if let Some(read) = plain(text) {
            return read;
        }
        if keyword(text, "participant").is_some() || keyword(text, "actor").is_some() {
            return self.declare(text, line);
        }
        let Some(said) = message(text) else {
            return false;
        };
        self.say(&said, line);
        true
    }

    /// `participant` or `actor`, an id and an optional `as` alias.
    fn declare(&mut self, text: &str, line: u32) -> bool {
        let (actor, rest) = match (keyword(text, "participant"), keyword(text, "actor")) {
            (Some(rest), _) => (false, rest),
            (None, Some(rest)) => (true, rest),
            (None, None) => return false,
        };
        let Some((id, alias)) = participant_names(rest) else {
            return false;
        };
        self.participant(id, alias, actor, line);
        true
    }

    /// Adds `id` at its first mention, with the alias and kind a declaration
    /// gives. A later declaration with an alias renames it and sets its kind,
    /// as Mermaid's `addActor` does; one without leaves it as it is.
    fn participant(&mut self, id: &str, alias: Option<&str>, actor: bool, line: u32) {
        let parts = &mut self.outline.participants;
        if let Some(part) = self.index.get(id).and_then(|&slot| parts.get_mut(slot)) {
            if let Some(alias) = alias {
                alias.clone_into(&mut part.label);
                part.actor = actor;
            }
            return;
        }
        if !within(parts.len(), CAPS.participants) {
            return;
        }
        parts.push(Participant {
            ordinal: ordinal(parts.len()),
            id: id.to_owned(),
            label: alias.unwrap_or(id).to_owned(),
            actor,
            line,
        });
        self.index.insert(id.to_owned(), parts.len() - 1);
    }

    /// Adds a message or note with the participants it names, sender first.
    fn say(&mut self, said: &Said<'_>, line: u32) {
        self.participant(said.from, None, false, line);
        self.participant(said.to, None, false, line);
        let messages = &mut self.outline.messages;
        if within(messages.len(), CAPS.messages) {
            messages.push(Message {
                ordinal: ordinal(messages.len()),
                from: said.from.to_owned(),
                to: said.to.to_owned(),
                text: said.text.to_owned(),
                style: said.style,
                head: said.head,
                note: said.note,
                line,
            });
        }
    }

    /// Reads a frame's opening, branch or `end` line; none when `text` is
    /// not one.
    fn frame(&mut self, text: &str, line: u32) -> Option<bool> {
        if let Some((rest, kind)) = FRAMES
            .iter()
            .find_map(|&(word, kind)| keyword(text, word).map(|rest| (rest, kind)))
        {
            let slot = self.push_frame(kind, rest, line);
            let start = self.outline.messages.len();
            self.open.push(Open {
                opener: Some(kind),
                slot,
                start,
            });
            return Some(true);
        }
        if let Some(rest) = keyword(text, "else") {
            return Some(self.branch(FrameKind::Alt, FrameKind::Else, rest, line));
        }
        if let Some(rest) = keyword(text, "and") {
            return Some(self.branch(FrameKind::Par, FrameKind::And, rest, line));
        }
        if KINDLESS.iter().any(|word| keyword(text, word).is_some()) {
            let start = self.outline.messages.len();
            self.open.push(Open {
                opener: None,
                slot: None,
                start,
            });
            return Some(false);
        }
        if let Some(rest) = keyword(text, "option") {
            return Some(self.branch(FrameKind::Critical, FrameKind::Option, rest, line));
        }
        if text.eq_ignore_ascii_case("end") {
            let Some(open) = self.open.pop() else {
                return Some(false);
            };
            self.finish(&open);
            return Some(true);
        }
        None
    }

    /// Opens the next branch of the innermost frame, which `opener` must
    /// have opened.
    fn branch(&mut self, opener: FrameKind, kind: FrameKind, rest: &str, line: u32) -> bool {
        if self
            .open
            .last()
            .is_none_or(|open| open.opener != Some(opener))
        {
            return false;
        }
        if let Some(open) = self.open.pop() {
            self.finish(&open);
        }
        let slot = self.push_frame(kind, rest, line);
        let start = self.outline.messages.len();
        self.open.push(Open {
            opener: Some(opener),
            slot,
            start,
        });
        true
    }

    /// A frame entry at the depth of one opened inside every open frame; a
    /// kindless `rect` or `box` block is no nesting level.
    fn push_frame(&mut self, kind: FrameKind, label: &str, line: u32) -> Option<usize> {
        let depth = ordinal(
            self.open
                .iter()
                .filter(|open| open.opener.is_some())
                .count(),
        );
        let frames = &mut self.outline.frames;
        within(frames.len(), CAPS.groups).then(|| {
            frames.push(Frame {
                ordinal: ordinal(frames.len()),
                kind,
                label: message_text(label).to_owned(),
                depth,
                // 0 until a message falls inside it; an empty branch keeps 0.
                first: 0,
                last: 0,
                line,
            });
            frames.len() - 1
        })
    }

    /// Sets the message range of `open`'s current branch.
    fn finish(&mut self, open: &Open) {
        let end = self.outline.messages.len();
        let frame = open.slot.and_then(|slot| self.outline.frames.get_mut(slot));
        if let Some(frame) = frame
            && end > open.start
        {
            frame.first = ordinal(open.start);
            frame.last = ordinal(end - 1);
        }
    }
}

/// Whether `text` is a statement that adds nothing to the outline:
/// activation, `destroy`, `autonumber` and `title`. None when it is not one.
fn plain(text: &str) -> Option<bool> {
    if let Some(rest) = ["activate", "deactivate", "destroy"]
        .iter()
        .find_map(|word| keyword(text, word))
    {
        return Some(actor_id(rest).is_some());
    }
    if let Some(rest) = keyword(text, "autonumber") {
        let words: Vec<&str> = rest.split_whitespace().take(3).collect();
        let numbers = words.len() <= 2 && words.iter().all(|word| word.parse::<f64>().is_ok());
        return Some(numbers || rest.eq_ignore_ascii_case("off"));
    }
    let titled = keyword(text, "title").is_some_and(|rest| !rest.is_empty())
        || text
            .get(..6)
            .is_some_and(|word| word.eq_ignore_ascii_case("title:"));
    titled.then_some(true)
}

/// A participant id: trimmed, not empty, none of the characters that end
/// one in Mermaid's lexer.
fn actor_id(text: &str) -> Option<&str> {
    let id = text.trim();
    let bad = |c: char| matches!(c, '<' | '>' | ':' | ',' | ';' | '@');
    (!id.is_empty() && !id.contains(bad)).then_some(id)
}

/// Text after `:`, a frame label or an alias, as Mermaid's `parseMessage`
/// keeps it: trimmed, without a leading `wrap:` or `nowrap:`.
fn message_text(text: &str) -> &str {
    let text = text.trim();
    let bare = text.strip_prefix(':').unwrap_or(text);
    ["wrap:", "nowrap:"]
        .iter()
        .find_map(|prefix| bare.strip_prefix(prefix))
        .map_or(text, str::trim)
}

/// The id and alias of `participant <rest>`. An id followed by `as` is one
/// word; without `as` the id is the whole rest, spaces included.
fn participant_names(rest: &str) -> Option<(&str, Option<&str>)> {
    if rest.contains("@{") {
        return None;
    }
    if let Some((id, after)) = rest.split_once(char::is_whitespace)
        && let Some(alias) = keyword(after.trim_start(), "as").map(message_text)
        && !alias.is_empty()
    {
        return Some((actor_id(id)?, Some(alias)));
    }
    Some((actor_id(rest)?, None))
}

/// The arrow `text` starts with: its length, line and head.
fn arrow(text: &str) -> Option<(usize, LineStyle, Head)> {
    ARROWS.iter().find_map(|&(form, style, head)| {
        let start = text.get(..form.len())?;
        start
            .eq_ignore_ascii_case(form)
            .then_some((form.len(), style, head))
    })
}

/// `from arrow [+|-] to: text`, with `()` central connections at either end.
fn message(text: &str) -> Option<Said<'_>> {
    // The sender ends where an arrow starts or at a character no id holds;
    // a `-` that starts no arrow belongs to the id.
    let (at, _) = text.char_indices().find(|&(at, c)| match c {
        '-' => text.get(at..).and_then(arrow).is_some(),
        '<' | '>' | '/' | '\\' | '(' | ')' | '+' | ':' | ',' | ';' => true,
        _ => false,
    })?;
    let (from, rest) = text.split_at_checked(at)?;
    let rest = rest.strip_prefix("()").unwrap_or(rest).trim_start();
    let (len, style, head) = arrow(rest)?;
    let rest = rest.get(len..)?.trim_start();
    let rest = rest.strip_prefix(['+', '-']).unwrap_or(rest).trim_start();
    let rest = rest.strip_prefix("()").unwrap_or(rest);
    let (to, said) = rest.split_once(':')?;
    Some(Said {
        from: actor_id(from)?,
        to: actor_id(to)?,
        text: message_text(said),
        style,
        head,
        note: None,
    })
}

/// `(left of | right of | over) ids: text` after `note`. Mermaid counts a
/// note as a message from its first participant to its last.
fn note(rest: &str) -> Option<Said<'_>> {
    let (side, rest) = if let Some(rest) = keyword(rest, "over") {
        (NoteSide::Over, rest)
    } else if let Some(rest) = keyword(rest, "left") {
        (NoteSide::Left, keyword(rest, "of")?)
    } else {
        (NoteSide::Right, keyword(keyword(rest, "right")?, "of")?)
    };
    let (ids, said) = rest.split_once(':')?;
    let (from, to) = match ids.split_once(',') {
        Some((from, to)) if side == NoteSide::Over => (from, to),
        Some(_) => return None,
        None => (ids, ids),
    };
    Some(Said {
        from: actor_id(from)?,
        to: actor_id(to)?,
        text: message_text(said),
        style: LineStyle::Solid,
        head: Head::None,
        note: Some(side),
    })
}
