//! The transcript JSONL reader: finds `<projects>/<slug>/<session-id>.jsonl`,
//! lists the turns and counts marker occurrences in a turn's context.
//!
//! A line is `{"type": "user"|"assistant"|"system"|"attachment"|..., "message":
//! {"role", "content": <string> | [<block>]}, "uuid", "timestamp", ...}`. A
//! turn opens at a `user` line that carries a prompt (a string, or a `text`
//! block) and holds every line up to the next such line, so tool results,
//! hook attachments and assistant lines belong to the prompt that caused
//! them. Nothing here keeps text: a probe records marker counts and ids only.

#![expect(
    dead_code,
    reason = "the probe pipelines that read a session call the rest"
)]

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::Value;

/// Top-level keys that hold ids and metadata: a marker never lives there, and
/// an id that happens to equal one must not count as context.
const METADATA_KEYS: [&str; 12] = [
    "uuid",
    "parentUuid",
    "sessionId",
    "session_id",
    "timestamp",
    "cwd",
    "version",
    "gitBranch",
    "requestId",
    "type",
    "userType",
    "entrypoint",
];

/// The directory name the client gives a project: every character of the
/// absolute path that is not an ASCII letter or digit becomes `-`.
pub(crate) fn project_slug(cwd: &Path) -> String {
    cwd.to_string_lossy()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

/// `~/.claude/projects`, or `None` without a home directory.
pub(crate) fn default_projects_root() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".claude/projects"))
}

/// The transcript of `session_id` for a session started in `cwd`.
///
/// Looks in the slug directory first (the symlink-resolved path, then the
/// path as given). When neither holds the file, for a path the client
/// shortens or hashes, it checks only whether `<id>.jsonl` exists in each
/// sibling directory; no other file is opened.
pub(crate) fn find_transcript(
    projects_root: &Path,
    cwd: &Path,
    session_id: &str,
) -> Option<PathBuf> {
    let name = format!("{session_id}.jsonl");
    let resolved = fs::canonicalize(cwd).unwrap_or_else(|_| cwd.to_path_buf());
    let direct = [resolved, cwd.to_path_buf()]
        .iter()
        .map(|dir| projects_root.join(project_slug(dir)).join(&name))
        .find(|file| file.is_file());
    direct.or_else(|| {
        fs::read_dir(projects_root)
            .ok()?
            .filter_map(Result::ok)
            .map(|entry| entry.path().join(&name))
            .find(|file| file.is_file())
    })
}

/// One transcript line, parsed.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Line {
    pub(crate) kind: String,
    value: Value,
}

impl Line {
    /// The strings of this line that make up what the model saw or said:
    /// every string value, except under a metadata key at the top level.
    fn strings(&self) -> Vec<&str> {
        fn walk<'a>(value: &'a Value, out: &mut Vec<&'a str>) {
            match value {
                Value::String(text) => out.push(text),
                Value::Array(items) => items.iter().for_each(|item| walk(item, out)),
                Value::Object(map) => map.values().for_each(|item| walk(item, out)),
                _ => {}
            }
        }
        let mut out = Vec::new();
        if let Value::Object(map) = &self.value {
            for (key, item) in map {
                if !METADATA_KEYS.contains(&key.as_str()) {
                    walk(item, &mut out);
                }
            }
        }
        out
    }

    /// The prompt text when this line opens a turn: a `user` line whose
    /// content is a string or holds a `text` block. `None` for a tool result
    /// or a meta line (`isMeta`, e.g. a caveat the client injects).
    fn prompt(&self) -> Option<String> {
        if self.kind != "user" || self.value.get("isMeta").and_then(Value::as_bool) == Some(true) {
            return None;
        }
        match self.value.pointer("/message/content")? {
            Value::String(text) => Some(text.clone()),
            Value::Array(blocks) => {
                let texts: Vec<&str> = blocks
                    .iter()
                    .filter(|block| block.get("type").and_then(Value::as_str) == Some("text"))
                    .filter_map(|block| block.get("text").and_then(Value::as_str))
                    .collect();
                (!texts.is_empty()).then(|| texts.join("\n"))
            }
            _ => None,
        }
    }
}

/// One prompt and everything the session did until the next prompt.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Turn {
    /// Zero-based position among the transcript's turns.
    pub(crate) index: usize,
    prompt: String,
    pub(crate) lines: Vec<Line>,
}

