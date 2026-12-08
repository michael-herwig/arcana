//! `tiers` and `workflows`: per-skill, per-tier overrides of the shipped
//! baseline, and the forked workflow files that replace a tier file.

use std::cmp::Ordering;

use super::ctx::{Fork, Level, Resolver};
use super::md::{norm_id, phase_ids};
use super::sections::scalar_leaf;
use super::tree::{Leaf, MapNode, Node, first_leaf, is_empty_value};
use super::vocab::{SKILLS, TIER_KEYS, TIERS};
use super::workflow::check_workflow;
use super::yaml::{YMap, Yaml};

/// `node` (`tiers` or `workflows`) as a map; anything else is warned about.
fn top_map<'a>(ctx: &mut Resolver, node: &'a Node, top: &str) -> Option<&'a MapNode> {
    if let Node::Map(map) = node {
        return Some(map);
    }
    let fix = if top == "tiers" {
        "nest <skill>.<tier> under it; the default {} stands."
    } else {
        "nest <skill>.<tier> under it."
    };
    ctx.bad(top, node.line(), &format!("'{top}' must be a map"), fix);
    None
}

/// The tier map of one skill under `top`; an unknown skill or a non-map is warned about and skipped.
/// Callers read each skill's tiers right after this, so findings keep the oracle's per-skill order.
fn skill_tiers<'a>(
    ctx: &mut Resolver,
    top: &str,
    (skill, sn): (&str, &'a Node),
) -> Option<&'a MapNode> {
    let key = format!("{top}.{skill}");
    if !SKILLS.contains(&skill) {
        let line = first_leaf(sn, Vec::new()).1;
        ctx.bad(
            &key,
            line,
            &format!("unknown skill '{skill}' in {top}"),
            &format!("valid skills are {}.", SKILLS.join(", ")),
        );
        return None;
    }
    match sn {
        Node::Leaf(leaf) if leaf.is_empty_value() => None,
        Node::Map(tiers) => Some(tiers),
        Node::Leaf(leaf) => {
            let fix = if top == "tiers" {
                "nest the tier names under it."
            } else {
                "nest the tier names."
            };
            ctx.bad(
                &key,
                Some(leaf.line),
                &format!("{top}.{skill} must be a map of tiers"),
                fix,
            );
            None
        }
    }
}

pub(super) fn tiers(ctx: &mut Resolver, node: &Node) {
    let Some(map) = top_map(ctx, node, "tiers") else {
        return;
    };
    let mut out = YMap::default();
    for (skill, sn) in map.iter() {
        let Some(skill_map) = skill_tiers(ctx, "tiers", (skill, sn)) else {
            continue;
        };
        let mut kept = YMap::default();
        for (tier, tn) in skill_map.iter() {
            let tkey = format!("tiers.{skill}.{tier}");
            if !TIERS.contains(&tier) {
                let line = first_leaf(tn, Vec::new()).1;
                ctx.bad(
                    &tkey,
                    line,
                    &format!("unknown tier '{tier}' in {tkey}"),
                    &format!("valid tiers are {}.", TIERS.join(", ")),
                );
                continue;
            }
            match tn {
                // an empty tier map is valid and changes nothing
                Node::Leaf(leaf) if leaf.is_empty_value() => {}
                Node::Leaf(leaf) => ctx.bad(
                    &tkey,
                    Some(leaf.line),
                    &format!("{tkey} must be a map"),
                    "write inherits, counts or overlays under it.",
                ),
                Node::Map(map) => {
                    if let Some(entry) = tier_entry(ctx, skill, tier, &tkey, map) {
                        kept.insert(tier.to_string(), entry);
                    }
                }
            }
        }
        if !kept.is_empty() {
            out.insert(skill.to_string(), Yaml::Map(kept));
        }
    }
    if !out.is_empty() {
        ctx.set("tiers", Yaml::Map(out), node.line());
    }
}

