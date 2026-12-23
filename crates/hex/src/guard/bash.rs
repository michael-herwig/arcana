//! A `Bash` call: its command segments checked against rules C and D.

use std::collections::HashMap;

use super::bounded::Session;
use super::forge::forge_merge;
use super::gitargs::{cd, git_op, relevant};
use super::repo::{Hit, Repo, eval};
use super::segments::{segments, strip};
use super::{Decision, Failure, Kind};

/// Command text longer than this many characters is not a match.
pub(super) const MAX_COMMAND: usize = 100_000;

/// The one answer for the hits: every deny reason, else every ask reason, each once.
pub(super) fn answer(hits: &[Hit]) -> Option<Decision> {
    [Kind::Deny, Kind::Ask].into_iter().find_map(|kind| {
        let mut reasons: Vec<&str> = Vec::new();
        for (level, reason) in hits {
            if *level == kind && !reasons.contains(&reason.as_str()) {
                reasons.push(reason);
            }
        }
        (!reasons.is_empty()).then(|| Decision {
            kind,
            reason: reasons.join(" "),
        })
    })
}

/// Rules C and D over every segment of `command`, which starts in `cwd`.
pub(super) fn bash(
    session: &Session,
    cwd: &str,
    command: &str,
    client: Option<&str>,
) -> Result<Option<Decision>, Failure> {
    if command.len() > MAX_COMMAND && command.chars().count() > MAX_COMMAND {
        return Ok(None);
    }
    let Some(segs) = segments(command).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let level = if matches!(client, Some("claude" | "copilot")) {
        Kind::Ask
    } else {
        Kind::Deny
    };
    let mut dir = cwd.to_owned();
    let mut hits: Vec<Hit> = Vec::new();
    let mut repos: HashMap<String, Repo<'_>> = HashMap::new();
    for seg in &segs {
        let argv = strip(seg);
        let Some(first) = argv.first() else { continue };
        let name = first.rsplit('/').next().unwrap_or_default();
        if first == "cd" {
            dir = cd(&dir, argv);
        } else if name == "git" {
            let Some(op) = git_op(argv, &dir).filter(|op| relevant(op.sub, op.args)) else {
                continue;
            };
            let repo = repos
                .entry(op.dir.clone())
                .or_insert_with(|| Repo::new(&op.dir, session));
            hits.extend(eval(repo, op.sub, op.args, level)?);
        } else if (name == "gh" || name == "glab")
            && let Some(what) = forge_merge(name, argv)
        {
            hits.push((
                level,
                format!(
                    "hex-guard: {what} would merge a pull request; merging is the owner's act."
                ),
            ));
        }
    }
    Ok(answer(&hits))
}