impl Turn {
    /// Occurrences of `marker` in this turn's context: the prompt, assistant
    /// text and thinking, tool calls and results, and attachments. Counted
    /// per string, so a marker split across two strings does not count.
    pub(crate) fn count(&self, marker: &str) -> usize {
        if marker.is_empty() {
            return 0;
        }
        self.lines
            .iter()
            .flat_map(Line::strings)
            .map(|text| text.matches(marker).count())
            .sum()
    }

    pub(crate) fn contains(&self, marker: &str) -> bool {
        self.count(marker) > 0
    }

    /// The prompt, for matching a turn to the probe script that sent it.
    pub(crate) fn prompt(&self) -> &str {
        &self.prompt
    }

    /// The `tool_use` names of this turn, in order.
    pub(crate) fn tool_uses(&self) -> Vec<String> {
        self.lines
            .iter()
            .filter(|line| line.kind == "assistant")
            .filter_map(|line| line.value.pointer("/message/content")?.as_array())
            .flatten()
            .filter(|block| block.get("type").and_then(Value::as_str) == Some("tool_use"))
            .filter_map(|block| block.get("name").and_then(Value::as_str).map(str::to_owned))
            .collect()
    }
}

/// A parsed transcript.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Transcript {
    /// Lines before the first prompt (session summaries, snapshots).
    pub(crate) preamble: Vec<Line>,
    pub(crate) turns: Vec<Turn>,
    /// Lines that were not JSON; a half-written last line is expected while
    /// the session runs.
    pub(crate) skipped: usize,
}

impl Transcript {
    pub(crate) fn parse(text: &str) -> Self {
        let mut transcript = Self::default();
        for raw in text.lines().filter(|raw| !raw.trim().is_empty()) {
            let Ok(value) = serde_json::from_str::<Value>(raw) else {
                transcript.skipped += 1;
                continue;
            };
            let kind = value
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            let line = Line { kind, value };
            if let Some(prompt) = line.prompt() {
                let index = transcript.turns.len();
                transcript.turns.push(Turn {
                    index,
                    prompt,
                    lines: vec![line],
                });
            } else if let Some(turn) = transcript.turns.last_mut() {
                turn.lines.push(line);
            } else {
                transcript.preamble.push(line);
            }
        }
        transcript
    }

    /// Reads and parses a transcript file.
    ///
    /// # Errors
    ///
    /// The file could not be read.
    pub(crate) fn read(file: &Path) -> io::Result<Self> {
        Ok(Self::parse(&String::from_utf8_lossy(&fs::read(file)?)))
    }

    /// The first turn that holds `marker`.
    pub(crate) fn find_marker(&self, marker: &str) -> Option<&Turn> {
        self.turns.iter().find(|turn| turn.contains(marker))
    }

