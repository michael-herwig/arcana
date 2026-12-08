//! Result types, the atomic writer and the shared helpers of the console probes.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::ser::SerializeMap;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::Value;

/// `schema_version` of both result files.
pub(crate) const SCHEMA_VERSION: u32 = 1;

/// The limit on `ProbeResult::notes`, in characters.
pub(crate) const NOTES_LIMIT: usize = 2_000;

/// The hook events of the console's per-event table, in table order.
pub(crate) const HOOK_EVENTS: [&str; 10] = [
    "SessionStart",
    "UserPromptSubmit",
    "PreToolUse",
    "PostToolUse",
    "PostToolUseFailure",
    "PostToolBatch",
    "Stop",
    "SubagentStart",
    "SubagentStop",
    "Notification",
];

/// How the probe observed its answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Method {
    Headless,
    Tmux,
    Offline,
    Composition,
}

/// What a probe spent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Cost {
    pub(crate) sessions: u32,
    pub(crate) usd_cap: f64,
    pub(crate) wall_s: u64,
}

/// One `results/p-<n>.json`. The field order is the file's key order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct ProbeResult {
    pub(crate) schema_version: u32,
    pub(crate) probe: String,
    pub(crate) question: String,
    pub(crate) client: String,
    pub(crate) client_version: String,
    pub(crate) platform: String,
    pub(crate) run_at: String,
    pub(crate) method: Method,
    pub(crate) runs: u32,
    pub(crate) observations: Value,
    pub(crate) pass: bool,
    pub(crate) decision: String,
    pub(crate) estimate: bool,
    pub(crate) unverified_platforms: Vec<String>,
    pub(crate) cost: Cost,
    pub(crate) notes: String,
}

/// Why `write_result` refused or failed.
#[derive(Debug, thiserror::Error)]
pub(crate) enum WriteError {
    #[error("probe id {0:?} does not match P-<n>, so it names no result file")]
    BadProbe(String),
    #[error("notes hold {0} characters, over the {NOTES_LIMIT} limit")]
    NotesTooLong(usize),
    #[error("cannot encode the result: {0}")]
    Encode(#[from] serde_json::Error),
    #[error("cannot write {}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
}

/// The file name a probe id maps to: `P-7` gives `p-7.json`.
fn file_name(probe: &str) -> Result<String, WriteError> {
    probe
        .strip_prefix("P-")
        .filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        .map(|n| format!("p-{n}.json"))
        .ok_or_else(|| WriteError::BadProbe(probe.to_owned()))
}

/// Write `result` as `<dir>/p-<n>.json`, replacing any previous file atomically.
///
/// The temp file sits in `dir` so the rename never crosses a filesystem; a
/// failed write removes it and leaves the previous result untouched.
///
/// # Errors
///
/// [`WriteError`] when `probe` is not `P-<n>`, `notes` is over the limit, or
/// the file cannot be written.
pub(crate) fn write_result(dir: &Path, result: &ProbeResult) -> Result<PathBuf, WriteError> {
    let name = file_name(&result.probe)?;
    let notes = result.notes.chars().count();
    if notes > NOTES_LIMIT {
        return Err(WriteError::NotesTooLong(notes));
    }
    let mut text = serde_json::to_string_pretty(result)?;
    text.push('\n');
    write_atomic(dir, &name, text.as_bytes())
}

fn write_atomic(dir: &Path, name: &str, bytes: &[u8]) -> Result<PathBuf, WriteError> {
    let target = dir.join(name);
    let temp = dir.join(format!(".{name}.tmp"));
    let io_err = |path: &Path| {
        let path = path.to_path_buf();
        move |source| WriteError::Io { path, source }
    };
    let staged = File::create(&temp)
        .and_then(|mut file| {
            file.write_all(bytes)?;
            file.sync_all()
        })
        .map_err(io_err(&temp));
    let moved = staged.and_then(|()| fs::rename(&temp, &target).map_err(io_err(&target)));
    if let Err(error) = moved {
        // The write already failed; a leftover temp file is the only residue.
        drop(fs::remove_file(&temp));
        return Err(error);
    }
    Ok(target)
}

/// The four idle-wake candidates of `idle-probe.json`, in file order.
pub(crate) const CANDIDATES: [&str; 4] = ["asyncRewake", "wait_call", "socket", "channel"];

/// One candidate's measurement.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Candidate {
    /// One of [`CANDIDATES`].
    pub(crate) name: String,
    pub(crate) pass: bool,
    pub(crate) runs: u32,
    pub(crate) wakes: u32,
    pub(crate) latency_ms_p95: Option<f64>,
    pub(crate) notes: String,
}

