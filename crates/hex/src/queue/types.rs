//! The records of `hex/queue/<id>/`: `question.json`, event files and
//! `answer.json`, with the field limits every writer and reader enforces.
//!
//! Field order is the order of the record's definition, so a record read and
//! written again keeps its keys where they were.

use std::fmt;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::rundir;
use crate::ulid;

/// `schema_version` of every record.
pub const SCHEMA_VERSION: u32 = 1;
/// The largest record file in bytes.
pub const MAX_RECORD_BYTES: usize = 16 * 1024;
/// Non-terminal records per common directory.
pub const MAX_NON_TERMINAL: usize = 256;
/// Open records one raiser may hold.
pub const MAX_OPEN_PER_RAISER: usize = 32;
/// Event files per record.
pub const MAX_EVENTS: usize = 256;

const MAX_QUESTION: usize = 2_000;
const MAX_RATIONALE: usize = 2_000;
const MAX_NOTE: usize = 2_000;
const MAX_QUOTE: usize = 500;
const MAX_LABEL: usize = 200;
const MAX_CONSEQUENCE: usize = 500;
const MAX_VALUE: usize = 64;
const MAX_SOURCE: usize = 512;
const MAX_STEPS: usize = 64;
const MAX_TRACKS: usize = 16;
const MAX_PATHS: usize = 64;
const MAX_SYMBOLS: usize = 16;
const SYMBOL_CHARS: std::ops::RangeInclusive<usize> = 3..=120;
const MAX_ACTS: usize = 8;
const MAX_OPTIONS: usize = 6;
const OPTION_KEYS: [&str; MAX_OPTIONS] = ["a", "b", "c", "d", "e", "f"];
const OUTCOMES: [&str; 4] = ["confirmed", "chosen", "reversed", "kept"];

/// A record that breaks a limit or a grammar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invalid(pub String);

impl fmt::Display for Invalid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Invalid {}

fn invalid<T>(why: impl Into<String>) -> Result<T, Invalid> {
    Err(Invalid(why.into()))
}

/// What a record is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// A design question with options.
    Decision,
    /// Approval of an artifact: options exactly `a` Approve and `b` Reject, always one-way.
    Consent,
}

/// How hard a decision is to take back. `OneWay` is the larger value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Class {
    /// Reversible: the run proceeds on the recommendation.
    TwoWay,
    /// Not reversible by the run: the record parks until a human answers.
    OneWay,
}

impl Class {
    /// The class as written in a record.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TwoWay => "two_way",
            Self::OneWay => "one_way",
        }
    }
}

/// The folded state of a record; the first matching row of the fold wins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// Another record names this one in `supersedes`.
    Superseded,
    /// A `withdrawn` event.
    Withdrawn,
    /// An `applied` event.
    Applied,
    /// A `frozen` event: a late answer rejected what the run assumed.
    Frozen,
    /// A valid `answer.json`.
    Answered,
    /// Class `one_way`, or the last run event is `parked`.
    Parked,
    /// The last run event is `proceeded` on a `two_way` record.
    Assumed,
}

impl State {
    /// The state as written in JSON.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Superseded => "superseded",
            Self::Withdrawn => "withdrawn",
            Self::Applied => "applied",
            Self::Frozen => "frozen",
            Self::Answered => "answered",
            Self::Parked => "parked",
            Self::Assumed => "assumed",
        }
    }

    /// True for the states no event leaves.
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Superseded | Self::Withdrawn | Self::Applied)
    }
}

/// The revision a `consent` record approves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Artifact {
    /// A repository file at a blob.
    File {
        /// Repository-relative path.
        path: String,
        /// Git blob id.
        blob_sha: String,
    },
    /// An artifact outside the repository.
    External {
        /// Where it lives.
        #[serde(rename = "ref")]
        reference: String,
        /// Its version.
        version: String,
    },
}

/// One answer a question offers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestionOption {
    /// `a` to `f`.
    pub key: String,
    /// At most 200 characters.
    pub label: String,
    /// What choosing it entails; at most 500 characters.
    pub consequence: String,
    /// The id of the source choice's option this one maps to; at most 64 characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
}

/// A commit range a spine-raised record covers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Range {
    /// First commit, exclusive.
    pub base: String,
    /// Last commit.
    pub head: String,
}

/// What a decision holds back until it is resolved.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Blocks {
    /// `<plan-slug>/<step id>`, at most 64.
    #[serde(default)]
    pub steps: Vec<String>,
    /// Track ids, at most 16.
    #[serde(default)]
    pub tracks: Vec<String>,
    /// Path globs, at most 64.
    #[serde(default)]
    pub paths: Vec<String>,
    /// Literal symbols of 3 to 120 characters, at most 16.
    #[serde(default)]
    pub symbols: Vec<String>,
    /// The merge range of a spine-raised record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<Range>,
}

