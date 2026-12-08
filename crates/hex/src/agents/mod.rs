//! `hex agents`: worker agent definitions generated from the role files.
//!
//! The role text has one source, the first fenced block of
//! `hex-core/references/workers/<role>.md`. `render` turns it into
//! `hex-<role>.md`; a spawn uses the definition as its agent type only when an
//! installed copy is current.

use std::fs;
use std::path::{Path, PathBuf};

use clap::{Args as ClapArgs, Subcommand};
use serde_json::{Map, Value, json};

use crate::cli::Ctx;
use crate::embedded;
use crate::envelope::Outcome;
use crate::invocation;
use crate::py::{is_py_space, py_split, py_strip, re, read_text, universal_newlines};

/// Arguments of `hex agents`.
#[derive(Debug, ClapArgs)]
pub(crate) struct Args {
    /// Print one JSON object instead of text lines.
    #[arg(long, overrides_with = "json")]
    json: bool,
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Debug, Subcommand)]
enum Cmd {
    /// Write the nine hex-<role>.md definitions.
    #[command(infer_long_args = true)]
    Render {
        /// Output directory.
        #[arg(long, value_name = "DIR")]
        out: String,
        /// Write nothing; exit 1 when a file is missing, differs or is extra.
        #[arg(long, overrides_with = "check")]
        check: bool,
        /// Print one JSON object instead of text lines.
        #[arg(long, overrides_with = "json")]
        json: bool,
    },
}

impl Args {
    /// True when `--json` was given before or after `render`.
    pub(crate) fn json(&self) -> bool {
        self.json || matches!(self.cmd, Some(Cmd::Render { json: true, .. }))
    }
}

/// Directory of the role files, below the embedded `hex/` tree.
pub(crate) const WORKERS: &str = "hex-core/references/workers";

/// One role's limits: its Claude tool allowlist and whether it omits `CLAUDE.md`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Role {
    /// Role name, as in `workers/<role>.md`.
    pub(crate) slug: &'static str,
    /// Comma-separated tool allowlist.
    pub(crate) tools: &'static str,
    /// Sets `claude.omit-claude-md`.
    pub(crate) omit: bool,
}

/// The nine roles in definition order.
pub(crate) const ROLES: [Role; 9] = [
    Role {
        slug: "explorer",
        tools: "Read, Grep, Glob",
        omit: true,
    },
    Role {
        slug: "architecture-explorer",
        tools: "Read, Grep, Glob",
        omit: false,
    },
    Role {
        slug: "researcher",
        tools: "Read, Grep, Glob, WebSearch, WebFetch",
        omit: true,
    },
    Role {
        slug: "reviewer",
        tools: "Read, Grep, Glob, Bash",
        omit: false,
    },
    Role {
        slug: "doc-reviewer",
        tools: "Read, Grep, Glob, Bash",
        omit: false,
    },
    Role {
        slug: "simulator",
        tools: "Read, Grep, Glob, Bash",
        omit: false,
    },
    Role {
        slug: "architect",
        tools: "Read, Grep, Glob, Write, Edit",
        omit: false,
    },
    Role {
        slug: "builder",
        tools: "Read, Grep, Glob, Edit, Write, Bash",
        omit: false,
    },
    Role {
        slug: "tester",
        tools: "Read, Grep, Glob, Edit, Write, Bash",
        omit: false,
    },
];

/// The state of one role's installed definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RoleStatus {
    /// The agent name.
    pub(crate) name: String,
    /// The definition found, project first, then home.
    pub(crate) path: Option<PathBuf>,
    /// The found file carries this role's body, tools and omit flag.
    pub(crate) current: bool,
}

/// The status of every role: `roles` in [`ROLES`] order, plus the counts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Status {
    /// One entry per role.
    pub(crate) roles: Vec<(&'static str, RoleStatus)>,
    /// Roles with a definition file.
    pub(crate) installed: usize,
    /// Roles whose definition is current.
    pub(crate) current: usize,
}

fn spec(role: &str) -> Option<&'static Role> {
    ROLES.iter().find(|entry| entry.slug == role)
}

fn text(role: &str) -> String {
    embedded::get(&format!("{WORKERS}/{role}.md")).map_or_else(String::new, universal_newlines)
}

