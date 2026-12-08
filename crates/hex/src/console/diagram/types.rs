//! The diagram types the console draws (C-3502), the pointers for the ones it
//! does not (C-3504), the draw budget of each (C-3574) and the caps every
//! diagram stays within. Mermaid draws in the browser; nothing here lays out.

use serde::{Deserialize, Serialize};

/// A diagram family, named by its `TABLE` key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Key {
    /// `flowchart` and `graph`, with the activity and C4-style patterns.
    #[default]
    Flowchart,
    /// `sequenceDiagram`.
    Sequence,
    /// `stateDiagram-v2` and `stateDiagram`.
    State,
    /// `classDiagram`.
    Class,
    /// `erDiagram`.
    Er,
}

impl Key {
    /// The key as the record and the markup spell it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Flowchart => "flowchart",
            Self::Sequence => "sequence",
            Self::State => "state",
            Self::Class => "class",
            Self::Er => "er",
        }
    }
}

/// When a diagram of a family is drawn, against its weight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawBudget {
    /// Drawn on its own up to this weight; `None` means no limit within the caps.
    Auto(Option<u32>),
    /// Every diagram of the family waits for "Draw diagram".
    Click,
    /// Never drawn: source and text alternative only.
    Source,
}

impl DrawBudget {
    /// Whether a diagram of this weight is drawn without a click.
    #[must_use]
    pub const fn within(self, weight: u32) -> bool {
        match self {
            Self::Auto(None) => true,
            Self::Auto(Some(limit)) => weight <= limit,
            Self::Click | Self::Source => false,
        }
    }
}

/// One row of `TABLE`.
#[derive(Debug, Clone, Copy)]
pub struct Entry {
    /// The family.
    pub key: Key,
    /// The header keywords that select it, as Mermaid spells them.
    pub headers: &'static [&'static str],
    /// When its diagrams are drawn.
    pub budget: DrawBudget,
}

/// The release 1 types, in the record's order. A header outside it is unsupported.
pub const TABLE: [Entry; 5] = [
    Entry {
        key: Key::Flowchart,
        headers: &["flowchart", "graph"],
        budget: DrawBudget::Auto(Some(80)),
    },
    Entry {
        key: Key::Sequence,
        headers: &["sequenceDiagram"],
        budget: DrawBudget::Auto(None),
    },
    Entry {
        key: Key::State,
        headers: &["stateDiagram-v2", "stateDiagram"],
        budget: DrawBudget::Auto(Some(40)),
    },
    Entry {
        key: Key::Class,
        headers: &["classDiagram"],
        budget: DrawBudget::Auto(Some(30)),
    },
    Entry {
        key: Key::Er,
        headers: &["erDiagram"],
        budget: DrawBudget::Auto(Some(64)),
    },
];

/// The row of a key.
#[must_use]
pub fn entry(key: Key) -> &'static Entry {
    TABLE.iter().find(|row| row.key == key).unwrap_or(&TABLE[0])
}

/// The size limits a diagram stays within (`diagram-size`, an error).
#[derive(Debug, Clone, Copy)]
pub struct Caps {
    /// Nodes, counted as the record's count rule says.
    pub nodes: u32,
    /// Edges.
    pub edges: u32,
    /// `nodes × edges`.
    pub cost: u64,
    /// Class members or ER attributes in one box.
    pub members: u32,
    /// Sequence messages.
    pub messages: u32,
    /// Sequence participants.
    pub participants: u32,
    /// Groups (subgraphs, composite states).
    pub groups: u32,
    /// Group nesting levels.
    pub group_depth: u32,
    /// Bytes in one label line.
    pub label_bytes: usize,
}

/// The caps, unchanged by the draw budgets.
pub const CAPS: Caps = Caps {
    nodes: 100,
    edges: 200,
    cost: 20_000,
    members: 50,
    messages: 150,
    participants: 20,
    groups: 30,
    group_depth: 3,
    label_bytes: 200,
};

/// Diagrams rendered per record; the rest show as source.
pub const MAX_BLOCKS: usize = 32;

/// The directions a flowchart header may carry.
const DIRECTIONS: [&str; 5] = ["TD", "TB", "BT", "LR", "RL"];

/// Release 2 types, unsupported until their amendment, with the interim pattern.
const POINTERS: [(&str, &str); 4] = [
    (
        "gantt",
        "use the plan `dag` directive or a table until release 2",
    ),
    (
        "timeline",
        "use the plan `dag` directive or a table until release 2",
    ),
    (
        "C4Context",
        "use a flowchart with boundary subgraphs until release 2",
    ),
    (
        "C4Container",
        "use a flowchart with boundary subgraphs until release 2",
    ),
];

/// A header that selects a supported type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    /// The family.
    pub key: Key,
    /// The header's line in the text read, from 1.
    pub line: u32,
}

/// A header outside `TABLE`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unsupported {
    /// What the header said (the keyword, plus its direction for a flowchart);
    /// empty when the text holds no header line.
    pub token: String,
    /// The line it stood on, from 1; `1` for text without one.
    pub line: u32,
    /// The interim pattern for a release 2 type.
    pub pointer: Option<&'static str>,
}

/// Reads the header: the first line that is not blank, a `%%` comment or an
/// `acc` line, against `TABLE`.
///
/// # Errors
/// [`Unsupported`] when the header is outside `TABLE`, or a flowchart names a
/// direction other than the five.
pub fn read_header(text: &str) -> Result<Header, Unsupported> {
    let found = text.lines().zip(1u32..).find_map(|(raw, line)| {
        let trimmed = raw.trim();
        let skip = trimmed.is_empty() || trimmed.starts_with("%%") || trimmed.starts_with("acc");
        (!skip).then_some((trimmed, line))
    });
    let Some((trimmed, line)) = found else {
        return Err(Unsupported {
            token: String::new(),
            line: 1,
            pointer: None,
        });
    };
    let mut words = trimmed.split(|c: char| c.is_whitespace() || c == ';');
    let keyword = words.next().unwrap_or_default();
    let key = TABLE
        .iter()
        .find(|row| row.headers.contains(&keyword))
        .map(|row| row.key);
    let Some(key) = key else {
        let pointer = POINTERS
            .iter()
            .find_map(|(name, pointer)| (*name == keyword).then_some(*pointer));
        return Err(Unsupported {
            token: keyword.to_owned(),
            line,
            pointer,
        });
    };
    if key == Key::Flowchart {
        let rest = trimmed.get(keyword.len()..).unwrap_or_default();
        // The direction is the next word; `;` ends the header line.
        let direction = rest
            .trim_start()
            .split(|c: char| c.is_whitespace() || c == ';')
            .next()
            .unwrap_or_default();
        let trailing = rest.trim_start().trim_start_matches(direction).trim();
        if (!direction.is_empty() && !DIRECTIONS.contains(&direction))
            || !(trailing.is_empty() || trailing.starts_with(';'))
        {
            return Err(Unsupported {
                token: trimmed.to_owned(),
                line,
                pointer: None,
            });
        }
    }
    Ok(Header { key, line })
}