/// `question.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Question {
    /// Always [`SCHEMA_VERSION`].
    pub schema_version: u32,
    /// `d` and a ULID.
    pub id: String,
    /// Decision or consent.
    pub kind: Kind,
    /// The revision a consent record approves; null otherwise.
    pub artifact: Option<Artifact>,
    /// Repository-relative goal file.
    pub goal: String,
    /// `meta`, `spine` or `track:<track id>`; recorded, not enforced.
    pub raised_by: String,
    /// Branch it was raised on.
    pub branch: String,
    /// Worktree it was raised in.
    pub worktree: String,
    /// RFC 3339 UTC.
    pub created: String,
    /// RFC 3339 UTC; the earlier of `created` plus 7 days and the goal deadline.
    pub expires_at: String,
    /// The question, at most 2,000 characters.
    pub question: String,
    /// Two to six options.
    pub options: Vec<QuestionOption>,
    /// The key of the option the run proceeds on.
    pub recommended: String,
    /// Why, at most 2,000 characters.
    pub rationale: String,
    /// What the decision holds back.
    pub blocks: Blocks,
    /// Command lines the resolution would run, at most 8.
    pub acts: Vec<String>,
    /// The record this one replaces.
    pub supersedes: Option<String>,
    /// The record whose resolution raised this one.
    pub caused_by: Option<String>,
    /// Computed: the class.
    pub class: Class,
    /// Computed: the rule ids that decided it.
    pub class_reasons: Vec<String>,
    /// Computed: the hash of the rule set used.
    pub doors_sha: Option<String>,
    /// The record file and choice the question was asked from,
    /// `<repo-relative path>#x-<choice id>`; at most 512 characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// The 40-hex commit of the last change to the source path; null while
    /// the file has uncommitted edits. Needs `source`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_rev: Option<String>,
}

/// The kinds of run event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    /// `{option, base_sha}`.
    Proceeded,
    /// `{base_sha}`.
    Parked,
    /// `{from, to, reasons, commit?}`.
    Reclassified,
    /// `{steps, commits}`.
    Frozen,
    /// `{child}`.
    Escalated,
    /// `{commits, revert_commits}`.
    Reverted,
    /// `{outcome}`: `confirmed`, `chosen`, `reversed` or `kept`.
    Applied,
    /// `{}`.
    Withdrawn,
    /// `{option, note, credential: "link", origin}`.
    Proposal,
}

impl EventKind {
    /// The kind as written in an event.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Proceeded => "proceeded",
            Self::Parked => "parked",
            Self::Reclassified => "reclassified",
            Self::Frozen => "frozen",
            Self::Escalated => "escalated",
            Self::Reverted => "reverted",
            Self::Applied => "applied",
            Self::Withdrawn => "withdrawn",
            Self::Proposal => "proposal",
        }
    }

    /// The keys `data` must carry.
    const fn required(self) -> &'static [&'static str] {
        match self {
            Self::Proceeded => &["option", "base_sha"],
            Self::Parked => &["base_sha"],
            Self::Reclassified => &["from", "to", "reasons"],
            Self::Frozen => &["steps", "commits"],
            Self::Escalated => &["child"],
            Self::Reverted => &["commits", "revert_commits"],
            Self::Applied => &["outcome"],
            Self::Withdrawn => &[],
            Self::Proposal => &["option", "credential", "origin"],
        }
    }
}

/// `events/<ulid>.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    /// Always [`SCHEMA_VERSION`].
    pub schema_version: u32,
    /// The record id.
    pub decision: String,
    /// What happened.
    pub kind: EventKind,
    /// RFC 3339 UTC.
    pub at: String,
    /// `meta`, `track:<id>`, `console`, `gate` or `spine`.
    pub by: String,
    /// The payload of `kind`.
    pub data: Value,
}

/// How an answer reached the answer function.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Credential {
    /// The human's words, through the CLI.
    Typed,
    /// Input relayed by the gate in a verified envelope.
    Paired,
    /// A verified consent envelope.
    Signed,
    /// Console input with the session cookie only: a proposal, never an answer.
    Link,
}

impl Credential {
    /// The credential as written in a record.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Typed => "typed",
            Self::Paired => "paired",
            Self::Signed => "signed",
            Self::Link => "link",
        }
    }
}

/// Where an answer came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Surface {
    /// `hex queue answer`.
    Cli,
    /// The session console.
    Console,
    /// The gate.
    Gate,
}

/// The surface and, for the console, the server instance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Origin {
    /// Where the answer came from.
    pub surface: Surface,
    /// The console server's id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_id: Option<String>,
    /// The console server's ULID epoch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub epoch: Option<String>,
}

/// The consent envelope an answer rests on; the envelope itself lives once
/// under `hex/consent/`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Signature {
    /// The envelope's payload type.
    pub payload_type: String,
    /// The signing key id.
    pub kid: String,
    /// The record the envelope approves.
    pub record_id: String,
    /// SHA-256 of the stored envelope.
    pub envelope_sha256: String,
}

