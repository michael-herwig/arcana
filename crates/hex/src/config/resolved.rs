//! `resolve`: the block of `hex.md` read into every setting with its source,
//! the warnings and announcements met on the way, and the model classes.

use std::collections::HashMap;
use std::path::Path;

use serde_json::{Map, Value, json};

use super::block::{Block, Reason, block};
use super::ctx::{Entry, Resolver, Values, Warn};
use super::int::Int;
use super::json::{dumps, to_json};
use super::md::MODEL_EXAMPLE;
use super::tree::{MapNode, Node, is_empty_value};
use super::vocab::{
    CLASSES, DOORS_KEY, READER_VERSION, Source, TOP_KEYS, default_effort, schema, written_version,
};
use super::yaml::{Yaml, parse_yaml};
use super::{rules, sections, tiers, tree};
use crate::py::universal_newlines;
use crate::state::memory::MEMORY;

/// What `config resolve` found.
#[derive(Debug)]
pub(crate) struct Resolved {
    /// `hex.md` as a path relative to the root, `None` when the file is absent.
    pub(crate) memory: Option<String>,
    /// `absent`, `present` or `unparseable`.
    pub(crate) block: &'static str,
    pub(super) ctx: Resolver,
}

/// A model class resolved to a model name and spawn effort.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Class {
    pub(crate) name: &'static str,
    pub(crate) model: Option<String>,
    pub(crate) effort: String,
    /// `block`, `example` or `none`.
    pub(crate) source: &'static str,
    pub(crate) line: Option<usize>,
}

impl Resolved {
    /// Every setting by dotted key.
    #[must_use]
    pub(crate) fn values(&self) -> &Values {
        &self.ctx.values
    }

    /// The vocabulary the block says it was written in.
    #[must_use]
    pub(crate) fn written(&self) -> Option<&Int> {
        self.ctx.written.as_ref()
    }

    #[must_use]
    pub(crate) fn warnings(&self) -> &[Warn] {
        &self.ctx.warnings
    }

    /// The model class table of this resolution.
    #[must_use]
    pub(crate) fn classes(&self) -> Vec<Class> {
        classes(&self.ctx.values)
    }

    /// The envelope of `config resolve`.
    #[must_use]
    pub(crate) fn to_json(&self) -> Map<String, Value> {
        let values: Map<String, Value> = self
            .ctx
            .values
            .iter()
            .map(|(key, e)| (key.to_string(), entry_json(e)))
            .collect();
        let warnings: Vec<Value> = self
            .ctx
            .warnings
            .iter()
            .map(|w| {
                json!({"key": w.key, "line": w.line, "message": w.message,
                       "check": w.check, "level": w.level.as_str()})
            })
            .collect();
        let classes: Map<String, Value> = self
            .classes()
            .into_iter()
            .map(|c| {
                (
                    c.name.to_string(),
                    json!({"model": c.model, "effort": c.effort, "source": c.source, "line": c.line}),
                )
            })
            .collect();
        let mut out = Map::new();
        out.insert("ok".into(), json!(true));
        out.insert("command".into(), json!("config resolve"));
        out.insert("memory".into(), json!(self.memory));
        out.insert("block".into(), json!(self.block));
        out.insert(
            "vocabulary".into(),
            json!({"written": self.written().map(Int::to_json), "reader": READER_VERSION}),
        );
        out.insert("values".into(), Value::Object(values));
        out.insert("warnings".into(), Value::Array(warnings));
        out.insert("announcements".into(), json!(self.ctx.announcements));
        out.insert("classes".into(), Value::Object(classes));
        out
    }

    /// Python's `format_resolve`: the text lines of `config resolve`.
    #[must_use]
    pub(crate) fn lines(&self) -> Vec<String> {
        let written = match self.written() {
            Some(n) if n.cmp_i64(0) != std::cmp::Ordering::Equal => n.to_string(),
            _ => "?".to_string(),
        };
        let mut out = vec![format!(
            "config: memory {}, block {} (written v{written}, reader v{READER_VERSION})",
            self.memory.as_deref().unwrap_or("-"),
            self.block
        )];
        let mut sorted: Vec<_> = self.ctx.values.iter().collect();
        sorted.sort_by(|a, b| a.0.cmp(b.0));
        for (key, e) in sorted {
            if e.source != Source::Default {
                let line = e
                    .line
                    .filter(|&l| l != 0)
                    .map_or(String::new(), |l| format!(", line {l}"));
                out.push(format!(
                    "  {key} = {} ({}{line})",
                    dumps(&e.value),
                    e.source.as_str()
                ));
            }
        }
        out.extend(
            self.ctx
                .warnings
                .iter()
                .map(|w| format!("  warning: [{}] {}", w.check, w.message)),
        );
        out.extend(
            self.ctx
                .announcements
                .iter()
                .map(|a| format!("  note: {a}")),
        );
        out
    }
}

