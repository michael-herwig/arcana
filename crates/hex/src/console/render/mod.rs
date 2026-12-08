//! Rendering a record: the directive layer over comrak's AST, the allowlist
//! walker that writes the HTML, link and anchor-id rules, and the `hex lint`
//! command. Output is server HTML only; nothing from a record reaches a page
//! unescaped.

mod blocks;
mod choice;
mod chosen;
mod code;
mod decision;
mod derive;
mod directive;
mod highlight;
mod ids;
mod langs;
mod links;
mod review;
mod rules;
mod tradeoffs;
mod walk;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use comrak::{Arena, parse_document};
use serde::Serialize;

use super::model::{Finding, Severity};

pub(crate) use chosen::{Chosen, OptionRef, chosen_option, names, resolve_chosen};
pub use code::lines_of_span;
pub use decision::{Card, card};
#[cfg(test)]
pub(crate) use derive::parse_runs;
pub(crate) use derive::{
    Contract, Derived, parse_shared as parse_derived, render as render_derived, strip_html,
    tab_stop, tag_source,
};
pub(crate) use highlight::warm_up;
#[cfg(test)]
pub(crate) use highlight::warmed;
pub use ids::{Part, TargetKind};
pub(crate) use ids::{Spec, Targets};
pub(crate) use ids::{slug, valid_key};
pub use review::{Doc, Entry, doc_of};
pub(crate) use walk::{esc, push_esc, put};

/// What the renderer needs to know about the record it renders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderCtx {
    /// Repo-relative path of the record; relative links resolve against its directory.
    pub record: String,
    /// The worktree root, so a sourced `decision` can read its queue record
    /// and the version of the record it asked about; `None` renders the
    /// directive as one line.
    pub root: Option<PathBuf>,
}

impl RenderCtx {
    /// A context for the record at `record`.
    #[must_use]
    pub fn new(record: impl Into<String>) -> Self {
        Self {
            record: record.into(),
            root: None,
        }
    }

    /// This context with the worktree `root` set.
    #[must_use]
    pub fn with_root(mut self, root: impl Into<PathBuf>) -> Self {
        self.root = Some(root.into());
        self
    }
}

/// One top-level block of a rendered record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Block {
    /// The block key: the anchor id, else a hash of the source span.
    pub key: String,
    /// The block's server HTML.
    pub html: String,
    /// The text of the block's text nodes in document order, for anchoring.
    pub text_nodes: Vec<String>,
    /// Byte range of the block in the source.
    pub source_span: (usize, usize),
}

/// A heading with its anchor id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Heading {
    /// 1 to 6.
    pub level: u8,
    /// The anchor id.
    pub id: String,
    /// The heading text.
    pub text: String,
}

/// A rendered record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Rendered {
    /// The top-level blocks in document order.
    pub blocks: Vec<Block>,
    /// The headings, for the contents.
    pub headings: Vec<Heading>,
    /// Directive problems; each is also rendered in place.
    pub findings: Vec<Finding>,
    /// The comment targets the HTML carries as `data-c`, in document order.
    pub parts: Vec<Part>,
    /// A diagram block wrote a stage, so the page loads the diagram assets.
    pub has_diagram: bool,
}

/// A record over this size renders as one `hex-error` (C-3039).
const MAX_RECORD_BYTES: usize = 1 << 20;

/// A render that takes longer ends as one `hex-error` (C-3039). An unoptimised
/// build renders the largest plan in about 480 ms alone, so debug builds get
/// ten times the limit; otherwise a loaded test run times the plan out and the
/// plan view loses its graph.
const RENDER_BUDGET: Duration = if cfg!(debug_assertions) {
    Duration::from_millis(5_000)
} else {
    Duration::from_millis(500)
};

/// Renders `source` to blocks, headings and findings.
#[must_use]
pub fn render_record(source: &str, ctx: &RenderCtx) -> Rendered {
    render_before(source, ctx, Instant::now() + RENDER_BUDGET)
}

/// [`render_record`] with the time limit as a parameter, so a test can pass
/// a deadline that has already gone.
fn render_before(source: &str, ctx: &RenderCtx, deadline: Instant) -> Rendered {
    if source.len() > MAX_RECORD_BYTES {
        return limit_error(
            "record-too-large",
            "This record is over 1 MiB: record too large to show.",
        );
    }
    let arena = Arena::new();
    let root = parse_document(&arena, source, &directive::options());
    let findings = directive::findings_in(root, source, Some(&ctx.record));
    let bound = highlight::bound_to(deadline);
    let walked = walk::walk(root, source, ctx, &findings, deadline);
    drop(bound);
    let Some(walked) = walked else {
        let mut timed_out = limit_error(
            "render-timed-out",
            "This record took over 500 ms: render timed out.",
        );
        timed_out.findings = findings;
        return timed_out;
    };
    Rendered {
        blocks: walked.blocks,
        headings: walked.headings,
        findings,
        parts: walked.parts,
        has_diagram: walked.has_diagram,
    }
}

