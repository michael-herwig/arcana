//! The scalar sections of the block: `limits`, `models`, `adversary`,
//! `finder` and `research-axes`. Each reader keeps the default and warns
//! on a malformed value (merge rule 9) and clamps one above a ceiling.

use std::cmp::Ordering;
use std::collections::HashMap;

use super::ctx::{Level, Resolver};
use super::tree::{Leaf, MapNode, Node, first_leaf};
use super::vocab::{
    CLASSES, DOORS_KEY, FINDER_ARG_MAX, FINDER_KEYS, LIMITS_KEYS, LOOP_CAP, Source, TIMEOUT_CAP,
};
use super::yaml::{YMap, Yaml};
use crate::glob;
use crate::py::py_strip;

/// The leaf, or `None` after warning that a map sits where a scalar belongs.
pub(super) fn scalar_leaf<'a>(ctx: &mut Resolver, key: &str, node: &'a Node) -> Option<&'a Leaf> {
    match node {
        Node::Leaf(leaf) => Some(leaf),
        Node::Map(_) => {
            let line = first_leaf(node, Vec::new()).1;
            ctx.bad(
                key,
                line,
                &format!("key '{key}' is a map, not a value"),
                "write a single value; the default stands.",
            );
            None
        }
    }
}

/// The items of a list of strings (a whole number reads as its digits); `None` after a warning otherwise.
pub(super) fn str_list(
    ctx: &mut Resolver,
    key: &str,
    leaf: &Leaf,
    what: &str,
) -> Option<Vec<String>> {
    if let Yaml::List(items) = &leaf.value {
        let texts: Option<Vec<String>> = items
            .iter()
            .map(|item| match item {
                Yaml::Str(s) => Some(s.clone()),
                Yaml::Int(n) => Some(n.to_string()),
                _ => None,
            })
            .collect();
        if texts.is_some() {
            return texts;
        }
    }
    ctx.bad(
        key,
        Some(leaf.line),
        &format!("{key} must be a list of strings"),
        &format!("write {what}; the default stands."),
    );
    None
}

/// The text of a string value that is not blank.
pub(super) fn filled(value: &Yaml) -> Option<&str> {
    match value {
        Yaml::Str(s) if !py_strip(s).is_empty() => Some(s),
        _ => None,
    }
}

pub(super) fn limits(ctx: &mut Resolver, node: &Node) {
    let Node::Map(map) = node else {
        ctx.bad(
            "limits",
            node.line(),
            "'limits' must be a map",
            "nest its keys under it; defaults stand.",
        );
        return;
    };
    for name in LIMITS_KEYS {
        let Some(n) = map.get(name) else { continue };
        let key = format!("limits.{name}");
        let Some(leaf) = scalar_leaf(ctx, &key, n) else {
            continue;
        };
        let line = Some(leaf.line);
        let shown = leaf.value.py_str();
        let int = match &leaf.value {
            Yaml::Int(n) => Some(n),
            _ => None,
        };
        if name == "max-workers" {
            let auto = matches!(&leaf.value, Yaml::Str(s) if s == "auto");
            if auto || int.is_some_and(|n| n.cmp_i64(1) != Ordering::Less) {
                ctx.set(&key, leaf.value.clone(), line);
            } else {
                ctx.bad(
                    &key,
                    line,
                    &format!("{key} '{shown}' is neither 'auto' nor an integer >= 1"),
                    "write 'auto' or a whole number from 1 up; the default 'auto' stands.",
                );
            }
            continue;
        }
        let ceiling = match name {
            "loop-rounds" => Some(LOOP_CAP),
            "adversary-timeout" => Some(TIMEOUT_CAP),
            _ => None,
        };
        match int {
            Some(n) if n.cmp_i64(1) != Ordering::Less => {
                match ceiling.filter(|&cap| n.cmp_i64(cap) == Ordering::Greater) {
                    Some(cap) => clamp(ctx, name, &key, line, cap, &shown),
                    None => ctx.set(&key, leaf.value.clone(), line),
                }
            }
            _ => {
                let default = ctx.values.get(&key).map_or_default(|e| e.value.py_str());
                ctx.bad(
                    &key,
                    line,
                    &format!("{key} '{shown}' is not an integer >= 1"),
                    &format!("write a whole number from 1 up; the default ({default}) stands."),
                );
            }
        }
    }
}