fn entry_json(e: &Entry) -> Value {
    json!({"value": to_json(&e.value), "source": e.source.as_str(), "line": e.line, "note": e.note})
}

/// Python's `classes(values)`: each class's model and effort, from the block, else the `models.md` example.
#[must_use]
pub(crate) fn classes(values: &Values) -> Vec<Class> {
    CLASSES
        .iter()
        .map(|&name| {
            let (model, effort) = MODEL_EXAMPLE
                .get(name)
                .map_or((None, None), |(m, e)| (Some(m.clone()), e.clone()));
            let mut class = Class {
                name,
                source: if model.is_some() { "example" } else { "none" },
                model,
                effort: effort
                    .or_else(|| default_effort(name).map(str::to_string))
                    .unwrap_or_default(),
                line: None,
            };
            if let Some(entry) = values.get(&format!("models.{name}"))
                && entry.source != Source::Default
                && let Yaml::Str(model) = &entry.value
                && !model.is_empty()
            {
                class.model = Some(model.clone());
                class.source = "block";
                class.line = entry.line;
            }
            class
        })
        .collect()
}

/// Python's `_read_memory`: `hex.md` with invalid UTF-8 replaced and line ends normalised.
fn read_memory(root: &Path) -> Option<String> {
    let path = root.join(MEMORY);
    if !path.is_file() {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    Some(universal_newlines(&String::from_utf8_lossy(&bytes)))
}

/// Python's `_interpret`: the unknown keys, then each section in reading order.
fn interpret(ctx: &mut Resolver, mut tree: MapNode, legacy: &HashMap<String, String>) {
    for key in [
        "models",
        "finder",
        "limits",
        "perspectives",
        "tiers",
        "workflows",
    ] {
        // `limits: {}` or an empty `limits:` is an empty map, not an error
        if matches!(tree.get(key), Some(Node::Leaf(l)) if is_empty_value(&l.value)) {
            tree.set(key, Node::Map(MapNode::new(None)));
        }
    }
    for (key, node) in tree.iter() {
        if key == DOORS_KEY {
            continue;
        }
        if !TOP_KEYS.contains(&key) {
            ctx.unknown(&[key.to_string()], node, &TOP_KEYS, "top-level");
        } else if let Some(valid) = schema(key)
            && let Node::Map(map) = node
        {
            for (inner, n2) in map.iter() {
                if !(valid.contains(&inner) || key == "models" && legacy.contains_key(inner)) {
                    ctx.unknown(
                        &[key.to_string(), inner.to_string()],
                        n2,
                        valid,
                        &format!("'{key}'"),
                    );
                }
            }
        }
    }
    // workflows first: its valid forks are the phase index of always[].phase and counts
    if let Some(n) = tree.get("workflows") {
        tiers::workflows(ctx, n);
    }
    if let Some(n) = tree.get("models") {
        sections::models(ctx, n, legacy);
    }
    if let Some(n) = tree.get("limits") {
        sections::limits(ctx, n);
    }
    if let Some(n) = tree.get("adversary") {
        sections::adversary(ctx, n);
    }
    if let Some(n) = tree.get("finder") {
        sections::finder(ctx, n);
    }
    if let Some(n) = tree.get("perspectives") {
        rules::perspectives(ctx, n);
    }
    if let Some(n) = tree.get("research-axes") {
        sections::research_axes(ctx, n);
    }
    if let Some(n) = tree.get("tiers") {
        tiers::tiers(ctx, n);
    }
    if let Some(n) = tree.get(DOORS_KEY) {
        sections::one_way_doors(ctx, n);
    }
}

/// Python's `_run`: reads `text` (the memory file, `None` when absent) as the config block of `root`.
#[must_use]
pub(super) fn analyse(root: &Path, text: Option<&str>, memory: Option<String>) -> Resolved {
    let found = text.map_or(Block::Absent(Reason::NoSection), block);
    let (state, body) = match &found {
        Block::Present { text, line } => ("present", Some((text.as_str(), *line))),
        Block::Absent(_) => ("absent", None),
    };
    let written = body.and_then(|(t, _)| written_version(t));
    let mut ctx = Resolver::new(root, written);
    let mut block = state;
    if let Some((body, line)) = body {
        match parse_yaml(body, line - 1) {
            Ok(parsed) => {
                ctx.lines.clone_from(&parsed.lines);
                let built = tree::build(&mut ctx, &parsed.data, &parsed.lines, &parsed.dups);
                interpret(&mut ctx, built.tree, &built.legacy_models);
            }
            Err(e) => {
                block = "unparseable";
                ctx.warn(
                    "config-yaml",
                    "(block)",
                    Some(e.line),
                    format!(
                        "Error: the config block is not parseable (line {}: {}). Fix: use only the shipped vocabulary's YAML subset; the whole block was skipped.",
                        e.line, e.message
                    ),
                    super::ctx::Level::Error,
                );
                ctx.announcements.push(format!(
                    "hex.md config block skipped (unparseable at line {}: {}); shipped defaults apply.",
                    e.line, e.message
                ));
            }
        }
    }
    Resolved { memory, block, ctx }
}

/// Python's `resolve(root)`: every setting of the project's `hex.md`, with defaults for the rest. Never writes.
#[must_use]
pub(crate) fn resolve(root: &Path) -> Resolved {
    let text = read_memory(root);
    let memory = text.as_ref().map(|_| MEMORY.to_string());
    analyse(root, text.as_deref(), memory)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(yaml: &str) -> Resolved {
        let md = format!("# hex\n\n## Preferences\n\n```yaml\n{yaml}\n```\n");
        analyse(
            Path::new("/nonexistent-hex-selftest"),
            Some(&md),
            Some("x".into()),
        )
    }

    #[test]
    fn a_ceiling_clamps_and_announces() {
        let r = run("limits:\n  loop-rounds: 9");
        let e = r
            .values()
            .get("limits.loop-rounds")
            .map(|e| (e.value.py_str(), e.source, e.line));
        assert_eq!(e, Some(("2".to_string(), Source::Clamped, Some(7))));
        assert_eq!(
            r.ctx.announcements,
            ["loop rounds 2 (clamped from 9 \u{b7} hex.md preference)"]
        );
        assert_eq!(r.warnings().len(), 1);
    }

    #[test]
    fn defaults_and_classes_without_a_block() {
        let r = resolve(Path::new("/nonexistent-hex-selftest"));
        assert_eq!((r.block, r.memory.as_deref()), ("absent", None));
        let max = r
            .values()
            .get("limits.max-workers")
            .map(|e| e.value.py_str());
        assert_eq!(max.as_deref(), Some("auto"));
        let classes = r.classes();
        let high = classes
            .iter()
            .find(|c| c.name == "standard-high")
            .map(|c| c.effort.as_str());
        assert_eq!(high, Some("high"));
        assert!(
            classes
                .iter()
                .all(|c| c.model.is_some() && c.source == "example")
        );
        assert_eq!(
            r.lines(),
            ["config: memory -, block absent (written v?, reader v7)"]
        );
    }

    #[test]
    fn a_flow_map_skips_the_whole_block() {
        let r = run("limits: {a: 1}");
        assert_eq!(r.block, "unparseable");
        assert_eq!(r.warnings().first().map(|w| w.check), Some("config-yaml"));
        assert_eq!(r.ctx.announcements.len(), 1);
    }

    #[test]
    fn unknown_keys_suggest_the_near_miss() {
        let r = run("limit:\n  loop-rounds: 1\nlimits:\n  max-worker: 3");
        let messages: Vec<&str> = r.warnings().iter().map(|w| w.message.as_str()).collect();
        assert!(
            messages
                .iter()
                .any(|m| m.contains("did you mean 'limits.loop-rounds'?")),
            "{messages:?}"
        );
        assert!(
            messages
                .iter()
                .any(|m| m.contains("did you mean 'limits.max-workers'?")),
            "{messages:?}"
        );
    }

    #[test]
    fn memory_is_read_with_replacement_and_newlines() {
        let dir = tempfile::tempdir().expect("tempdir");
        let memory = dir.path().join(MEMORY);
        std::fs::create_dir_all(memory.parent().expect("parent")).expect("mkdir");
        std::fs::write(
            &memory,
            b"## Preferences\r\n\r\n```yaml\rmodels:\n  deep: x\xff\n```\n",
        )
        .expect("write");
        let r = resolve(dir.path());
        assert_eq!(r.block, "present");
        let deep = r.values().get("models.deep").map(|e| e.value.py_str());
        assert_eq!(deep.as_deref(), Some("x\u{fffd}"));
    }
}
