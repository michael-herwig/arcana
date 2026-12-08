//! `perspectives`: the always rules, the never list and the
//! security-sensitive-paths attestation (merge rules 4 and 5).

use std::collections::{BTreeMap, BTreeSet};

use super::ctx::{Fork, Level, Resolver};
use super::md::{glob_problem, norm_id, phase_ids};
use super::sections::{filled, scalar_leaf, str_list};
use super::tree::{Leaf, Node, first_leaf};
use super::vocab::{RULE_KEYS, SKILLS, TIERS};
use super::yaml::{Seg, YMap, Yaml};

pub(super) fn perspectives(ctx: &mut Resolver, node: &Node) {
    let Node::Map(map) = node else {
        ctx.bad(
            "perspectives",
            node.line(),
            "'perspectives' must be a map",
            "nest its keys under it; defaults stand.",
        );
        return;
    };
    let mut attested = false;
    if let Some(sp) = map.get("security-sensitive-paths") {
        let key = "perspectives.security-sensitive-paths";
        if let Some(leaf) = scalar_leaf(ctx, key, sp)
            && leaf.value != Yaml::Null
        {
            if matches!(&leaf.value, Yaml::Str(s) if s == "none") {
                attested = true;
                ctx.set(key, leaf.value.clone(), Some(leaf.line));
            } else {
                ctx.bad(
                    key,
                    Some(leaf.line),
                    &format!(
                        "security-sensitive-paths '{}' is not the literal 'none'",
                        leaf.value.py_str()
                    ),
                    "write 'none' to attest the project has no security-sensitive path, or drop the key.",
                );
            }
        }
    }
    if let Some(always) = map.get("always") {
        always_rules(ctx, always);
    }
    if let Some(never) = map.get("never") {
        never_list(ctx, never, attested);
    }
}

/// Normalised phase identifiers over the tiers of `skills`; a valid fork
/// replaces its shipped tier. `None` when no tier file is found.
fn skill_phase_idents(
    skills: &[String],
    forks: Option<&BTreeMap<(String, String), Fork>>,
) -> Option<BTreeSet<String>> {
    let mut idents = BTreeSet::new();
    let mut found = false;
    for skill in skills {
        for tier in TIERS {
            let fork = forks.and_then(|f| f.get(&(skill.clone(), tier.to_string())));
            let ids: Option<Vec<String>> = match fork {
                Some(fork) => Some(fork.phases.clone()),
                None => {
                    phase_ids(skill, tier).map(|ids| ids.into_iter().map(|p| p.ident).collect())
                }
            };
            if let Some(ids) = ids {
                found = true;
                idents.extend(ids.iter().map(|i| norm_id(i)));
            }
        }
    }
    found.then_some(idents)
}

/// One `perspectives.always` item that passed every check.
fn keep_rule(role: &str, item: &YMap, line: Option<usize>) -> Yaml {
    let mut kept = YMap::default();
    kept.insert("role".into(), Yaml::Str(role.to_string()));
    for key in ["when", "skills", "phase"] {
        kept.insert(key.into(), item.get(key).cloned().unwrap_or(Yaml::Null));
    }
    kept.insert(
        "line".into(),
        line.map_or(Yaml::Null, |l| {
            Yaml::Int(i64::try_from(l).unwrap_or(0).into())
        }),
    );
    Yaml::Map(kept)
}

/// Why a rule's `phase` cannot be kept, as the message pair `(what, fix)`; `None` when it stands.
enum Phase {
    Keep,
    /// The fork removed a phase the shipped tiers carry: a warning.
    Removed(String),
    Unknown,
}

fn judge_phase(ctx: &Resolver, phase: &Yaml, scope: &[String]) -> Phase {
    let Yaml::Str(text) = phase else {
        return Phase::Unknown;
    };
    let Some(idents) = skill_phase_idents(scope, Some(&ctx.forks)) else {
        return Phase::Keep;
    };
    let id = norm_id(text);
    if idents.contains(&id) {
        return Phase::Keep;
    }
    let files: BTreeSet<&str> = ctx
        .forks
        .iter()
        .filter(|((skill, _), _)| scope.contains(skill))
        .map(|(_, fork)| fork.path.as_str())
        .collect();
    let shipped = skill_phase_idents(scope, None).filter(|s| !s.is_empty());
    if !files.is_empty() && shipped.is_some_and(|s| s.contains(&id)) {
        Phase::Removed(files.into_iter().collect::<Vec<_>>().join(", "))
    } else {
        Phase::Unknown
    }
}