/// `answer.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Answer {
    /// Always [`SCHEMA_VERSION`].
    pub schema_version: u32,
    /// The record id.
    pub decision: String,
    /// The chosen option key.
    pub option: String,
    /// Free text, at most 2,000 characters.
    pub note: Option<String>,
    /// How it arrived.
    pub credential: Credential,
    /// The human's words, at most 500 characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote: Option<String>,
    /// Whether the transcript holds the quote.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corroborated: Option<bool>,
    /// On a `one_way` record: the turn witness holds the quote (`typed`, `false`
    /// when the answer counted without one) or the envelope verified (`signed`).
    /// An output field only: the reader overwrites it with a fresh verdict, so
    /// the value in the file proves nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub witnessed: Option<bool>,
    /// The envelope of a `signed` answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature: Option<Signature>,
    /// Where it came from.
    pub origin: Origin,
    /// RFC 3339 UTC.
    pub answered_at: String,
}

/// How a ledger row ties a commit to a record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Via {
    /// The commit carries `Hex-Assumes: <id>`: the revert set.
    Trailer,
    /// The commit touches a `blocks.paths` glob.
    Path,
    /// The commit changes a `blocks.symbols` literal.
    Symbol,
}

impl Via {
    /// The tie as written in a ledger row.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Trailer => "trailer",
            Self::Path => "path",
            Self::Symbol => "symbol",
        }
    }
}

/// A commit that rests on a record, derived from git and never stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LedgerRow {
    /// The commit.
    pub sha: String,
    /// The branch holding it.
    pub branch: String,
    /// Why it is listed.
    pub via: Via,
    /// Reachable from a remote-tracking ref; unknown counts as pushed.
    pub pushed: bool,
    /// Reachable from the trunk.
    pub merged: bool,
}

/// The view `hex queue show` prints: the question, its state and its history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Folded {
    /// The question fields.
    #[serde(flatten)]
    pub question: Question,
    /// The folded state.
    pub state: State,
    /// Past `expires_at` and not terminal; a display flag, not a state.
    pub overdue: bool,
    /// The accepted answer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub answer: Option<Answer>,
    /// `proposal` events.
    pub proposals: Vec<Event>,
    /// Every event in ULID order.
    pub events: Vec<Event>,
    /// Commits resting on the record.
    pub ledger: Vec<LedgerRow>,
    /// What the fold ignored, such as a `rejected_answer`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

fn chars(text: &str) -> usize {
    text.chars().count()
}

fn at_most(field: &str, text: &str, max: usize) -> Result<(), Invalid> {
    if chars(text) > max {
        return invalid(format!("{field} is longer than {max} characters"));
    }
    Ok(())
}

fn at_most_len<T>(field: &str, items: &[T], max: usize) -> Result<(), Invalid> {
    if items.len() > max {
        return invalid(format!("{field} holds more than {max} entries"));
    }
    Ok(())
}

fn timestamp(field: &str, text: &str) -> Result<(), Invalid> {
    match text.parse::<jiff::Timestamp>() {
        Ok(_) => Ok(()),
        Err(_) => invalid(format!("{field} is not an RFC 3339 timestamp")),
    }
}

fn is_lower_hex(byte: u8) -> bool {
    matches!(byte, b'0'..=b'9' | b'a'..=b'f')
}

/// `<repo-relative path>#x-<choice id>`: a path that stays inside the
/// repository and a non-empty choice id.
fn source_shape(source: &str) -> Result<(), Invalid> {
    at_most("source", source, MAX_SOURCE)?;
    let Some((path, fragment)) = source.split_once('#') else {
        return invalid("source lacks a #x-<choice id> fragment");
    };
    if fragment.strip_prefix("x-").is_none_or(str::is_empty) {
        return invalid("source lacks a #x-<choice id> fragment");
    }
    if path.is_empty() || path.starts_with('/') || path.contains('\0') {
        return invalid("source path is empty or not repository-relative");
    }
    if path
        .split('/')
        .any(|part| part.is_empty() || part == "." || part == "..")
    {
        return invalid("source path holds an empty, . or .. component");
    }
    Ok(())
}

fn option_key(field: &str, key: &str) -> Result<(), Invalid> {
    if OPTION_KEYS.contains(&key) {
        Ok(())
    } else {
        invalid(format!("{field} {key:?} is not an option key a to f"))
    }
}

fn record_id(field: &str, id: &str) -> Result<(), Invalid> {
    if ulid::valid_record_id(id) {
        Ok(())
    } else {
        invalid(format!("{field} {id:?} is not a record id"))
    }
}

fn actor(field: &str, by: &str, others: &[&str]) -> Result<(), Invalid> {
    let track = by.strip_prefix("track:").is_some_and(rundir::valid_id);
    if track || others.contains(&by) {
        Ok(())
    } else {
        invalid(format!("{field} {by:?} is not an actor"))
    }
}

fn version(found: u32) -> Result<(), Invalid> {
    if found == SCHEMA_VERSION {
        Ok(())
    } else {
        invalid(format!("schema_version {found} is not {SCHEMA_VERSION}"))
    }
}

