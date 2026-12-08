//! The choice a question is asked from: `hex queue add --source <path>#x-<id>`.

use std::fs;
use std::io::Read;
use std::path::{Component, Path};

use comrak::nodes::{Node, NodeValue};
use comrak::{Arena, Options, parse_document};

use crate::console::http::safe::open_regular;
use crate::git;
use crate::queue::types::QuestionOption;
use crate::report::Refusal;
use crate::state::homes::homes;
use crate::state::memory::MEMORY;

/// A record is read whole; this bounds a file that is not a record.
const MAX_RECORD_FILE: u64 = 4 * 1024 * 1024;
/// The option keys of a question, in the order a choice's options map to them.
const KEYS: [&str; 6] = ["a", "b", "c", "d", "e", "f"];

/// A choice of a record: what `queue add` pins a question to.
#[derive(Debug)]
pub(crate) struct Source {
    /// The `<path>#x-<id>` the raiser gave.
    pub(crate) spec: String,
    /// The last commit that changed the file; `None` while it has edits.
    pub(crate) rev: Option<String>,
    /// The `value` of each option of the choice, in order.
    values: Vec<String>,
}

fn invalid(error: String, fix: &str) -> Refusal {
    Refusal::new(error, fix)
}

/// Reads the choice `spec` names in the record it points at.
pub(crate) fn resolve(root: &Path, spec: &str) -> Result<Source, Refusal> {
    let shape = "give `--source <path>#x-<choice id>`";
    let (path, fragment) = spec
        .split_once('#')
        .ok_or_else(|| invalid(format!("{spec:?} has no #x-<choice id> fragment"), shape))?;
    let id = fragment
        .strip_prefix("x-")
        .filter(|id| !id.is_empty())
        .ok_or_else(|| invalid(format!("{spec:?} has no #x-<choice id> fragment"), shape))?;
    let text = read_record(root, path)?;
    let values =
        choice_values(&text, id).map_err(|error| invalid(format!("{path}: {error}"), shape))?;
    Ok(Source {
        spec: spec.to_owned(),
        rev: revision(root, path)?,
        values,
    })
}

impl Source {
    /// Gives every option its `value` from the choice, or refuses options that
    /// do not follow the choice's order, count or values.
    pub(crate) fn fill(&self, options: &mut [QuestionOption]) -> Result<(), Refusal> {
        let fix = "give one option per option of the choice, keys a, b, c in order";
        if options.len() != self.values.len() {
            return Err(invalid(
                format!(
                    "the decision file has {} options and the choice in {} has {}",
                    options.len(),
                    self.spec,
                    self.values.len()
                ),
                fix,
            ));
        }
        for ((option, value), key) in options.iter_mut().zip(&self.values).zip(KEYS) {
            if option.key != key {
                return Err(invalid(
                    format!(
                        "option {:?} stands where the choice maps key {key}",
                        option.key
                    ),
                    fix,
                ));
            }
            match &option.value {
                Some(given) if given != value => {
                    return Err(invalid(
                        format!("option {key} has value {given:?} and the choice has {value:?}"),
                        "drop the value or give the choice's",
                    ));
                }
                _ => option.value = Some(value.clone()),
            }
        }
        Ok(())
    }
}

/// The text of the regular file `path`, which sits under a record home with no
/// symlink on the way.
fn read_record(root: &Path, path: &str) -> Result<String, Refusal> {
    let fix = "name a regular file under a plans, adrs, research, discussions, specs or goals home";
    let relative = Path::new(path);
    if !relative
        .components()
        .all(|part| matches!(part, Component::Normal(_)))
    {
        return Err(invalid(
            format!("{path:?} is not a plain repository-relative path"),
            fix,
        ));
    }
    let hs = homes(Some(root.join(MEMORY).as_path()));
    let under_home = [
        &hs.plans,
        &hs.adrs,
        &hs.research,
        &hs.discussions,
        &hs.specs,
        &hs.goals,
    ]
    .iter()
    .any(|home| relative.starts_with(&home.path));
    if !under_home {
        return Err(invalid(format!("{path} is not under a record home"), fix));
    }
    let mut at = root.to_path_buf();
    let last = relative.components().count().saturating_sub(1);
    for (index, part) in relative.components().enumerate() {
        at.push(part);
        // The last component is opened below without following a link, so only the
        // directories on the way are checked here.
        if index == last {
            break;
        }
        let meta =
            fs::symlink_metadata(&at).map_err(|error| invalid(format!("{path}: {error}"), fix))?;
        if meta.file_type().is_symlink() {
            return Err(invalid(format!("{path} goes through a symlink"), fix));
        }
    }
    let mut bytes = Vec::new();
    // Refuses a link or FIFO swapped in since the walk, and never waits on a FIFO writer.
    open_regular(&at)
        .map_err(|error| error.to_string())
        .and_then(|file| {
            file.take(MAX_RECORD_FILE + 1)
                .read_to_end(&mut bytes)
                .map_err(|error| error.to_string())
        })
        .map_err(|error| invalid(format!("{path}: {error}"), fix))?;
    if bytes.len() as u64 > MAX_RECORD_FILE {
        return Err(invalid(
            format!("{path} is larger than {MAX_RECORD_FILE} bytes"),
            fix,
        ));
    }
    String::from_utf8(bytes).map_err(|_| invalid(format!("{path} is not UTF-8 text"), fix))
}