    /// Occurrences of `marker` in every turn, as `(turn index, count)`, for
    /// the turns that hold it.
    pub(crate) fn marker_counts(&self, marker: &str) -> Vec<(usize, usize)> {
        self.turns
            .iter()
            .map(|turn| (turn.index, turn.count(marker)))
            .filter(|(_, count)| *count > 0)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Hand-written from the transcript format; ids and text are invented.
    const SNAPSHOT: &str = r#"{"type":"file-history-snapshot","messageId":"m0","snapshot":{}}"#;
    const PROMPT_1: &str = r#"{"type":"user","uuid":"u1","sessionId":"S","timestamp":"2026-12-05T10:00:00Z","message":{"role":"user","content":"say ALPHA-1 once"}}"#;
    const REPLY_1: &str = r#"{"type":"assistant","uuid":"a1","parentUuid":"u1","message":{"role":"assistant","content":[{"type":"thinking","thinking":"ALPHA-1 it is"},{"type":"text","text":"ALPHA-1"},{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"echo ALPHA-1"}}]}}"#;
    const RESULT_1: &str = r#"{"type":"user","uuid":"u2","parentUuid":"a1","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","content":"ALPHA-1\n"}]}}"#;
    const HOOK_1: &str = r#"{"type":"attachment","uuid":"h1","attachment":{"type":"hook_success","content":"ALPHA-1 seen by hook"}}"#;
    const META: &str = r#"{"type":"user","uuid":"u3","isMeta":true,"message":{"role":"user","content":"caveat: ALPHA-1 is local"}}"#;
    const PROMPT_2: &str = r#"{"type":"user","uuid":"u4","message":{"role":"user","content":[{"type":"text","text":"now BETA-2"}]}}"#;
    const REPLY_2: &str = r#"{"type":"assistant","uuid":"a2","message":{"role":"assistant","content":[{"type":"text","text":"done"}]}}"#;

    fn sample() -> Transcript {
        Transcript::parse(
            &[
                SNAPSHOT, PROMPT_1, REPLY_1, RESULT_1, HOOK_1, META, PROMPT_2, REPLY_2,
            ]
            .join("\n"),
        )
    }

    #[test]
    fn a_prompt_opens_a_turn_and_results_stay_in_it() {
        let transcript = sample();
        assert_eq!(transcript.turns.len(), 2);
        assert_eq!(transcript.preamble.len(), 1);
        assert_eq!(transcript.turns[0].prompt(), "say ALPHA-1 once");
        assert_eq!(transcript.turns[0].lines.len(), 5);
        assert_eq!(transcript.turns[1].prompt(), "now BETA-2");
        assert_eq!(transcript.turns[1].lines.len(), 2);
    }

    #[test]
    fn markers_are_counted_across_the_whole_turn() {
        let transcript = sample();
        // prompt, thinking, text, tool input, tool result, hook, meta caveat
        assert_eq!(transcript.turns[0].count("ALPHA-1"), 7);
        assert_eq!(transcript.turns[1].count("ALPHA-1"), 0);
        assert_eq!(transcript.marker_counts("ALPHA-1"), [(0, 7)]);
        assert_eq!(transcript.marker_counts("BETA-2"), [(1, 1)]);
    }

    #[test]
    fn find_marker_returns_the_first_turn_that_holds_it() {
        let transcript = sample();
        assert_eq!(transcript.find_marker("BETA-2").map(|t| t.index), Some(1));
        assert!(transcript.find_marker("GAMMA-3").is_none());
        assert_eq!(transcript.turns[0].count(""), 0);
    }

    #[test]
    fn ids_and_metadata_are_not_context() {
        let transcript = sample();
        assert_eq!(transcript.turns[0].count("u1"), 0);
        assert_eq!(transcript.turns[0].count("2026-12-05"), 0);
    }

    #[test]
    fn tool_uses_come_from_assistant_lines_only() {
        assert_eq!(sample().turns[0].tool_uses(), ["Bash"]);
        assert_eq!(sample().turns[1].tool_uses().len(), 0);
    }

    #[test]
    fn a_half_written_line_is_skipped_not_fatal() {
        let transcript = Transcript::parse(&format!("{PROMPT_1}\n{{\"type\":\"assis"));
        assert_eq!(transcript.turns.len(), 1);
        assert_eq!(transcript.skipped, 1);
    }

    #[test]
    fn the_slug_replaces_every_non_alphanumeric_character() {
        assert_eq!(
            project_slug(Path::new("/home/mherwig/dev/grimoire-rs/grimoire")),
            "-home-mherwig-dev-grimoire-rs-grimoire"
        );
        assert_eq!(
            project_slug(Path::new("/home/mherwig/.claude-disk-cleanup")),
            "-home-mherwig--claude-disk-cleanup"
        );
    }

    #[test]
    fn the_transcript_is_found_by_slug_then_by_scan() {
        let root = tempfile::tempdir().unwrap();
        let cwd = root.path().join("work/proj.1");
        fs::create_dir_all(&cwd).unwrap();
        let projects = root.path().join("projects");
        let id = "0b1c2d3e-0000-4000-8000-000000000001";
        assert!(find_transcript(&projects, &cwd, id).is_none());

        let slug_dir = projects.join(project_slug(&fs::canonicalize(&cwd).unwrap()));
        fs::create_dir_all(&slug_dir).unwrap();
        fs::write(slug_dir.join(format!("{id}.jsonl")), PROMPT_1).unwrap();
        assert_eq!(
            find_transcript(&projects, &cwd, id),
            Some(slug_dir.join(format!("{id}.jsonl")))
        );

        let other = "0b1c2d3e-0000-4000-8000-000000000002";
        let hashed = projects.join("very-long-path-hashed");
        fs::create_dir_all(&hashed).unwrap();
        fs::write(hashed.join(format!("{other}.jsonl")), PROMPT_2).unwrap();
        assert_eq!(
            find_transcript(&projects, &cwd, other),
            Some(hashed.join(format!("{other}.jsonl")))
        );
        let read = Transcript::read(&hashed.join(format!("{other}.jsonl"))).unwrap();
        assert_eq!(read.turns.len(), 1);
    }
}