fn always_rules(ctx: &mut Resolver, node: &Node) {
    let Node::Leaf(leaf) = node else {
        let line = first_leaf(node, Vec::new()).1;
        bad_always(ctx, line);
        return;
    };
    let Yaml::List(items) = &leaf.value else {
        bad_always(ctx, Some(leaf.line));
        return;
    };
    let mut kept = Vec::new();
    for (idx, item) in items.iter().enumerate() {
        if let Some(rule) = rule(ctx, leaf, idx, item) {
            kept.push(rule);
        }
    }
    ctx.set("perspectives.always", Yaml::List(kept), Some(leaf.line));
}

fn bad_always(ctx: &mut Resolver, line: Option<usize>) {
    ctx.bad(
        "perspectives.always",
        line,
        "perspectives.always must be a list of rule objects",
        "write `- role: ...` items; the default [] stands.",
    );
}

/// One item of the always list: the kept rule, or `None` after its warning.
fn rule(ctx: &mut Resolver, leaf: &Leaf, idx: usize, item: &Yaml) -> Option<Yaml> {
    let key = format!("perspectives.always[{idx}]");
    let mut at = leaf.raw.clone();
    at.push(Seg::Idx(idx));
    let line = Some(ctx.lines.get(at.as_slice()).copied().unwrap_or(leaf.line));
    let role = match item {
        Yaml::Map(map) => map
            .get("role")
            .and_then(filled)
            .map(|r| (map, py_strip_owned(r))),
        _ => None,
    };
    let Some((map, role)) = role else {
        ctx.bad(
            &key,
            line,
            &format!("{key} needs a 'role'"),
            "write `- role: role[:focus]`; this rule was ignored.",
        );
        return None;
    };
    if let Some((extra, _)) = map.iter().find(|(k, _)| !RULE_KEYS.contains(&k.as_str())) {
        ctx.bad_as(
            "config-key",
            &format!("{key}.{extra}"),
            line,
            &format!("unknown key '{key}.{extra}'"),
            "valid rule keys: role, when, skills, phase.",
        );
    }
    if !ctx.role_ok(&role) {
        let base = role.split(':').next().unwrap_or_default();
        ctx.bad_as(
            "config-role",
            &key,
            line,
            &format!("unknown role '{role}' in {key}"),
            &format!(
                "use a role from workers.md's role index or add .agents/workers/{base}.md; this rule was ignored."
            ),
        );
        return None;
    }
    check_rule(ctx, &key, line, map).then(|| keep_rule(&role, map, line))
}

fn py_strip_owned(text: &str) -> String {
    crate::py::py_strip(text).to_string()
}