/// The first fenced block of the role file, empty when the file has none.
#[must_use]
pub(crate) fn role_block(role: &str) -> String {
    let block = re(r"(?ms)^```\n(.*?)^```");
    block
        .captures(&text(role))
        .and_then(|caps| caps.get(1))
        .map_or_else(String::new, |m| {
            m.as_str().trim_end_matches(is_py_space).to_owned()
        })
}

/// The agent name: `hex-<role>`, except `architect`, whose skill owns that name.
#[must_use]
pub(crate) fn name(role: &str) -> String {
    if role == "architect" {
        "hex-architect-worker".to_owned()
    } else {
        format!("hex-{role}")
    }
}

/// The definition body: a one-line header, a blank line, the role block with links reduced to text.
#[must_use]
pub(crate) fn body(role: &str) -> String {
    let writes = spec(role).is_some_and(|entry| entry.tools.contains("Edit"));
    let duty = if writes {
        "Commit only when your brief says so."
    } else {
        "Change no project file and commit nothing: your result is your return message."
    };
    let head = format!(
        "You are the hex {role} worker, a leaf. Do not start sub-agents, push or merge: those acts belong to the orchestrator. {duty} Your spawn prompt fills in the fields of the role text below."
    );
    let links = re(r"\[([^\]]*)\]\([^)]*\)");
    format!("{head}\n\n{}", links.replace_all(&role_block(role), "${1}"))
}

/// The first sentence of the role's `**Mission**` paragraph.
fn mission(role: &str) -> String {
    let found = re(r"(?ms)^\*\*Mission\*\*\s*[—-]\s*(.*?)(?:\n\s*\n|\z)");
    let text = text(role);
    let para = found
        .captures(&text)
        .and_then(|caps| caps.get(1))
        .map_or_else(String::new, |m| {
            py_split(m.as_str()).collect::<Vec<_>>().join(" ")
        });
    // `re.split(r"(?<=[.!?])\s", para, maxsplit=1)[0]`
    let mut previous = None;
    let mut end = para.len();
    for (at, c) in para.char_indices() {
        if is_py_space(c) && matches!(previous, Some('.' | '!' | '?')) {
            end = at;
            break;
        }
        previous = Some(c);
    }
    para.get(..end).unwrap_or_default().replace("**", "")
}

/// The full definition file of `role`; deterministic.
#[must_use]
pub(crate) fn render(role: &str) -> String {
    let limits = spec(role).copied().unwrap_or(Role {
        slug: "",
        tools: "",
        omit: false,
    });
    let mission = mission(role);
    let mut chars = mission.chars();
    let sentence = chars.next().map_or_else(String::new, |first| {
        format!("{}{}", first.to_uppercase(), chars.as_str())
    });
    let description = format!(
        "hex {role} worker. {sentence} Spawned by hex orchestrators with a brief; model and effort come with each spawn."
    );
    let quoted = |value: &str| serde_json::to_string(value).unwrap_or_default();
    let mut lines = vec![
        "---".to_owned(),
        format!(
            "# Generated from hex-core/references/workers/{role}.md by hex agents render; edit the source, not this file."
        ),
        format!("name: {}", name(role)),
        format!("description: {}", quoted(&description)),
        "metadata:".to_owned(),
        format!(
            "  summary: {}",
            quoted(&format!("hex {role} worker definition"))
        ),
        format!(
            "  keywords: {}",
            quoted(&format!("hex,worker,agent,{role}"))
        ),
        "  license: Apache-2.0".to_owned(),
        "  repository: https://github.com/michael-herwig/arcana".to_owned(),
        format!("  claude.tools: \"{}\"", limits.tools),
    ];
    if limits.omit {
        lines.push("  claude.omit-claude-md: \"true\"".to_owned());
    }
    lines.extend(["---".to_owned(), String::new(), body(role)]);
    format!("{}\n", lines.join("\n"))
}

/// Python's `os.path.expanduser("~")` for a set `HOME`; `None` when unset.
fn home() -> Option<PathBuf> {
    let home = std::env::var("HOME").ok()?;
    let trimmed = home.trim_end_matches('/');
    Some(PathBuf::from(if trimmed.is_empty() {
        "/"
    } else {
        trimmed
    }))
}