/// The candidate's body in the file, where its name is the key.
#[derive(Serialize)]
struct CandidateBody<'a> {
    pass: bool,
    runs: u32,
    wakes: u32,
    latency_ms_p95: Option<f64>,
    notes: &'a str,
}

fn serialize_candidates<S: Serializer>(
    candidates: &[Candidate],
    serializer: S,
) -> Result<S::Ok, S::Error> {
    let mut map = serializer.serialize_map(Some(CANDIDATES.len()))?;
    for name in CANDIDATES {
        let body = match candidates.iter().find(|c| c.name == name) {
            Some(c) => CandidateBody {
                pass: c.pass,
                runs: c.runs,
                wakes: c.wakes,
                latency_ms_p95: c.latency_ms_p95,
                notes: &c.notes,
            },
            // The schema requires all four keys; a candidate nobody ran is a recorded non-pass.
            None => CandidateBody {
                pass: false,
                runs: 0,
                wakes: 0,
                latency_ms_p95: None,
                notes: "not run",
            },
        };
        map.serialize_entry(name, &body)?;
    }
    map.end()
}

/// `crates/hex/data/idle-probe.json`, whose shape the console record fixes.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct IdleProbe {
    pub(crate) schema_version: u32,
    pub(crate) client: String,
    pub(crate) client_version: String,
    pub(crate) platform: String,
    pub(crate) run_at: String,
    #[serde(serialize_with = "serialize_candidates")]
    pub(crate) candidates: Vec<Candidate>,
    pub(crate) chosen: String,
}

impl IdleProbe {
    /// Build the file value; `chosen` always comes from [`chosen`].
    pub(crate) fn new(
        client_version: String,
        platform: String,
        run_at: String,
        candidates: Vec<Candidate>,
    ) -> Self {
        let chosen = chosen(&candidates).to_owned();
        Self {
            schema_version: SCHEMA_VERSION,
            client: "claude-code".to_owned(),
            client_version,
            platform,
            run_at,
            candidates,
            chosen,
        }
    }
}

/// The idle rung to build: `asyncRewake` when it passes, else `wait_call`
/// when it passes, else `none`. `socket` and `channel` are probed, never
/// chosen; a missing candidate counts as not passed.
pub(crate) fn chosen(candidates: &[Candidate]) -> &'static str {
    let passes = |name: &str| candidates.iter().any(|c| c.name == name && c.pass);
    if passes("asyncRewake") {
        "asyncRewake"
    } else if passes("wait_call") {
        "wait_call"
    } else {
        "none"
    }
}

/// p50, p95 and p99 of a sample, by nearest rank.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub(crate) struct Percentiles {
    pub(crate) p50: f64,
    pub(crate) p95: f64,
    pub(crate) p99: f64,
}

/// Nearest-rank percentile: the value at rank `ceil(p / 100 * n)`, 1-based.
/// `None` for an empty sample.
pub(crate) fn percentile(values: &[f64], p: usize) -> Option<f64> {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let rank = (p * sorted.len()).div_ceil(100).max(1);
    sorted.get(rank - 1).copied()
}

/// [`percentile`] at 50, 95 and 99; `None` for an empty sample.
pub(crate) fn percentiles(values: &[f64]) -> Option<Percentiles> {
    Some(Percentiles {
        p50: percentile(values, 50)?,
        p95: percentile(values, 95)?,
        p99: percentile(values, 99)?,
    })
}

/// The transport decision of P-7 and P-5.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Transport {
    McpTool,
    Command,
}

impl Transport {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::McpTool => "mcp_tool",
            Self::Command => "command",
        }
    }
}