/// The `when`, `skills` and `phase` checks; `false` after a warning drops the rule.
fn check_rule(ctx: &mut Resolver, key: &str, line: Option<usize>, map: &YMap) -> bool {
    if let Some(when) = map.get("when").filter(|w| **w != Yaml::Null) {
        let problem = match when {
            Yaml::Str(glob) => glob_problem(glob),
            _ => Some("is not a string"),
        };
        if let Some(problem) = problem {
            ctx.bad(
                &format!("{key}.when"),
                line,
                &format!("glob {} in {key}.when {problem}", when.py_repr()),
                "write a repository-relative glob (C-217); this rule was ignored.",
            );
            return false;
        }
    }
    let skills = map.get("skills").filter(|s| **s != Yaml::Null);
    if let Some(list) = skills
        && !matches!(list, Yaml::List(items) if !items.is_empty()
            && items.iter().all(|s| matches!(s, Yaml::Str(n) if SKILLS.contains(&n.as_str()))))
    {
        ctx.bad(
            &format!("{key}.skills"),
            line,
            &format!(
                "{key}.skills must be a list drawn from {}",
                SKILLS.join(", ")
            ),
            "fix the list; this rule was ignored.",
        );
        return false;
    }
    let Some(phase) = map.get("phase").filter(|p| **p != Yaml::Null) else {
        return true;
    };
    let scope: Vec<String> = match skills {
        Some(Yaml::List(items)) => items.iter().map(Yaml::py_str).collect(),
        _ => SKILLS.iter().map(ToString::to_string).collect(),
    };
    match judge_phase(ctx, phase, &scope) {
        Phase::Keep => true,
        Phase::Removed(files) => {
            ctx.warn(
                "config-value",
                &format!("{key}.phase"),
                line,
                format!(
                    "Error: phase '{}' in {key}.phase was removed by workflow fork {files}. Fix: drop the rule or restore the phase in the fork; the rule was ignored.",
                    phase.py_str()
                ),
                Level::Warning,
            );
            false
        }
        Phase::Unknown => {
            ctx.bad(
                &format!("{key}.phase"),
                line,
                &format!("unknown phase {} in {key}.phase", phase.py_repr()),
                "name a `## Phase N:` identifier of a shipped tier file; this rule was ignored.",
            );
            false
        }
    }
}

/// The `when:` glob of the first kept always rule that names `reviewer:security`.
fn security_glob(ctx: &Resolver) -> Option<String> {
    let Some(Yaml::List(rules)) = ctx.values.get("perspectives.always").map(|e| &e.value) else {
        return None;
    };
    rules.iter().find_map(|rule| {
        let Yaml::Map(rule) = rule else { return None };
        let security = matches!(rule.get("role"), Some(Yaml::Str(r)) if r == "reviewer:security");
        match rule.get("when") {
            Some(Yaml::Str(glob)) if security && !glob.is_empty() => Some(glob.clone()),
            _ => None,
        }
    })
}

fn never_list(ctx: &mut Resolver, node: &Node, attested: bool) {
    let Some(leaf) = scalar_leaf(ctx, "perspectives.never", node) else {
        return;
    };
    let Some(items) = str_list(ctx, "perspectives.never", leaf, "`- role[:focus]` entries") else {
        return;
    };
    let mut kept = Vec::new();
    for (idx, role) in items.into_iter().enumerate() {
        let key = format!("perspectives.never[{idx}]");
        let mut at = leaf.raw.clone();
        at.push(Seg::Idx(idx));
        let line = Some(ctx.lines.get(at.as_slice()).copied().unwrap_or(leaf.line));
        let glob = security_glob(ctx);
        if role == "reviewer:spec" {
            ctx.bad_as(
                "config-never-spec",
                &key,
                line,
                "never [reviewer:spec] refused \u{2014} the traceability check is a contract gate",
                "drop the entry.",
            );
        } else if role == "reviewer:security" && !attested {
            ctx.bad_as(
                "config-security",
                &key,
                line,
                "never [reviewer:security] refused \u{2014} no perspectives.security-sensitive-paths attestation",
                "add 'security-sensitive-paths: none' to assert this project has no security-sensitive path, or drop the never entry.",
            );
        } else if role == "reviewer:security"
            && let Some(glob) = glob
        {
            ctx.bad_as(
                "config-security",
                &key,
                line,
                &format!(
                    "never [reviewer:security] refused \u{2014} {glob} matched, contradicting security-sensitive-paths: none"
                ),
                "narrow the always rule's when: glob, or drop the attestation and the never entry.",
            );
        } else if !ctx.role_ok(&role) {
            ctx.bad_as(
                "config-role",
                &key,
                line,
                &format!("unknown role '{role}' in {key}"),
                "use a role from workers.md's role index; this entry was ignored.",
            );
        } else {
            if role == "reviewer:security" {
                ctx.warn(
                    "config-security",
                    &key,
                    line,
                    "never [reviewer:security] honoured under the security-sensitive-paths: none attestation."
                        .to_string(),
                    Level::Warning,
                );
            }
            kept.push(Yaml::Str(role));
        }
    }
    ctx.set("perspectives.never", Yaml::List(kept), Some(leaf.line));
}