/// A record shown as the one `hex-error` that names the limit it passed.
fn limit_error(key: &str, message: &str) -> Rendered {
    Rendered {
        blocks: vec![Block {
            key: key.to_owned(),
            html: format!(
                "<hex-error data-block=\"{key}\"><code>{key}</code><p>{message}</p></hex-error>"
            ),
            text_nodes: Vec::new(),
            source_span: (0, 0),
        }],
        headings: Vec::new(),
        findings: Vec::new(),
        parts: Vec::new(),
        has_diagram: false,
    }
}

/// The directive findings of `source`, without rendering it.
#[must_use]
pub fn lint(source: &str) -> Vec<Finding> {
    lint_record(source, None)
}

/// [`lint`] for a record at the repo-relative path `record`, so a relative
/// `%% link` resolves as the render resolves it. `None` judges it from
/// `.agents/plans/`, where text arrives with no path (inline markdown).
#[must_use]
pub fn lint_record(source: &str, record: Option<&str>) -> Vec<Finding> {
    directive::findings_for(source, record)
}

/// What `hex lint` prints and the exit code it ends with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LintOutput {
    /// Standard output.
    pub stdout: String,
    /// 0 clean or warnings only, 1 an error finding, 2 usage.
    pub code: u8,
}

/// The findings of one check, capped at the caller's limit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    /// The first `limit` findings in document order.
    pub findings: Vec<Finding>,
    /// How many findings there are, warnings included.
    pub total: u64,
    /// True when `total` exceeds the findings returned.
    pub truncated: bool,
}

/// Lints `source` and keeps at most `limit` findings; shared by `hex lint`
/// and `hex_record_check`.
#[must_use]
pub fn check(source: &str, limit: usize) -> Check {
    check_record(source, limit, None)
}

/// [`check`] for a record at the repo-relative path `record`.
#[must_use]
pub fn check_record(source: &str, limit: usize, record: Option<&str>) -> Check {
    let mut findings = lint_record(source, record);
    let total = findings.len();
    findings.truncate(limit);
    Check {
        total: total as u64,
        truncated: total > findings.len(),
        findings,
    }
}

/// Drops `.` and folds `..` without touching the filesystem.
fn lexical(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            other => out.push(other),
        }
    }
    out
}

/// Lints the files at `paths` (relative paths resolve against `root`); with
/// `json` it prints one JSON document. An empty list or an unreadable path
/// is a usage error: exit 2, the message on stderr, nothing on stdout.
#[must_use]
pub fn run_lint(root: &Path, paths: &[PathBuf], json: bool) -> LintOutput {
    if paths.is_empty() {
        return usage("usage: hex lint [--json] <path>...");
    }
    let mut files = Vec::with_capacity(paths.len());
    for path in paths {
        let source = match std::fs::read_to_string(root.join(path)) {
            Ok(source) => source,
            Err(error) => {
                return usage(&format!(
                    "hex lint: cannot read {}: {error}\nusage: hex lint [--json] <path>...",
                    path.display()
                ));
            }
        };
        let shown = path.display().to_string();
        // Relative paths resolve against `root`, as the read above does; a
        // record outside the root is judged as with no path.
        let record = lexical(&root.join(path))
            .strip_prefix(lexical(root))
            .ok()
            .map(|rel| rel.to_string_lossy().replace('\\', "/"));
        let mut findings = lint_record(&source, record.as_deref());
        findings.extend(rules::review::env_findings(root, &shown, &source));
        findings.sort_by_key(|f| f.line);
        files.push((shown, findings));
    }
    let total: usize = files.iter().map(|(_, findings)| findings.len()).sum();
    let failing = files.iter().any(|(_, findings)| fails(findings));
    let stdout = if json {
        let files: Vec<_> = files
            .iter()
            .map(|(path, findings)| serde_json::json!({"path": path, "findings": findings}))
            .collect();
        let doc = serde_json::json!({
            "schema_version": super::model::SCHEMA_VERSION,
            "files": files,
            "total": total,
        });
        format!("{doc}\n")
    } else {
        files
            .iter()
            .flat_map(|(path, findings)| {
                findings.iter().map(move |f| {
                    let warning = if f.severity == Severity::Warning {
                        "warning: "
                    } else {
                        ""
                    };
                    format!(
                        "{path}:{}: {}: {warning}{}\n",
                        f.line, f.directive, f.message
                    )
                })
            })
            .collect()
    };
    LintOutput {
        stdout,
        code: u8::from(failing),
    }
}