fn encode<T: Serialize>(what: &str, record: &T) -> Result<Vec<u8>, Invalid> {
    let mut bytes = serde_json::to_vec_pretty(record)
        .map_err(|error| Invalid(format!("cannot write {what}: {error}")))?;
    bytes.push(b'\n');
    if bytes.len() > MAX_RECORD_BYTES {
        return invalid(format!("{what} is larger than {MAX_RECORD_BYTES} bytes"));
    }
    Ok(bytes)
}

fn decode<T: DeserializeOwned>(what: &str, bytes: &[u8]) -> Result<T, Invalid> {
    if bytes.len() > MAX_RECORD_BYTES {
        return invalid(format!("{what} is larger than {MAX_RECORD_BYTES} bytes"));
    }
    serde_json::from_slice(bytes).map_err(|error| Invalid(format!("{what}: {error}")))
}

impl Question {
    /// Checks every limit and grammar of the record.
    ///
    /// # Errors
    /// [`Invalid`] naming the first field that breaks one.
    pub fn validate(&self) -> Result<(), Invalid> {
        version(self.schema_version)?;
        record_id("id", &self.id)?;
        for (field, id) in [
            ("supersedes", &self.supersedes),
            ("caused_by", &self.caused_by),
        ] {
            if let Some(id) = id {
                record_id(field, id)?;
            }
        }
        actor("raised_by", &self.raised_by, &["meta", "spine"])?;
        timestamp("created", &self.created)?;
        timestamp("expires_at", &self.expires_at)?;
        at_most("question", &self.question, MAX_QUESTION)?;
        at_most("rationale", &self.rationale, MAX_RATIONALE)?;
        if let Some(sha) = &self.doors_sha
            && !(sha.len() == 64 && sha.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return invalid("doors_sha is not a SHA-256");
        }
        self.validate_kind()?;
        self.validate_options()?;
        self.validate_source()?;
        self.blocks.validate()?;
        at_most_len("acts", &self.acts, MAX_ACTS)
    }

    fn validate_source(&self) -> Result<(), Invalid> {
        match (&self.source, &self.source_rev) {
            (None, Some(_)) => invalid("source_rev is set without source"),
            (_, Some(rev)) if !(rev.len() == 40 && rev.bytes().all(is_lower_hex)) => {
                invalid("source_rev is not a 40-character lowercase hex commit")
            }
            (Some(source), _) => source_shape(source),
            (None, None) => Ok(()),
        }
    }

    fn validate_kind(&self) -> Result<(), Invalid> {
        match (self.kind, &self.artifact) {
            (Kind::Decision, Some(_)) => invalid("artifact is set on a decision"),
            (Kind::Consent, None) => invalid("a consent record names its artifact"),
            (Kind::Consent, Some(_)) if self.class != Class::OneWay => {
                invalid("a consent record is always one_way")
            }
            (Kind::Consent, Some(_)) => {
                let shape: Vec<(&str, &str)> = self
                    .options
                    .iter()
                    .map(|o| (o.key.as_str(), o.label.as_str()))
                    .collect();
                if shape == [("a", "Approve"), ("b", "Reject")] {
                    Ok(())
                } else {
                    invalid("a consent record offers exactly a Approve and b Reject")
                }
            }
            (Kind::Decision, None) => Ok(()),
        }
    }

    fn validate_options(&self) -> Result<(), Invalid> {
        if !(2..=MAX_OPTIONS).contains(&self.options.len()) {
            return invalid("options holds 2 to 6 entries");
        }
        for (index, option) in self.options.iter().enumerate() {
            option_key("option", &option.key)?;
            if self.options.iter().take(index).any(|o| o.key == option.key) {
                return invalid(format!("option key {:?} is repeated", option.key));
            }
            at_most("option label", &option.label, MAX_LABEL)?;
            at_most("option consequence", &option.consequence, MAX_CONSEQUENCE)?;
            if let Some(value) = &option.value {
                at_most("option value", value, MAX_VALUE)?;
            }
        }
        if self.options.iter().any(|o| o.key == self.recommended) {
            Ok(())
        } else {
            invalid("recommended is not an option key of the record")
        }
    }

    /// Checks the record and returns the bytes to publish.
    ///
    /// # Errors
    /// [`Invalid`] for a broken limit or a record over 16 KiB.
    pub fn encode(&self) -> Result<Vec<u8>, Invalid> {
        self.validate()?;
        encode("question.json", self)
    }

    /// Parses and checks the bytes of a `question.json`.
    ///
    /// # Errors
    /// [`Invalid`] for malformed JSON or a broken limit.
    pub fn decode(bytes: &[u8]) -> Result<Self, Invalid> {
        let question: Self = decode("question.json", bytes)?;
        question.validate()?;
        Ok(question)
    }
}

