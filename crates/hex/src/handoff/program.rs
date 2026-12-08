//! Program units: a program plan and the open plans naming it count once.

use std::path::Path;

use serde_json::Value;

use crate::py::{py_strip, read_text, splitlines};

/// How a plan file relates to a program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Role {
    /// The first heading is `# Program plan:`.
    Program,
    /// A Status line `- Program: <path> · Track: <id>` names this program path.
    Track(String),
    /// Neither; the plan counts alone.
    Plain,
}

/// The role of the plan whose text is `text`.
fn role_of(text: &str) -> Role {
    let lines = splitlines(text);
    let first = lines.iter().find(|l| l.trim_start().starts_with('#'));
    if first.is_some_and(|l| py_strip(l).starts_with("# Program plan:")) {
        return Role::Program;
    }
    lines
        .iter()
        .take(40)
        .find_map(|line| {
            let value = py_strip(line.strip_prefix('-')?).strip_prefix("Program:")?;
            let path = value.split_whitespace().next()?.trim_matches('`');
            (!path.is_empty()).then(|| Role::Track(path.to_owned()))
        })
        .unwrap_or(Role::Plain)
}

/// The role of every plan in `plans`, by project-relative path.
pub(super) fn roles(root: &Path, plans: &[Value]) -> Vec<(String, Role)> {
    plans
        .iter()
        .filter_map(|plan| plan.get("path").and_then(Value::as_str))
        .map(|path| {
            let role = read_text(&root.join(path)).map_or(Role::Plain, |text| role_of(&text));
            (path.to_owned(), role)
        })
        .collect()
}

/// True when two plan paths name one file, one possibly relative to `.agents/`.
fn same_path(a: &str, b: &str) -> bool {
    a == b || a.ends_with(&format!("/{b}")) || b.ends_with(&format!("/{a}"))
}

/// The program plan path `named` resolves to, else `named` itself.
fn program_path<'a>(roles: &'a [(String, Role)], named: &'a str) -> &'a str {
    roles
        .iter()
        .find(|(path, role)| *role == Role::Program && same_path(path, named))
        .map_or(named, |(path, _)| path.as_str())
}

/// The units `paths` form: a program plan, and every track plan naming it,
/// give one entry; any other path gives its own.
pub(super) fn units(roles: &[(String, Role)], paths: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for path in paths {
        let role = roles
            .iter()
            .find(|(known, _)| same_path(known, path))
            .map(|(_, role)| role);
        let program = match role {
            Some(Role::Program) => Some(program_path(roles, path)),
            Some(Role::Track(named)) => Some(program_path(roles, named)),
            _ => None,
        };
        match program {
            Some(key) if out.iter().any(|seen| seen == key) => {}
            Some(key) => out.push(key.to_owned()),
            None => out.push((*path).to_owned()),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roles_read_the_heading_and_the_status_line() {
        assert_eq!(role_of("# Program plan: x\n"), Role::Program);
        assert_eq!(
            role_of("# Plan\n\n- Program: a/p.md · Track: T1\n"),
            Role::Track("a/p.md".into())
        );
        assert_eq!(role_of("# Plan\n\n- State: planning\n"), Role::Plain);
    }

    #[test]
    fn a_program_and_its_tracks_are_one_unit() {
        let roles = vec![
            (".agents/plans/p.md".to_owned(), Role::Program),
            (
                ".agents/plans/t.md".to_owned(),
                Role::Track(".agents/plans/p.md".to_owned()),
            ),
            (".agents/plans/q.md".to_owned(), Role::Plain),
        ];
        let paths = [".agents/plans/t.md", "plans/p.md", ".agents/plans/q.md"];
        assert_eq!(
            units(&roles, &paths),
            [".agents/plans/p.md", ".agents/plans/q.md"]
        );
    }
}