/// A check fails on an error finding only; warnings are listed and pass.
fn fails(findings: &[Finding]) -> bool {
    findings.iter().any(|f| f.severity == Severity::Error)
}

fn usage(message: &str) -> LintOutput {
    eprintln!("{message}");
    LintOutput {
        stdout: String::new(),
        code: 2,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> RenderCtx {
        RenderCtx::new("docs/a.md")
    }

    #[test]
    fn check_caps_findings_and_reports_the_total() {
        let source = "```hex-nonesuch\n```\n\n```hex-other\n```\n";
        let all = check(source, 50);
        assert_eq!((all.total, all.truncated), (2, false));
        let one = check(source, 1);
        assert_eq!((one.findings.len(), one.total, one.truncated), (1, 2, true));
        assert_eq!(check("# Clean\n", 5).findings, []);
    }

    #[test]
    fn record_check_rule_fields() {
        let bad = "```hex-button {#approve label=x}\n```\n\n```hex-button {#slots label=x}\n```\n\n```hex-nonesuch\n```\n";
        let checked = check(bad, 10);
        let json = serde_json::to_value(&checked.findings).unwrap_or_default();
        assert_eq!(json[0]["rule"], "reserved-id");
        assert_eq!(json[0]["severity"], "error");
        assert_eq!(json[0]["class"], "reserved_id");
        // A finding no rule names has no `rule` and still says `error`.
        assert!(json[1].get("rule").is_none());
        assert_eq!(json[1]["severity"], "error");
        assert_eq!(checked.total, 2);
    }

    #[test]
    fn only_an_error_fails_a_check_and_warnings_count_in_the_total() {
        let warning = Finding {
            severity: Severity::Warning,
            ..Finding::new(
                1,
                "choice",
                crate::console::model::FindingClass::MissingAttribute,
                "x".into(),
            )
        };
        let error = Finding::new(
            2,
            "choice",
            crate::console::model::FindingClass::BadType,
            "y".into(),
        );
        assert!(!fails(&[]));
        assert!(!fails(std::slice::from_ref(&warning)));
        assert!(fails(&[warning, error]));
    }

    #[test]
    fn a_deadline_that_has_passed_ends_in_one_error() {
        let rendered = render_before("# Title\n\nBody.\n", &ctx(), Instant::now());
        assert_eq!(rendered.blocks.len(), 1);
        assert!(
            rendered
                .blocks
                .iter()
                .all(|b| b.html.contains("render timed out"))
        );
    }

    #[test]
    fn an_oversize_record_ends_in_one_error() {
        let big = "x".repeat(MAX_RECORD_BYTES + 1);
        let rendered = render_record(&big, &ctx());
        assert!(
            rendered
                .blocks
                .iter()
                .all(|b| b.html.contains("record too large"))
        );
        assert_eq!(rendered.headings, []);
    }

    #[test]
    fn the_walker_marks_and_keys_blocks() {
        let rendered = render_record("# Title\n\nOne.\n", &ctx());
        let keys: Vec<&str> = rendered.blocks.iter().map(|b| b.key.as_str()).collect();
        assert_eq!(keys.first(), Some(&"title"));
        assert!(
            rendered
                .blocks
                .iter()
                .all(|b| b.html.contains(&format!("data-block=\"{}\"", b.key)))
        );
    }

    #[test]
    fn markup_from_a_record_never_reaches_the_output() {
        let rendered = render_record(
            "<script>x()</script>\n\ntext <b onclick=\"x()\">b</b> [a](javascript:x())\n\n```\n<i>\n```\n",
            &ctx(),
        );
        let html: String = rendered.blocks.iter().map(|b| b.html.as_str()).collect();
        for bad in ["<script", "<b ", "<i>", "javascript:"] {
            assert!(!html.contains(bad), "{bad} in {html}");
        }
    }

    #[test]
    fn plan_ids_cover_steps_tables_and_contracts() {
        let source = "### C-002 Fan-out\n\n| Pipeline | Scope |\n|---|---|\n| P1 | a |\n\n- [ ] **Step P1.1:** Parse.\n";
        let rendered = render_record(source, &ctx());
        let html: String = rendered.blocks.iter().map(|b| b.html.as_str()).collect();
        for id in ["id=\"c-002\"", "id=\"pipe-p1\"", "id=\"step-p1-1\""] {
            assert!(html.contains(id), "{id} in {html}");
        }
    }
}