impl Blocks {
    /// Checks the caps on steps, tracks, paths and symbols.
    ///
    /// # Errors
    /// [`Invalid`] naming the field over its cap.
    pub fn validate(&self) -> Result<(), Invalid> {
        at_most_len("blocks.steps", &self.steps, MAX_STEPS)?;
        at_most_len("blocks.tracks", &self.tracks, MAX_TRACKS)?;
        at_most_len("blocks.paths", &self.paths, MAX_PATHS)?;
        at_most_len("blocks.symbols", &self.symbols, MAX_SYMBOLS)?;
        if let Some(track) = self.tracks.iter().find(|t| !rundir::valid_id(t)) {
            return invalid(format!("blocks.tracks {track:?} is not a track id"));
        }
        if self.paths.iter().any(String::is_empty) {
            return invalid("blocks.paths holds an empty glob");
        }
        if self
            .symbols
            .iter()
            .any(|s| !SYMBOL_CHARS.contains(&chars(s)))
        {
            return invalid("blocks.symbols holds a literal outside 3 to 120 characters");
        }
        Ok(())
    }
}

impl Event {
    /// Checks the envelope fields and the keys `data` must carry.
    ///
    /// # Errors
    /// [`Invalid`] naming the first field that breaks a rule.
    pub fn validate(&self) -> Result<(), Invalid> {
        version(self.schema_version)?;
        record_id("decision", &self.decision)?;
        timestamp("at", &self.at)?;
        actor("by", &self.by, &["meta", "console", "gate", "spine"])?;
        let Some(data) = self.data.as_object() else {
            return invalid("data is not an object");
        };
        if let Some(key) = self
            .kind
            .required()
            .iter()
            .find(|k| !data.contains_key(**k))
        {
            return invalid(format!("data of {:?} lacks {key}", self.kind));
        }
        if self.kind == EventKind::Applied
            && !data
                .get("outcome")
                .and_then(Value::as_str)
                .is_some_and(|o| OUTCOMES.contains(&o))
        {
            return invalid("applied outcome is not confirmed, chosen, reversed or kept");
        }
        Ok(())
    }

    /// Checks the event and returns the bytes to publish.
    ///
    /// # Errors
    /// [`Invalid`] for a broken rule or an event over 16 KiB.
    pub fn encode(&self) -> Result<Vec<u8>, Invalid> {
        self.validate()?;
        encode("event", self)
    }

    /// Parses and checks the bytes of an event file.
    ///
    /// # Errors
    /// [`Invalid`] for malformed JSON or a broken rule.
    pub fn decode(bytes: &[u8]) -> Result<Self, Invalid> {
        let event: Self = decode("event", bytes)?;
        event.validate()?;
        Ok(event)
    }
}

impl Answer {
    /// Checks the lengths and the option key.
    ///
    /// # Errors
    /// [`Invalid`] naming the first field that breaks a limit.
    pub fn validate(&self) -> Result<(), Invalid> {
        version(self.schema_version)?;
        record_id("decision", &self.decision)?;
        option_key("option", &self.option)?;
        timestamp("answered_at", &self.answered_at)?;
        if let Some(note) = &self.note {
            at_most("note", note, MAX_NOTE)?;
        }
        if let Some(quote) = &self.quote {
            at_most("quote", quote, MAX_QUOTE)?;
        }
        if self.credential == Credential::Link {
            return invalid("a link credential never becomes an answer");
        }
        Ok(())
    }

    /// Checks the answer and returns the bytes to publish.
    ///
    /// # Errors
    /// [`Invalid`] for a broken limit or an answer over 16 KiB.
    pub fn encode(&self) -> Result<Vec<u8>, Invalid> {
        self.validate()?;
        encode("answer.json", self)
    }