fn found(root: &Path, role: &str) -> Option<PathBuf> {
    let file = format!("{}.md", name(role));
    [Some(root.to_path_buf()), home()]
        .into_iter()
        .flatten()
        .map(|base| base.join(".claude").join("agents").join(&file))
        .find(|path| path.is_file())
}

/// Whether the installed frontmatter carries this role's tool list and omit
/// flag, in grim's native form or as authored.
fn limits_match(limits: &Role, installed: &str) -> bool {
    let frontmatter = installed.split("\n---").next().unwrap_or_default();
    let tools = re(r#"(?m)^\s*(?:claude\.)?tools:\s*"?([^"\n]*)"?\s*$"#);
    let omit = re(r#"(?m)^\s*(?:omitClaudeMd|claude\.omit-claude-md):\s*"?true"?\s*$"#);
    let tools_ok = tools
        .captures(frontmatter)
        .and_then(|caps| caps.get(1))
        .is_some_and(|m| py_strip(m.as_str()) == limits.tools);
    tools_ok && omit.is_match(frontmatter) == limits.omit
}

/// The installed state of every role under `<root>/.claude/agents`, then `~/.claude/agents`.
#[must_use]
pub(crate) fn status(root: &Path) -> Status {
    let mut roles = Vec::new();
    for limits in &ROLES {
        let path = found(root, limits.slug);
        let current = path.as_ref().is_some_and(|path| {
            read_text(path).is_ok_and(|installed| {
                installed.contains(&body(limits.slug)) && limits_match(limits, &installed)
            })
        });
        roles.push((
            limits.slug,
            RoleStatus {
                name: name(limits.slug),
                path,
                current,
            },
        ));
    }
    let installed = roles.iter().filter(|(_, r)| r.path.is_some()).count();
    let current = roles.iter().filter(|(_, r)| r.current).count();
    Status {
        roles,
        installed,
        current,
    }
}

/// The agent type to spawn `role` as: its name when a current definition is installed.
#[must_use]
pub(crate) fn agent_type(root: &Path, role: &str) -> Option<String> {
    status(root)
        .roles
        .into_iter()
        .find(|(entry, _)| *entry == role)
        .filter(|(_, state)| state.current)
        .map(|(_, state)| state.name)
}

fn run_status(root: &Path) -> Outcome {
    let state = status(root);
    let mut roles = Map::new();
    let mut lines = Vec::new();
    for (role, entry) in &state.roles {
        let path = entry
            .path
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned());
        let word = if entry.current {
            "current"
        } else if path.is_some() {
            "stale"
        } else {
            "absent"
        };
        lines.push(
            format!(
                "{:<26} {word:<8} {}",
                entry.name,
                path.as_deref().unwrap_or("")
            )
            .trim_end_matches(is_py_space)
            .to_owned(),
        );
        roles.insert(
            (*role).to_owned(),
            json!({ "name": entry.name, "path": path, "current": entry.current }),
        );
    }
    lines.push(format!(
        "{} of {} installed, {} current",
        state.installed,
        ROLES.len(),
        state.current
    ));
    let mut result = Map::new();
    result.insert("ok".into(), json!(true));
    result.insert("command".into(), json!("agents"));
    result.insert("roles".into(), Value::Object(roles));
    result.insert("installed".into(), json!(state.installed));
    result.insert("current".into(), json!(state.current));
    Outcome::envelope(result, lines)
}

/// `str(Path(text))`: separators collapsed, `.` segments dropped, empty is `.`.
fn path_text(text: &str) -> String {
    let leading = if text.starts_with("//") && !text.starts_with("///") {
        "//"
    } else if text.starts_with('/') {
        "/"
    } else {
        ""
    };
    let rest: Vec<&str> = text
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    match (leading, rest.is_empty()) {
        ("", true) => ".".to_owned(),
        (lead, _) => format!("{lead}{}", rest.join("/")),
    }
}

fn run_render(out_arg: &str, check: bool) -> Outcome {
    let shown = path_text(out_arg);
    let out = Path::new(&shown);
    let want: Vec<(String, String)> = ROLES
        .iter()
        .map(|entry| (format!("{}.md", name(entry.slug)), render(entry.slug)))
        .collect();
    let mut sorted: Vec<&str> = want.iter().map(|(file, _)| file.as_str()).collect();
    sorted.sort_unstable();
    let mut result = Map::new();
    result.insert("ok".into(), json!(true));
    result.insert("command".into(), json!("agents render"));
    result.insert("out".into(), json!(shown));
    result.insert("files".into(), json!(sorted));
    if !check {
        if let Err(error) = write_all(out, &want) {
            return Outcome::Refused {
                stderr: format!("Error: cannot write {shown}: {error}"),
                code: 1,
            };
        }
        return Outcome::envelope(
            result,
            vec![format!("wrote {} files to {shown}", want.len())],
        );
    }
    let mut problems = Vec::new();
    for (file, expected) in &want {
        let path = out.join(file);
        if !path.is_file() {
            problems.push(format!("missing: {file}"));
        } else if fs::read(&path).ok().as_deref() != Some(expected.as_bytes()) {
            problems.push(format!("differs: {file}"));
        }
    }
    if out.is_dir() {
        let mut extra: Vec<String> = fs::read_dir(out)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|n| {
                n.starts_with("hex-") && Path::new(n).extension().is_some_and(|ext| ext == "md")
            })
            .filter(|n| !want.iter().any(|(file, _)| file == n))
            .collect();
        extra.sort_unstable();
        problems.extend(extra.into_iter().map(|n| format!("extra: {n}")));
    }
    let lines = if problems.is_empty() {
        vec![format!(
            "agents: {} files match the role sources",
            want.len()
        )]
    } else {
        let mut lines = problems.clone();
        lines.push(format!(
            "run: {} agents render --out {shown}",
            invocation::prefix()
        ));
        lines
    };
    result.insert("ok".into(), json!(problems.is_empty()));
    result.insert("problems".into(), json!(problems));
    Outcome::envelope(result, lines)
}

