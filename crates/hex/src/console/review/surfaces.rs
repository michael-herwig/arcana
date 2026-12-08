//! The optional `surfaces.toml`: the interface surfaces a project
//! declares, with the paths, contract goldens and black-box tests of each.
//!
//! Unknown keys are ignored. A file over 64 KiB, with more than 64 surfaces
//! or with a higher `schema_version` is refused with a notice, never half
//! read. There is no `run_allow`: the console runs nothing.

use std::io::Read;
use std::path::Path;

use serde::Deserialize;

use crate::console::http::safe::open_regular;
use crate::state::memory::{find_memory, pointers};

/// Where the file lives when no `Surfaces:` pointer names it.
const DEFAULT_PATH: &str = ".agents/surfaces.toml";
const MAX_BYTES: usize = 64 * 1024;
const MAX_SURFACES: usize = 64;
const SCHEMA_VERSION: i64 = 1;
const KINDS: [&str; 7] = ["cli", "config", "http", "api", "wire", "env", "exit"];
/// Longest glob kept, and the most `**` segments in one: the matcher
/// backtracks on each `**`.
const MAX_GLOB_CHARS: usize = 200;
const MAX_DOUBLE_STARS: usize = 4;

/// One declared surface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Surface {
    pub(crate) name: String,
    pub(crate) kind: String,
    pub(crate) paths: Vec<String>,
    pub(crate) contract: Vec<String>,
    pub(crate) blackbox: Vec<String>,
}

/// What reading the file gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Loaded {
    /// No file: a `surface` is free text.
    Absent,
    /// The file was not used; the sentence says why.
    Refused(String),
    Declared(Vec<Surface>),
}

#[derive(Deserialize)]
struct File {
    schema_version: Option<i64>,
    #[serde(default)]
    surface: Vec<Raw>,
}

#[derive(Deserialize)]
struct Raw {
    name: String,
    kind: String,
    #[serde(default)]
    paths: Vec<String>,
    #[serde(default)]
    contract: Vec<String>,
    #[serde(default)]
    blackbox: Vec<String>,
}

/// A glob that is safe as a git pathspec and cheap to match: repo-relative,
/// no `..`, no pathspec magic, bounded.
fn usable(glob: &str) -> bool {
    !glob.is_empty()
        && glob.chars().count() <= MAX_GLOB_CHARS
        && !glob.starts_with(['/', ':', '-'])
        && glob.split('/').all(|part| part != "..")
        && !glob.chars().any(char::is_control)
        && glob.split('/').filter(|part| *part == "**").count() <= MAX_DOUBLE_STARS
}

fn globs(raw: Vec<String>) -> Vec<String> {
    raw.into_iter().filter(|glob| usable(glob)).collect()
}

/// Reads `text` as the file.
pub(crate) fn parse(text: &str) -> Loaded {
    if text.len() > MAX_BYTES {
        return Loaded::Refused("surfaces.toml is over 64 KiB and was not read.".to_owned());
    }
    let Ok(file) = toml::from_str::<File>(text) else {
        return Loaded::Refused("surfaces.toml does not parse and was not read.".to_owned());
    };
    if file.schema_version.unwrap_or(SCHEMA_VERSION) > SCHEMA_VERSION {
        return Loaded::Refused(
            "surfaces.toml has a newer schema_version than this console reads.".to_owned(),
        );
    }
    if file.surface.len() > MAX_SURFACES {
        return Loaded::Refused(format!(
            "surfaces.toml declares more than {MAX_SURFACES} surfaces and was not read."
        ));
    }
    let mut out = Vec::new();
    for raw in file.surface {
        if !KINDS.contains(&raw.kind.as_str()) {
            return Loaded::Refused(format!(
                "surface `{}` has kind `{}`, which is none of {}.",
                raw.name,
                raw.kind,
                KINDS.join(", ")
            ));
        }
        out.push(Surface {
            name: raw.name,
            kind: raw.kind,
            paths: globs(raw.paths),
            contract: globs(raw.contract),
            blackbox: globs(raw.blackbox),
        });
    }
    Loaded::Declared(out)
}

/// The repo-relative path of the file: the `Surfaces:` pointer, else the default.
fn path_of(root: &Path) -> String {
    find_memory(root)
        .and_then(|memory| {
            pointers(Some(&memory))
                .into_iter()
                .find(|p| p.key == "surfaces")
        })
        .map(|p| p.value.trim().trim_matches('`').to_owned())
        .filter(|path| usable(path))
        .unwrap_or_else(|| DEFAULT_PATH.to_owned())
}