    /// Parses and checks the bytes of an `answer.json`.
    ///
    /// # Errors
    /// [`Invalid`] for malformed JSON or a broken limit.
    pub fn decode(bytes: &[u8]) -> Result<Self, Invalid> {
        let answer: Self = decode("answer.json", bytes)?;
        answer.validate()?;
        Ok(answer)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn option(key: &str) -> QuestionOption {
        QuestionOption {
            key: key.to_owned(),
            label: format!("label {key}"),
            consequence: "none".to_owned(),
            value: None,
        }
    }

    fn question() -> Question {
        Question {
            schema_version: 1,
            id: ulid::record_id(),
            kind: Kind::Decision,
            artifact: None,
            goal: ".agents/goals/g.md".to_owned(),
            raised_by: "track:T6".to_owned(),
            branch: "hex/t6".to_owned(),
            worktree: "/w".to_owned(),
            created: "2026-12-05T14:03:00Z".to_owned(),
            expires_at: "2026-12-12T14:03:00Z".to_owned(),
            question: "Which?".to_owned(),
            options: vec![option("a"), option("b")],
            recommended: "a".to_owned(),
            rationale: "because".to_owned(),
            blocks: Blocks::default(),
            acts: Vec::new(),
            supersedes: None,
            caused_by: None,
            class: Class::TwoWay,
            class_reasons: Vec::new(),
            doors_sha: Some("0".repeat(64)),
            source: None,
            source_rev: None,
        }
    }

    fn event(kind: EventKind, data: Value) -> Event {
        Event {
            schema_version: 1,
            decision: ulid::record_id(),
            kind,
            at: "2026-12-05T14:03:00Z".to_owned(),
            by: "meta".to_owned(),
            data,
        }
    }

    fn answer() -> Answer {
        Answer {
            schema_version: 1,
            decision: ulid::record_id(),
            option: "a".to_owned(),
            note: None,
            credential: Credential::Typed,
            quote: Some("go with a".to_owned()),
            corroborated: Some(false),
            witnessed: None,
            signature: None,
            origin: Origin {
                surface: Surface::Cli,
                server_id: None,
                epoch: None,
            },
            answered_at: "2026-12-05T14:04:00Z".to_owned(),
        }
    }

    #[track_caller]
    fn rejects(question: &Question, needle: &str) {
        let error = question.validate().expect_err("a broken limit is refused");
        assert!(error.0.contains(needle), "{error} lacks {needle}");
    }

    #[test]
    fn a_valid_question_round_trips_with_its_key_order() {
        let original = question();
        let bytes = original.encode().expect("valid");
        let back = Question::decode(&bytes).expect("decodes");
        assert_eq!(back, original);
        assert_eq!(back.encode().expect("valid"), bytes);
        let value: Value = serde_json::from_slice(&bytes).expect("json");
        let keys: Vec<&str> = value
            .as_object()
            .expect("object")
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            keys,
            [
                "schema_version",
                "id",
                "kind",
                "artifact",
                "goal",
                "raised_by",
                "branch",
                "worktree",
                "created",
                "expires_at",
                "question",
                "options",
                "recommended",
                "rationale",
                "blocks",
                "acts",
                "supersedes",
                "caused_by",
                "class",
                "class_reasons",
                "doors_sha"
            ]
        );
    }

    #[test]
    fn a_record_written_by_hand_keeps_its_order_through_a_read_and_write() {
        let text = r#"{"decision":"d","at":"x","kind":"parked","data":{"base_sha":"s"},"by":"meta","schema_version":1}"#;
        let value: Value = serde_json::from_str(text).expect("json");
        let rewritten = serde_json::to_string(&value).expect("json");
        assert_eq!(rewritten, text);
    }

    #[test]
    fn enums_use_the_wire_names() {
        assert_eq!(
            serde_json::to_value(Class::OneWay).expect("json"),
            json!("one_way")
        );
        assert_eq!(
            serde_json::to_value(State::Assumed).expect("json"),
            json!("assumed")
        );
        assert_eq!(Class::OneWay.max(Class::TwoWay), Class::OneWay);
        assert!(State::Applied.is_terminal() && !State::Frozen.is_terminal());
        assert_eq!(Class::TwoWay.as_str(), "two_way");
        assert_eq!(State::Parked.as_str(), "parked");
    }

    #[test]
    fn option_count_and_keys_are_limited() {
        let mut one = question();
        one.options.truncate(1);
        rejects(&one, "2 to 6");
        let mut seven = question();
        seven.options = ["a", "b", "c", "d", "e", "f", "a"].map(option).to_vec();
        rejects(&seven, "2 to 6");
        let mut six = question();
        six.options = ["a", "b", "c", "d", "e", "f"].map(option).to_vec();
        six.validate().expect("six options fit");
        let mut bad_key = question();
        bad_key.options[1].key = "g".to_owned();
        rejects(&bad_key, "option key");
        let mut repeated = question();
        repeated.options[1].key = "a".to_owned();
        rejects(&repeated, "repeated");
        let mut unknown = question();
        unknown.recommended = "c".to_owned();
        rejects(&unknown, "recommended");
    }

    #[test]
    fn text_caps_count_characters() {
        let mut q = question();
        q.question = "é".repeat(2_000);
        q.validate().expect("2,000 characters fit");
        q.question.push('é');
        rejects(&q, "question");
        let mut q = question();
        q.rationale = "x".repeat(2_001);
        rejects(&q, "rationale");
        let mut q = question();
        q.options[0].label = "x".repeat(201);
        rejects(&q, "label");
        let mut q = question();
        q.options[0].consequence = "x".repeat(501);
        rejects(&q, "consequence");
    }

    #[test]
    fn absent_source_fields_stay_absent_and_set_ones_round_trip() {
        let mut q = question();
        let plain = q.encode().expect("valid");
        let text = String::from_utf8(plain.clone()).expect("utf-8");
        assert!(
            !text.contains("source") && !text.contains("\"value\""),
            "{text}"
        );
        assert_eq!(Question::decode(&plain).expect("decodes"), q);
        q.source = Some("docs/choices.md#x-layout".to_owned());
        q.source_rev = Some("0123456789abcdef0123456789abcdef01234567".to_owned());
        q.options[0].value = Some("opt-1".to_owned());
        let bytes = q.encode().expect("valid");
        let back = Question::decode(&bytes).expect("decodes");
        assert_eq!(back, q);
        assert_eq!(back.encode().expect("valid"), bytes);
        q.source_rev = None;
        q.validate().expect("an uncommitted source has no rev");
    }