fn write_all(out: &Path, files: &[(String, String)]) -> std::io::Result<()> {
    fs::create_dir_all(out)?;
    for (file, text) in files {
        fs::write(out.join(file), text.as_bytes())?;
    }
    Ok(())
}

/// Runs `hex agents`.
pub(crate) fn run(ctx: &Ctx, args: &Args) -> Outcome {
    match &args.cmd {
        None => run_status(ctx.root()),
        Some(Cmd::Render { out, check, .. }) => run_render(out, *check),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_role_renders_with_a_block_and_a_short_description() {
        for entry in &ROLES {
            assert!(!role_block(entry.slug).is_empty(), "{}", entry.slug);
            let file = render(entry.slug);
            let line = file
                .lines()
                .find(|l| l.starts_with("description: "))
                .expect("description line");
            let value: String =
                serde_json::from_str(line.trim_start_matches("description: ")).unwrap_or_default();
            assert!(
                !value.is_empty() && value.chars().count() <= 1024,
                "{}",
                entry.slug
            );
            assert!(!file.contains("\nmodel:") && !file.contains("effort:"));
        }
    }

    #[test]
    fn a_rendered_definition_is_current_in_either_frontmatter_form() {
        for entry in &ROLES {
            let rendered = render(entry.slug);
            assert!(rendered.contains(&body(entry.slug)));
            assert!(limits_match(entry, &rendered));
            let native = rendered
                .replace("claude.tools:", "tools:")
                .replace("claude.omit-claude-md:", "omitClaudeMd:");
            assert!(limits_match(entry, &native));
            let wrong = rendered.replace(entry.tools, "Read");
            assert!(!limits_match(entry, &wrong));
        }
    }

    #[test]
    fn the_architect_role_has_the_worker_name() {
        assert_eq!(name("architect"), "hex-architect-worker");
        assert_eq!(name("builder"), "hex-builder");
    }

    #[test]
    fn path_text_matches_pathlib() {
        assert_eq!(path_text("./o//x/"), "o/x");
        assert_eq!(path_text(""), ".");
        assert_eq!(path_text("/a//b"), "/a/b");
        assert_eq!(path_text("//a"), "//a");
        assert_eq!(path_text("///a"), "/a");
        assert_eq!(path_text("/"), "/");
    }
}
