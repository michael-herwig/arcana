//! The resolver's state: the value table with every default, the warnings
//! and announcements collected while reading, and the checks the section
//! readers share (role lookup, unknown-key suggestion).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

use super::difflib::close_match;
use super::int::Int;
use super::md::ROLES;
use super::tree::{Node, dot, first_leaf};
use super::vocab::{LOOP_CAP, Source, TIMEOUT_CAP};
use super::yaml::{Lines, YMap, Yaml};
use crate::py::re;

/// Whether a finding fails `config check` or only reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Level {
    Error,
    Warning,
}

impl Level {
    #[must_use]
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
        }
    }
}

/// One resolved setting.
#[derive(Debug, Clone)]
pub(crate) struct Entry {
    pub(crate) value: Yaml,
    pub(crate) source: Source,
    /// Line in `hex.md`; `None` when no line applies.
    pub(crate) line: Option<usize>,
    pub(crate) note: Option<String>,
}

/// Every setting by dotted key, in the order the defaults are declared.
#[derive(Debug, Clone, Default)]
pub(crate) struct Values(Vec<(String, Entry)>);

impl Values {
    #[must_use]
    pub(crate) fn get(&self, key: &str) -> Option<&Entry> {
        self.0.iter().find(|(k, _)| k == key).map(|(_, e)| e)
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (&str, &Entry)> {
        self.0.iter().map(|(k, e)| (k.as_str(), e))
    }

    fn put(&mut self, key: &str, entry: Entry) {
        match self.0.iter_mut().find(|(k, _)| k == key) {
            Some(slot) => slot.1 = entry,
            None => self.0.push((key.to_string(), entry)),
        }
    }
}

/// A finding of the reader: the warnings of `config resolve`, the errors and warnings of `config check`.
#[derive(Debug, Clone)]
pub(crate) struct Warn {
    pub(crate) key: String,
    pub(crate) line: Option<usize>,
    pub(crate) message: String,
    /// The `config check` id.
    pub(crate) check: &'static str,
    pub(crate) level: Level,
}

/// A valid workflow fork: the file and its phase identifiers as written.
#[derive(Debug, Clone)]
pub(crate) struct Fork {
    pub(crate) path: String,
    pub(crate) phases: Vec<String>,
}

static ROLE_NAME: LazyLock<Regex> = LazyLock::new(|| re(r"^[A-Za-z0-9_-]+\n?$"));

fn default(value: Yaml) -> Entry {
    Entry {
        value,
        source: Source::Default,
        line: None,
        note: None,
    }
}

/// The state one resolve run threads through its section readers.
#[derive(Debug)]
pub(crate) struct Resolver {
    pub(super) root: PathBuf,
    /// The vocabulary the block says it was written in.
    pub(super) written: Option<Int>,
    pub(super) values: Values,
    pub(super) warnings: Vec<Warn>,
    pub(super) announcements: Vec<String>,
    /// `(skill, tier)` to its valid fork.
    pub(super) forks: BTreeMap<(String, String), Fork>,
    pub(super) lines: Lines,
}

impl Resolver {
    pub(super) fn new(root: &Path, written: Option<Int>) -> Self {
        let mut values = Values::default();
        for key in [
            "models.light",
            "models.standard",
            "models.standard-high",
            "models.deep",
            "adversary",
            "finder",
            "perspectives.security-sensitive-paths",
        ] {
            values.put(key, default(Yaml::Null));
        }
        values.put("models.overrides", default(Yaml::Map(YMap::default())));
        values.put("limits.max-workers", default(Yaml::Str("auto".into())));
        values.put(
            "limits.loop-rounds",
            default(Yaml::Int(Int::from(LOOP_CAP))),
        );
        values.put(
            "limits.artifact-loop-rounds",
            default(Yaml::Int(Int::from(1))),
        );
        values.put(
            "limits.adversary-timeout",
            default(Yaml::Int(Int::from(TIMEOUT_CAP))),
        );
        for key in ["perspectives.always", "perspectives.never", "research-axes"] {
            values.put(key, default(Yaml::List(Vec::new())));
        }
        values.put("tiers", default(Yaml::Map(YMap::default())));
        values.put("workflows", default(Yaml::Map(YMap::default())));
        Self {
            root: root.to_path_buf(),
            written,
            values,
            warnings: Vec::new(),
            announcements: Vec::new(),
            forks: BTreeMap::new(),
            lines: Lines::new(),
        }
    }

    /// The vocabulary the block was written in, as digits; empty when it names none.
    pub(super) fn written_text(&self) -> String {
        self.written.as_ref().map_or_default(ToString::to_string)
    }

    /// Records `value` for `key` as read from the block.
    pub(super) fn set(&mut self, key: &str, value: Yaml, line: Option<usize>) {
        self.set_as(key, value, line, Source::Block, None);
    }

    pub(super) fn set_as(
        &mut self,
        key: &str,
        value: Yaml,
        line: Option<usize>,
        source: Source,
        note: Option<String>,
    ) {
        self.values.put(
            key,
            Entry {
                value,
                source,
                line,
                note,
            },
        );
    }

    pub(super) fn warn(
        &mut self,
        check: &'static str,
        key: &str,
        line: Option<usize>,
        message: String,
        level: Level,
    ) {
        self.warnings.push(Warn {
            key: key.to_string(),
            line,
            message,
            check,
            level,
        });
    }

    /// An error of `check`: `Error: <what>. Fix: <fix>`.
    pub(super) fn bad_as(
        &mut self,
        check: &'static str,
        key: &str,
        line: Option<usize>,
        what: &str,
        fix: &str,
    ) {
        self.warn(
            check,
            key,
            line,
            format!("Error: {what}. Fix: {fix}"),
            Level::Error,
        );
    }

    /// A `config-value` error.
    pub(super) fn bad(&mut self, key: &str, line: Option<usize>, what: &str, fix: &str) {
        self.bad_as("config-value", key, line, what, fix);
    }

    /// Whether `spec` (`role[:focus]`) is in the role index or has a project persona file.
    pub(super) fn role_ok(&self, spec: &str) -> bool {
        let base = spec.split(':').next().unwrap_or_default();
        ROLES.contains(base)
            || (ROLE_NAME.is_match(base)
                && self
                    .root
                    .join(".agents")
                    .join("workers")
                    .join(format!("{base}.md"))
                    .is_file())
    }

    /// The unknown-key error of merge rule 8, with a near-miss suggestion.
    pub(super) fn unknown(&mut self, path: &[String], node: &Node, valid: &[&str], place: &str) {
        let (leaf, line) = first_leaf(node, path.to_vec());
        let word = path.last().map_or("", String::as_str);
        let fix = match close_match(word, valid, 0.6) {
            Some(near) => {
                let mut fixed: Vec<String> = path
                    .get(..path.len().saturating_sub(1))
                    .unwrap_or_default()
                    .to_vec();
                fixed.push(near.to_string());
                fixed.extend(leaf.get(path.len()..).unwrap_or_default().iter().cloned());
                format!("did you mean '{}'?", dot(&fixed))
            }
            None => "remove it.".to_string(),
        };
        self.bad_as(
            "config-key",
            &dot(&leaf),
            line,
            &format!("unknown key '{}'", dot(&leaf)),
            &format!("{fix} Valid {place} keys: {}.", valid.join(", ")),
        );
    }
}