    #[test]
    fn source_has_a_path_and_a_choice_fragment() {
        let mut q = question();
        for good in ["a.md#x-c1", "dir/sub/a.md#x-choice_2"] {
            q.source = Some(good.to_owned());
            q.validate().expect(good);
        }
        for bad in [
            "",
            "a.md",
            "a.md#",
            "a.md#x-",
            "a.md#y-c1",
            "#x-c1",
            "/abs/a.md#x-c1",
            "../a.md#x-c1",
            "a/../b.md#x-c1",
            "a//b.md#x-c1",
            "./a.md#x-c1",
        ] {
            q.source = Some(bad.to_owned());
            rejects(&q, "source");
        }
        q.source = Some(format!("{}#x-c", "a".repeat(508)));
        q.validate().expect("512 characters fit");
        q.source = Some(format!("{}#x-c", "a".repeat(509)));
        rejects(&q, "source");
    }

    #[test]
    fn source_rev_is_a_lowercase_commit_and_needs_a_source() {
        let mut q = question();
        q.source_rev = Some("0".repeat(40));
        rejects(&q, "without source");
        q.source = Some("a.md#x-c".to_owned());
        q.validate().expect("40 hex");
        for bad in [
            "0".repeat(39),
            "0".repeat(41),
            "A".repeat(40),
            "g".repeat(40),
        ] {
            q.source_rev = Some(bad);
            rejects(&q, "source_rev");
        }
    }

    #[test]
    fn an_option_value_is_capped_at_64_characters() {
        let mut q = question();
        q.options[1].value = Some("é".repeat(64));
        q.validate().expect("64 fit");
        q.options[1].value = Some("é".repeat(65));
        rejects(&q, "option value");
    }

    #[test]
    fn blocks_and_acts_are_capped() {
        let mut q = question();
        q.blocks.steps = vec!["p/s".to_owned(); 65];
        rejects(&q, "blocks.steps");
        let mut q = question();
        q.blocks.tracks = vec!["T".to_owned(); 17];
        rejects(&q, "blocks.tracks");
        let mut q = question();
        q.blocks.paths = vec!["a/**".to_owned(); 65];
        rejects(&q, "blocks.paths");
        let mut q = question();
        q.blocks.symbols = vec!["symbol".to_owned(); 17];
        rejects(&q, "blocks.symbols");
        let mut q = question();
        q.blocks.symbols = vec!["ab".to_owned()];
        rejects(&q, "3 to 120");
        q.blocks.symbols = vec!["x".repeat(121)];
        rejects(&q, "3 to 120");
        q.blocks.symbols = vec!["x".repeat(120), "abc".to_owned()];
        q.validate().expect("the bounds fit");
        let mut q = question();
        q.acts = vec!["git push".to_owned(); 9];
        rejects(&q, "acts");
        q.acts.truncate(8);
        q.validate().expect("eight acts fit");
    }

    #[test]
    fn a_record_over_16_kib_is_refused_on_write_and_read() {
        let mut q = question();
        q.blocks.paths = vec!["x".repeat(400); 64];
        let error = q.encode().expect_err("too large");
        assert!(error.0.contains("16384"), "{error}");
        let big = vec![b' '; MAX_RECORD_BYTES + 1];
        assert!(Question::decode(&big).is_err());
    }

    #[test]
    fn ids_actors_and_times_are_checked() {
        let mut q = question();
        q.id = "d123".to_owned();
        rejects(&q, "record id");
        let mut q = question();
        q.supersedes = Some("nope".to_owned());
        rejects(&q, "supersedes");
        let mut q = question();
        q.raised_by = "agent".to_owned();
        rejects(&q, "raised_by");
        let mut q = question();
        q.created = "yesterday".to_owned();
        rejects(&q, "created");
        let mut q = question();
        q.doors_sha = Some("abc".to_owned());
        rejects(&q, "doors_sha");
    }

    #[test]
    fn a_consent_record_names_its_artifact_and_two_options() {
        let mut q = question();
        q.kind = Kind::Consent;
        rejects(&q, "artifact");
        q.artifact = Some(Artifact::File {
            path: "a.md".to_owned(),
            blob_sha: "abc".to_owned(),
        });
        rejects(&q, "one_way");
        q.class = Class::OneWay;
        rejects(&q, "Approve");
        q.options = vec![
            QuestionOption {
                key: "a".to_owned(),
                label: "Approve".to_owned(),
                consequence: String::new(),
                value: None,
            },
            QuestionOption {
                key: "b".to_owned(),
                label: "Reject".to_owned(),
                consequence: String::new(),
                value: None,
            },
        ];
        q.validate().expect("a valid consent record");
        let back = Question::decode(&q.encode().expect("valid")).expect("decodes");
        assert_eq!(back.artifact, q.artifact);
        let mut decision = question();
        decision.artifact = Some(Artifact::External {
            reference: "r".to_owned(),
            version: "1".to_owned(),
        });
        rejects(&decision, "decision");
    }