/// A well-formed value above its ceiling: read as the ceiling, announced and warned.
fn clamp(ctx: &mut Resolver, name: &str, key: &str, line: Option<usize>, cap: i64, written: &str) {
    ctx.set_as(
        key,
        Yaml::Int(cap.into()),
        line,
        Source::Clamped,
        Some(format!("ceiling {cap}; {written} written")),
    );
    ctx.announcements.push(format!(
        "{} {cap} (clamped from {written} \u{b7} hex.md preference)",
        name.replace('-', " ")
    ));
    ctx.warn(
        "config-value",
        key,
        line,
        format!("{key}: {written} is above the ceiling and was clamped to {cap}."),
        Level::Warning,
    );
}

pub(super) fn models(ctx: &mut Resolver, node: &Node, legacy: &HashMap<String, String>) {
    let Node::Map(map) = node else {
        ctx.bad(
            "models",
            node.line(),
            "'models' must be a map",
            "nest its keys under it; defaults stand.",
        );
        return;
    };
    let mut renamed = Vec::new();
    for name in CLASSES {
        let Some(n) = map.get(name) else { continue };
        let key = format!("models.{name}");
        let Some(leaf) = scalar_leaf(ctx, &key, n) else {
            continue;
        };
        if filled(&leaf.value).is_some() {
            if let Some(old) = legacy.get(name) {
                let why = format!(
                    "read from models.{old} (vocabulary v{})",
                    ctx.written_text()
                );
                ctx.set_as(
                    &key,
                    leaf.value.clone(),
                    Some(leaf.line),
                    Source::Legacy,
                    Some(why),
                );
                renamed.push(format!("models.{old} as models.{name}"));
            } else {
                ctx.set(&key, leaf.value.clone(), Some(leaf.line));
            }
        } else if leaf.value != Yaml::Null {
            ctx.bad(
                &key,
                Some(leaf.line),
                &format!("{key} must be a model name string"),
                "write the literal model name; unset stands.",
            );
        }
    }
    if !renamed.is_empty() {
        let written = ctx.written_text();
        ctx.announcements.push(format!(
            "{} read (vocabulary v{written}); the block is not rewritten.",
            renamed.join(" and ")
        ));
    }
    if let Some(ov) = map.get("overrides") {
        overrides(ctx, ov);
    }
}

fn overrides(ctx: &mut Resolver, node: &Node) {
    let ov = match node {
        Node::Leaf(leaf) => {
            if leaf.value == Yaml::Map(YMap::default()) {
                ctx.set("models.overrides", leaf.value.clone(), Some(leaf.line));
            } else if leaf.value != Yaml::Null {
                ctx.bad(
                    "models.overrides",
                    Some(leaf.line),
                    "models.overrides must be a map of role to class",
                    "write `role: class` pairs; the default {} stands.",
                );
            }
            return;
        }
        Node::Map(map) => map,
    };
    let mut kept = YMap::default();
    for (role, n) in ov.iter() {
        let key = format!("models.overrides.{role}");
        let Some(leaf) = scalar_leaf(ctx, &key, n) else {
            continue;
        };
        let line = Some(leaf.line);
        if !ctx.role_ok(role) {
            ctx.bad_as(
                "config-role",
                &key,
                line,
                &format!("unknown role '{role}' in models.overrides"),
                &format!(
                    "use a role from workers.md's role index or add .agents/workers/{role}.md."
                ),
            );
        } else if !matches!(&leaf.value, Yaml::Str(c) if CLASSES.contains(&c.as_str())) {
            ctx.bad(
                &key,
                line,
                &format!("'{}' is not a model class", leaf.value.py_str()),
                &format!(
                    "use one of {}; this override was ignored.",
                    CLASSES.join(", ")
                ),
            );
        } else {
            kept.insert(role.to_string(), leaf.value.clone());
        }
    }
    if !kept.is_empty() {
        ctx.set("models.overrides", Yaml::Map(kept), ov.line);
    }
}

