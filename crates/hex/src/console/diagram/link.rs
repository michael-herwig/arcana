//! The target checks of a `%% link` line: the node must exist, and the target
//! is `#anchor` of the record or a relative path inside the worktree. The path
//! rules are stricter than the link rewrite of a record's body, which allows
//! `https:` and `mailto:` and has no `%2e` check.

use super::model::{Link, Outline, Refusal, RefusalKind};

/// The refusal for `link` against the diagram's `outline`, if its node or its
/// target is not allowed. `record` is the record's path in the worktree and
/// `has_anchor` tells whether a `#anchor` exists in that record.
#[must_use]
pub fn check(
    link: &Link,
    outline: &Outline,
    record: &str,
    has_anchor: impl Fn(&str) -> bool,
) -> Option<Refusal> {
    let refuse = |what: String| Refusal {
        kind: RefusalKind::Gate,
        line: Some(link.line),
        what: format!("`%% link {}`: {what}", link.node),
    };
    if !names_a_node(outline, &link.node) {
        return Some(refuse(format!("no node `{}` in the diagram", link.node)));
    }
    let target = link.target.as_str();
    if target.is_empty() {
        return Some(refuse("the link has no target".to_owned()));
    }
    // A browser drops tabs and newlines inside a URL, which would hide a scheme.
    if target.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Some(refuse(
            "the target holds whitespace or a control character".to_owned(),
        ));
    }
    if target.contains('\\') {
        return Some(refuse("the target holds a backslash".to_owned()));
    }
    // An encoded `/`, `\` or `%` is decoded by the file server after this check
    // has judged the path, so it could climb or double-decode a dot segment.
    let lower = target.to_ascii_lowercase();
    if ["%2f", "%5c", "%25"]
        .iter()
        .any(|code| lower.contains(code))
    {
        return Some(refuse(
            "the target holds an encoded `/`, `\\` or `%`".to_owned(),
        ));
    }
    if target.starts_with("//") {
        return Some(refuse("the target starts with `//`".to_owned()));
    }
    if let Some((scheme, _)) = target.split_once(':')
        && !scheme.contains(['/', '?', '#'])
    {
        return Some(refuse(format!("the target has the scheme `{scheme}:`")));
    }
    if let Some(anchor) = target.strip_prefix('#') {
        return (anchor.is_empty() || !has_anchor(anchor))
            .then(|| refuse(format!("no anchor `#{anchor}` in this record")));
    }
    relative_path(target, record).err().map(refuse)
}

fn names_a_node(outline: &Outline, id: &str) -> bool {
    outline.nodes.iter().any(|node| node.id == id)
        || outline.participants.iter().any(|item| item.id == id)
        || outline.groups.iter().any(|group| group.id == id)
}

/// Resolves the path of `target` against the directory of `record` the way
/// the record's own links resolve, and refuses one that leaves the worktree.
fn relative_path(target: &str, record: &str) -> Result<(), String> {
    let path = target.split(['#', '?']).next().unwrap_or_default();
    if path.is_empty() {
        return Err("the target has no path".to_owned());
    }
    let rooted = path.starts_with('/');
    let mut parts: Vec<&str> = if rooted {
        Vec::new()
    } else {
        record
            .rsplit_once('/')
            .map_or("", |(dir, _)| dir)
            .split('/')
            .filter(|part| !part.is_empty())
            .collect()
    };
    for part in path.split('/') {
        // `%2e` is a dot to the browser and the file server, so a segment
        // spelled with it would climb past a check made on the raw text.
        let decoded = part.to_ascii_lowercase().replace("%2e", ".");
        if decoded != part && matches!(decoded.as_str(), "." | "..") {
            return Err("the target holds a `%2e%2e` segment".to_owned());
        }
        // A browser resolves `/a/../b` to `/b` before the request, so the path
        // resolved here against the worktree root would not be the one fetched.
        if rooted && matches!(part, "." | "..") {
            return Err("the root-relative target holds a `.` or `..` segment".to_owned());
        }
        match part {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return Err("the target leaves the worktree".to_owned());
                }
            }
            other => parts.push(other),
        }
    }
    if parts.is_empty() {
        return Err("the target has no path".to_owned());
    }
    Ok(())
}