    #[test]
    fn an_external_artifact_uses_the_key_ref() {
        let artifact = Artifact::External {
            reference: "grim:x".to_owned(),
            version: "2".to_owned(),
        };
        let value = serde_json::to_value(&artifact).expect("json");
        assert_eq!(value, json!({"ref": "grim:x", "version": "2"}));
        assert_eq!(
            serde_json::from_value::<Artifact>(value).expect("back"),
            artifact
        );
    }

    #[test]
    fn events_need_the_keys_of_their_kind() {
        event(
            EventKind::Proceeded,
            json!({"option": "a", "base_sha": "s"}),
        )
        .validate()
        .expect("valid");
        event(EventKind::Withdrawn, json!({}))
            .validate()
            .expect("valid");
        let error = event(EventKind::Proceeded, json!({"option": "a"}))
            .validate()
            .expect_err("lacks base_sha");
        assert!(error.0.contains("base_sha"), "{error}");
        assert!(event(EventKind::Parked, json!([])).validate().is_err());
        assert!(
            event(EventKind::Applied, json!({"outcome": "undone"}))
                .validate()
                .is_err()
        );
        for outcome in OUTCOMES {
            event(EventKind::Applied, json!({ "outcome": outcome }))
                .validate()
                .expect("valid");
        }
        let mut bad = event(EventKind::Withdrawn, json!({}));
        bad.by = "agent".to_owned();
        assert!(bad.validate().is_err());
        bad.by = "track:T6".to_owned();
        bad.validate().expect("a track may write");
    }

    #[test]
    fn an_event_round_trips() {
        let original = event(
            EventKind::Reclassified,
            json!({"from": "two_way", "to": "one_way", "reasons": ["dep.manifest"]}),
        );
        let bytes = original.encode().expect("valid");
        assert_eq!(Event::decode(&bytes).expect("decodes"), original);
        let value: Value = serde_json::from_slice(&bytes).expect("json");
        let keys: Vec<&str> = value
            .as_object()
            .expect("object")
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            keys,
            ["schema_version", "decision", "kind", "at", "by", "data"]
        );
    }

    #[test]
    fn an_answer_round_trips_and_checks_its_limits() {
        let mut original = answer();
        original.signature = Some(Signature {
            payload_type: "application/vnd.hex.consent.v1+json".to_owned(),
            kid: "k".to_owned(),
            record_id: original.decision.clone(),
            envelope_sha256: "0".repeat(64),
        });
        original.origin.surface = Surface::Console;
        original.origin.server_id = Some("s".to_owned());
        original.origin.epoch = Some(ulid::next());
        let bytes = original.encode().expect("valid");
        let back = Answer::decode(&bytes).expect("decodes");
        assert_eq!(back, original);
        assert_eq!(back.encode().expect("valid"), bytes);
        let mut long_quote = answer();
        long_quote.quote = Some("x".repeat(501));
        assert!(long_quote.validate().is_err());
        long_quote.quote = Some("x".repeat(500));
        long_quote.validate().expect("500 fit");
        let mut long_note = answer();
        long_note.note = Some("x".repeat(2_001));
        assert!(long_note.validate().is_err());
        let mut bad_key = answer();
        bad_key.option = "z".to_owned();
        assert!(bad_key.validate().is_err());
        let mut link = answer();
        link.credential = Credential::Link;
        assert!(link.validate().is_err());
    }

    #[test]
    fn as_str_matches_the_serialised_name() {
        fn name<T: Serialize>(value: T) -> String {
            serde_json::to_value(value)
                .ok()
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_default()
        }
        for credential in [
            Credential::Typed,
            Credential::Paired,
            Credential::Signed,
            Credential::Link,
        ] {
            assert_eq!(credential.as_str(), name(credential));
        }
        for via in [Via::Trailer, Via::Path, Via::Symbol] {
            assert_eq!(via.as_str(), name(via));
        }
        for kind in [
            EventKind::Proceeded,
            EventKind::Parked,
            EventKind::Reclassified,
            EventKind::Frozen,
            EventKind::Escalated,
            EventKind::Reverted,
            EventKind::Applied,
            EventKind::Withdrawn,
            EventKind::Proposal,
        ] {
            assert_eq!(kind.as_str(), name(kind));
        }
    }

    #[test]
    fn the_folded_view_flattens_the_question() {
        let folded = Folded {
            question: question(),
            state: State::Assumed,
            overdue: false,
            answer: None,
            proposals: Vec::new(),
            events: Vec::new(),
            ledger: vec![LedgerRow {
                sha: "abc".to_owned(),
                branch: "b".to_owned(),
                via: Via::Trailer,
                pushed: false,
                merged: false,
            }],
            notes: Vec::new(),
        };
        let value = serde_json::to_value(&folded).expect("json");
        assert_eq!(value["schema_version"], 1);
        assert_eq!(value["state"], "assumed");
        assert_eq!(value["ledger"][0]["via"], "trailer");
        assert!(value.get("answer").is_none() && value.get("notes").is_none());
    }
}