/// `(key, value)` of every token of a `{...}` list: `#id` is the key `id`, a
/// quoted value may hold blanks and `\"`.
fn attrs(rest: &str) -> Vec<(String, String)> {
    let Some(body) = rest
        .trim()
        .strip_prefix('{')
        .and_then(|inner| inner.strip_suffix('}'))
    else {
        return Vec::new();
    };
    let mut pairs = Vec::new();
    let (mut token, mut quoted, mut escaped) = (String::new(), false, false);
    for c in body.chars().chain([' ']) {
        if escaped {
            token.push(c);
            escaped = false;
        } else if quoted && c == '\\' {
            escaped = true;
        } else if c == '"' {
            quoted = !quoted;
        } else if c.is_whitespace() && !quoted {
            if let Some(id) = token.strip_prefix('#') {
                pairs.push(("id".to_owned(), id.to_owned()));
            } else if let Some((key, value)) = token.split_once('=') {
                pairs.push((key.to_owned(), value.to_owned()));
            }
            token.clear();
        } else {
            token.push(c);
        }
    }
    pairs
}

/// The directive a node declares as `(name, attributes)`: a container
/// `:::name{...}` or a fence ```` ```hex-name {...} ````.
fn directive(node: Node<'_>) -> Option<(String, Vec<(String, String)>)> {
    let ast = node.data();
    let info = match &ast.value {
        NodeValue::BlockDirective(bd) => bd.info.as_str(),
        NodeValue::CodeBlock(cb) if cb.fenced => cb.info.strip_prefix("hex-")?,
        _ => return None,
    };
    let info = info.trim_start();
    let end = info
        .find(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'))
        .unwrap_or(info.len());
    let (name, rest) = info.split_at(end);
    Some((name.to_owned(), attrs(rest)))
}

fn attr<'a>(pairs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    pairs
        .iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value.as_str())
}

/// The `value` of each option directly inside the choice `id` of `text`.
fn choice_values(text: &str, id: &str) -> Result<Vec<String>, String> {
    let mut options = Options::default();
    options.extension.block_directive = true;
    let arena = Arena::new();
    let root = parse_document(&arena, text, &options);
    let choice = root
        .descendants()
        .find(|node| {
            directive(node)
                .is_some_and(|(name, pairs)| name == "choice" && attr(&pairs, "id") == Some(id))
        })
        .ok_or_else(|| format!("no choice with id {id:?}"))?;
    let mut values = Vec::new();
    for node in choice.children() {
        let Some((_, pairs)) = directive(node).filter(|(name, _)| name == "option") else {
            continue;
        };
        let value = attr(&pairs, "value")
            .filter(|value| !value.is_empty())
            .ok_or_else(|| format!("an option of choice {id:?} has no value"))?;
        values.push(value.to_owned());
    }
    if values.len() > KEYS.len() {
        return Err(format!(
            "choice {id:?} has {} options and a question takes at most {}",
            values.len(),
            KEYS.len()
        ));
    }
    Ok(values)
}

/// `git log -1 --format=%H -- <path>`, `None` when the file has uncommitted
/// edits or is untracked. Reads only: no git object is written.
fn revision(root: &Path, path: &str) -> Result<Option<String>, Refusal> {
    let ask = |verb: &[&str]| {
        // `status` would otherwise refresh the index: the read must write no git file.
        let mut args = vec!["--literal-pathspecs", "--no-optional-locks"];
        args.extend_from_slice(verb);
        args.extend(["--", path]);
        let out = git::run(root, &args);
        if out.success() {
            Ok(out.stdout.trim().to_owned())
        } else {
            Err(invalid(
                format!(
                    "git {} failed for {path}: {}",
                    verb.join(" "),
                    out.stderr.trim()
                ),
                "run it in a git repository that has a commit",
            ))
        }
    };
    if !ask(&["status", "--porcelain"])?.is_empty() {
        return Ok(None);
    }
    let sha = ask(&["log", "-1", "--format=%H"])?;
    Ok((!sha.is_empty()).then_some(sha))
}