/// One `tiers.<skill>.<tier>` map: its entry when `inherits`, `counts` or `overlays` kept anything.
fn tier_entry(
    ctx: &mut Resolver,
    skill: &str,
    tier: &str,
    tkey: &str,
    map: &MapNode,
) -> Option<Yaml> {
    for (field, node) in map.iter() {
        if !TIER_KEYS.contains(&field) {
            let path = ["tiers", skill, tier, field].map(str::to_string);
            ctx.unknown(&path, node, &TIER_KEYS, "tier");
        }
    }
    let mut inherits = None;
    if let Some(inh) = map.get("inherits")
        && let Some(leaf) = scalar_leaf(ctx, &format!("{tkey}.inherits"), inh)
    {
        match &leaf.value {
            Yaml::Str(t) if TIERS.contains(&t.as_str()) && t != tier => inherits = Some(t.clone()),
            Yaml::Null => {}
            other => ctx.bad(
                &format!("{tkey}.inherits"),
                Some(leaf.line),
                &format!(
                    "inherits '{}' in {tkey} is not a shipped tier other than itself",
                    other.py_str()
                ),
                &format!(
                    "write one of {}; the shipped baseline stands.",
                    TIERS.join(", ")
                ),
            ),
        }
    }
    let effective = inherits.as_deref().unwrap_or(tier);
    let mut counts = YMap::default();
    if let Some(cn) = map.get("counts") {
        count_entries(ctx, cn, (tkey, skill, tier, effective), &mut counts);
    }
    let mut overlays = YMap::default();
    match map.get("overlays") {
        Some(Node::Leaf(leaf)) if !is_empty_value(&leaf.value) => ctx.bad(
            &format!("{tkey}.overlays"),
            Some(leaf.line),
            &format!("{tkey}.overlays must be a map of axis to value"),
            "write `axis: value` pairs.",
        ),
        Some(Node::Map(axes)) => {
            for (axis, an) in axes.iter() {
                if let Some(leaf) = scalar_leaf(ctx, &format!("{tkey}.overlays.{axis}"), an)
                    && leaf.value != Yaml::Null
                {
                    overlays.insert(axis.to_string(), leaf.value.clone());
                }
            }
        }
        _ => {}
    }
    if inherits.is_none() && counts.is_empty() && overlays.is_empty() {
        return None;
    }
    let mut entry = YMap::default();
    entry.insert("inherits".into(), inherits.map_or(Yaml::Null, Yaml::Str));
    entry.insert("counts".into(), Yaml::Map(counts));
    entry.insert("overlays".into(), Yaml::Map(overlays));
    Some(Yaml::Map(entry))
}

/// What a `counts` phase key is checked against.
enum Phases {
    /// The phases of the tier's valid fork.
    Fork(Fork),
    /// The headings of the shipped tier file the entry reads (`None`: no such file).
    Shipped(Option<Vec<String>>),
}

fn count_entries(
    ctx: &mut Resolver,
    cn: &Node,
    (tkey, skill, tier, effective): (&str, &str, &str, &str),
    counts: &mut YMap,
) {
    let key = format!("{tkey}.counts");
    let cn = match cn {
        Node::Leaf(leaf) => {
            if !is_empty_value(&leaf.value) {
                ctx.bad(
                    &key,
                    Some(leaf.line),
                    &format!("{key} must be a map of <Phase>.<role> to a count"),
                    "write `Phase.role: n` pairs.",
                );
            }
            return;
        }
        Node::Map(map) => map,
    };
    let shipped: Option<Vec<String>> =
        phase_ids(skill, effective).map(|ids| ids.into_iter().map(|p| p.ident).collect());
    let valid_shipped = shipped
        .as_ref()
        .map(|ids| ids.iter().map(|i| norm_id(i)).collect::<Vec<_>>());
    let phases = ctx
        .forks
        .get(&(skill.to_string(), tier.to_string()))
        .map_or(Phases::Shipped(shipped.clone()), |f| {
            Phases::Fork(f.clone())
        });
    for (phase, pn) in cn.iter() {
        let Node::Map(roles) = pn else {
            let line = pn.line();
            ctx.bad(
                &format!("{key}.{phase}"),
                line,
                &format!("count key '{phase}' in {key} has no role"),
                "write <Phase>.<role[:focus]>: <int>.",
            );
            continue;
        };
        let at = first_leaf(pn, Vec::new()).1;
        let id = norm_id(phase);
        match &phases {
            Phases::Fork(fork) if !fork.phases.iter().any(|p| norm_id(p) == id) => {
                if valid_shipped.as_ref().is_none_or(|v| v.contains(&id)) {
                    ctx.warn(
                        "config-value",
                        &format!("{key}.{phase}"),
                        at,
                        format!(
                            "Error: phase '{phase}' in {key} was removed by workflow fork {}. Fix: drop the entry or restore the phase in the fork; the entry was ignored.",
                            fork.path
                        ),
                        Level::Warning,
                    );
                } else {
                    ctx.bad(
                        &format!("{key}.{phase}"),
                        at,
                        &format!("unknown phase '{phase}' in {key}"),
                        &format!(
                            "valid phases for the fork {} are {}.",
                            fork.path,
                            fork.phases.join(", ")
                        ),
                    );
                }
                continue;
            }
            Phases::Shipped(Some(ids))
                if !valid_shipped.as_ref().is_some_and(|v| v.contains(&id)) =>
            {
                ctx.bad(
                    &format!("{key}.{phase}"),
                    at,
                    &format!("unknown phase '{phase}' in {key}"),
                    &format!(
                        "valid phases for {skill} {effective} are {}.",
                        ids.join(", ")
                    ),
                );
                continue;
            }
            _ => {}
        }
        for (role, rn) in roles.iter() {
            count_role(ctx, &key, phase, (role, rn), counts);
        }
    }
}