/// Reads the project's `surfaces.toml`, if it has one. A link is refused, as
/// the records are: it would read a file outside the repository.
pub(crate) fn load(root: &Path) -> Loaded {
    let file = root.join(path_of(root));
    let Ok(open) = open_regular(&file) else {
        return if std::fs::symlink_metadata(&file).is_ok_and(|m| m.file_type().is_symlink()) {
            Loaded::Refused("surfaces.toml is a link and was not read.".to_owned())
        } else {
            Loaded::Absent
        };
    };
    let mut bytes = Vec::new();
    if open
        .take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .is_err()
    {
        return Loaded::Absent;
    }
    if bytes.len() > MAX_BYTES {
        return Loaded::Refused("surfaces.toml is over 64 KiB and was not read.".to_owned());
    }
    String::from_utf8(bytes).map_or(Loaded::Absent, |text| parse(&text))
}

/// True when `path` matches `glob`: `*` and `?` stay inside a segment, a
/// `**` segment spans any number, a trailing `/` means everything below.
pub(crate) fn glob_match(glob: &str, path: &str) -> bool {
    let glob = if glob.ends_with('/') {
        format!("{glob}**")
    } else {
        glob.to_owned()
    };
    let pattern: Vec<&str> = glob.split('/').collect();
    let parts: Vec<&str> = path.split('/').collect();
    segments(&pattern, &parts)
}

fn segments(pattern: &[&str], parts: &[&str]) -> bool {
    match pattern.split_first() {
        None => parts.is_empty(),
        Some((&"**", rest)) => {
            (0..=parts.len()).any(|skip| parts.get(skip..).is_some_and(|tail| segments(rest, tail)))
        }
        Some((head, rest)) => parts
            .split_first()
            .is_some_and(|(first, tail)| wild(head, first) && segments(rest, tail)),
    }
}

/// `*` and `?` over one path segment.
fn wild(pattern: &str, text: &str) -> bool {
    let (p, t): (Vec<char>, Vec<char>) = (pattern.chars().collect(), text.chars().collect());
    let (mut pi, mut ti) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while ti < t.len() {
        match p.get(pi) {
            Some('*') => {
                star = Some((pi, ti));
                pi += 1;
            }
            Some(c) if *c == '?' || Some(c) == t.get(ti) => {
                pi += 1;
                ti += 1;
            }
            _ => match star {
                Some((sp, st)) => {
                    pi = sp + 1;
                    ti = st + 1;
                    star = Some((sp, st + 1));
                }
                None => return false,
            },
        }
    }
    p.get(pi..)
        .is_some_and(|rest| rest.iter().all(|c| *c == '*'))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = r#"
schema_version = 1
run_allow = ["cargo test"]

[[surface]]
name = "gate-http"
kind = "http"
paths = ["crates/hex-gate/src/**"]
contract = ["**/golden/**"]
blackbox = ["crates/hex-gate/tests/**", "/etc/passwd", ":(top)x", "../up"]
future = "ignored"
"#;

    #[test]
    fn a_declaration_keeps_its_surfaces_and_drops_unsafe_globs_and_unknown_keys() {
        let Loaded::Declared(surfaces) = parse(FILE) else {
            panic!("the file is accepted");
        };
        assert_eq!(surfaces.len(), 1);
        assert_eq!(surfaces[0].name, "gate-http");
        assert_eq!(surfaces[0].blackbox, ["crates/hex-gate/tests/**"]);
    }

    #[test]
    fn the_caps_and_the_schema_version_refuse_the_file() {
        assert!(matches!(
            parse(&" ".repeat(MAX_BYTES + 1)),
            Loaded::Refused(_)
        ));
        assert!(matches!(parse("schema_version = 2\n"), Loaded::Refused(_)));
        assert!(matches!(parse("not toml ["), Loaded::Refused(_)));
        let many = "[[surface]]\nname = \"a\"\nkind = \"cli\"\n".repeat(MAX_SURFACES + 1);
        assert!(matches!(parse(&many), Loaded::Refused(_)));
        let kind = "[[surface]]\nname = \"a\"\nkind = \"nope\"\n";
        assert!(matches!(parse(kind), Loaded::Refused(_)));
    }

    #[test]
    fn globs_match_by_segment() {
        assert!(glob_match("crates/**/tests/**", "crates/hex/tests/a.rs"));
        assert!(glob_match("**/golden/**", "x/y/golden/z.json"));
        assert!(glob_match("src/*.rs", "src/lib.rs"));
        assert!(!glob_match("src/*.rs", "src/a/lib.rs"));
        assert!(glob_match("docs/", "docs/a/b.md"));
        assert!(glob_match("src/a?c.rs", "src/abc.rs"));
        assert!(!glob_match("src/**", "other/src/a"));
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_file_is_refused_and_never_read() {
        let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        let outside = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(outside.path().join("s.toml"), FILE).unwrap_or_else(|e| panic!("{e}"));
        std::fs::create_dir_all(dir.path().join(".agents")).unwrap_or_else(|e| panic!("{e}"));
        std::os::unix::fs::symlink(outside.path().join("s.toml"), dir.path().join(DEFAULT_PATH))
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(matches!(load(dir.path()), Loaded::Refused(_)));
    }

    #[test]
    fn a_missing_file_is_absent() {
        let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(load(dir.path()), Loaded::Absent);
    }
}