pub(super) fn adversary(ctx: &mut Resolver, node: &Node) {
    let Some(leaf) = scalar_leaf(ctx, "adversary", node) else {
        return;
    };
    let names = matches!(&leaf.value, Yaml::List(items) if !items.is_empty()
        && items.iter().all(|x| filled(x).is_some()));
    if filled(&leaf.value).is_some() || names {
        ctx.set("adversary", leaf.value.clone(), Some(leaf.line));
    } else if leaf.value != Yaml::Null {
        ctx.bad(
            "adversary",
            Some(leaf.line),
            "adversary must be a skill name, a list of skill names, or 'none'",
            "write one of those; the per-tier default stands.",
        );
    }
}

/// `[A-Za-z0-9 _.=-]*`, whole string.
fn finder_arg(text: &str) -> bool {
    text.chars().count() <= FINDER_ARG_MAX
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || " _.=-".contains(c))
}

pub(super) fn finder(ctx: &mut Resolver, node: &Node) {
    let Node::Map(map) = node else {
        ctx.bad(
            "finder",
            node.line(),
            "finder must be a map of skill, high and xhigh",
            "write `skill`, `high` and `xhigh` under it; no finder is used.",
        );
        return;
    };
    let mut got = YMap::default();
    let mut ok = true;
    for name in FINDER_KEYS {
        let key = format!("finder.{name}");
        let Some(n) = map.get(name) else { continue };
        let Some(leaf) = scalar_leaf(ctx, &key, n) else {
            ok = false;
            continue;
        };
        let valid = match &leaf.value {
            Yaml::Str(v) if name == "skill" => !py_strip(v).is_empty(),
            Yaml::Str(v) => finder_arg(v),
            _ => false,
        };
        if valid {
            got.insert(name.to_string(), leaf.value.clone());
        } else {
            ok = false;
            let what = if name == "skill" {
                "a skill name".to_string()
            } else {
                format!(
                    "an argument string of letters, digits, space and - _ . = (at most {FINDER_ARG_MAX} characters)"
                )
            };
            ctx.bad(
                &key,
                Some(leaf.line),
                &format!("{key} must be {what}"),
                "write one; no finder is used.",
            );
        }
    }
    if !ok || got.is_empty() {
        return; // `finder: {}` is unset
    }
    let at = own_line(map, node);
    let missing: Vec<&str> = FINDER_KEYS
        .iter()
        .copied()
        .filter(|n| !got.contains_key(n))
        .collect();
    if missing.is_empty() {
        ctx.set("finder", Yaml::Map(got), at);
    } else {
        ctx.bad(
            "finder",
            at,
            &format!("finder is missing {}", missing.join(", ")),
            "write all of skill, high and xhigh; no finder is used.",
        );
    }
}

/// Python's `node.line or _first_leaf(node, ())[1]`.
fn own_line(map: &MapNode, node: &Node) -> Option<usize> {
    map.line
        .filter(|&l| l != 0)
        .or_else(|| first_leaf(node, Vec::new()).1)
}

/// `one-way-doors`: a list of repository globs; one malformed glob drops the whole key.
pub(super) fn one_way_doors(ctx: &mut Resolver, node: &Node) {
    let Some(leaf) = scalar_leaf(ctx, DOORS_KEY, node) else {
        return;
    };
    if leaf.value == Yaml::Null {
        return;
    }
    let Some(globs) = str_list(ctx, DOORS_KEY, leaf, "a list of repository globs") else {
        return;
    };
    let malformed: Vec<&String> = globs.iter().filter(|g| !glob::is_valid(g)).collect();
    for bad in &malformed {
        ctx.bad(
            DOORS_KEY,
            Some(leaf.line),
            &format!("{DOORS_KEY} glob '{bad}' is malformed"),
            "write a relative glob with no empty, '.' or '..' segment and '**' only as a whole segment; the key is ignored.",
        );
    }
    if malformed.is_empty() {
        ctx.set(
            DOORS_KEY,
            Yaml::List(globs.into_iter().map(Yaml::Str).collect()),
            Some(leaf.line),
        );
    }
}

pub(super) fn research_axes(ctx: &mut Resolver, node: &Node) {
    let Some(leaf) = scalar_leaf(ctx, "research-axes", node) else {
        return;
    };
    if leaf.value == Yaml::Null {
        return;
    }
    if let Some(axes) = str_list(ctx, "research-axes", leaf, "a list of strings") {
        ctx.set(
            "research-axes",
            Yaml::List(axes.into_iter().map(Yaml::Str).collect()),
            Some(leaf.line),
        );
    }
}