/// One `<Phase>.<role>: n` entry of a counts map.
fn count_role(
    ctx: &mut Resolver,
    key: &str,
    phase: &str,
    (role, rn): (&str, &Node),
    counts: &mut YMap,
) {
    let rkey = format!("{key}.{phase}.{role}");
    let Some(leaf) = scalar_leaf(ctx, &rkey, rn) else {
        return;
    };
    let line = Some(leaf.line);
    if !ctx.role_ok(role) {
        ctx.bad_as(
            "config-role",
            &rkey,
            line,
            &format!("unknown role '{role}' in {key}"),
            "use a role from workers.md's role index.",
        );
        return;
    }
    let Yaml::Int(n) = &leaf.value else {
        bad_count(ctx, &rkey, leaf);
        return;
    };
    if n.cmp_i64(0) == Ordering::Less {
        bad_count(ctx, &rkey, leaf);
    } else if role == "reviewer:spec" && n.cmp_i64(0) == Ordering::Equal {
        ctx.bad_as(
            "config-never-spec",
            &rkey,
            line,
            &format!("{rkey}: 0 refused \u{2014} reviewer:spec cannot be removed (the traceability check is a contract gate)"),
            "drop the entry or write a count >= 1.",
        );
    } else {
        counts.insert(format!("{phase}.{role}"), leaf.value.clone());
    }
}

fn bad_count(ctx: &mut Resolver, rkey: &str, leaf: &Leaf) {
    ctx.bad(
        rkey,
        Some(leaf.line),
        &format!(
            "count '{}' at {rkey} is not an integer >= 0",
            leaf.value.py_str()
        ),
        "write a whole number from 0 up; this entry was ignored.",
    );
}

pub(super) fn workflows(ctx: &mut Resolver, node: &Node) {
    let Some(map) = top_map(ctx, node, "workflows") else {
        return;
    };
    let mut out = YMap::default();
    for (skill, sn) in map.iter() {
        let Some(skill_map) = skill_tiers(ctx, "workflows", (skill, sn)) else {
            continue;
        };
        let mut kept = YMap::default();
        for (tier, tn) in skill_map.iter() {
            let key = format!("workflows.{skill}.{tier}");
            if !TIERS.contains(&tier) {
                let line = first_leaf(tn, Vec::new()).1;
                ctx.bad(
                    &key,
                    line,
                    &format!("unknown tier '{tier}' in {key}"),
                    &format!("valid tiers are {}.", TIERS.join(", ")),
                );
                continue;
            }
            let Some(leaf) = scalar_leaf(ctx, &key, tn) else {
                continue;
            };
            let line = Some(leaf.line);
            let Yaml::Str(path) = &leaf.value else {
                bad_path(ctx, &key, line);
                continue;
            };
            if crate::py::py_strip(path).is_empty() {
                bad_path(ctx, &key, line);
            } else if !ctx.root.join(path).is_file() {
                ctx.bad(
                    &key,
                    line,
                    &format!("{key} names no readable file ('{path}')"),
                    "point it at an existing workflow file; the shipped tier file stands.",
                );
            } else {
                kept.insert(tier.to_string(), leaf.value.clone());
                let (mut errs, mut warns) = (Vec::new(), Vec::new());
                let wf = check_workflow(ctx, (skill, tier), path, &mut errs, &mut warns);
                // a failed fork falls back to the shipped file
                if let Some(wf) = wf.filter(|w| errs.is_empty() && !w.rows.is_empty()) {
                    ctx.forks.insert(
                        (skill.to_string(), tier.to_string()),
                        Fork {
                            path: path.clone(),
                            phases: wf.rows.into_iter().map(|r| r.phase).collect(),
                        },
                    );
                }
            }
        }
        if !kept.is_empty() {
            out.insert(skill.to_string(), Yaml::Map(kept));
        }
    }
    if !out.is_empty() {
        ctx.set("workflows", Yaml::Map(out), node.line());
    }
}

fn bad_path(ctx: &mut Resolver, key: &str, line: Option<usize>) {
    ctx.bad(
        key,
        line,
        &format!("{key} must be a path to a markdown file"),
        "write the workflow file path.",
    );
}
