//! `route`: mechanical routing of retro proposals; reads only.

use std::collections::BTreeSet;

use serde_json::{Map, Value, json};

use super::Die;
use super::inputs::{load_json, py_repr};
use super::store::emit;
use crate::py::{py_strip, repr};

/// Protected gate files, matched on the target path's trailing components.
const PROTECTED_FILES: [&str; 8] = [
    "hex-core/references/finalize.md",
    "hex-core/references/protocol.md",
    "hex-core/references/severity.md",
    "hex-core/references/adversary.md",
    "hex-core/references/loop.md",
    "hex-core/references/verify.md",
    "hex-loop/assets/goal-prompt.md",
    "hex-state.md",
];
/// Gate code and the cases an edit is replayed against: any file below one of these directories.
const PROTECTED_DIRS: [&str; 4] = [
    "hex-core/scripts",
    "hex-core/workflows",
    "hex-guard",
    "evals",
];

fn brief() -> String {
    format!(
        "Protected gate files \u{2014} {} \u{2014} and every file below a directory {} are routed candidate and deferred, \
         whatever the size, even inside an allow-listed directory; a proposal with one such target is \
         candidate whole. A retro proposal may be applied or routed in-loop only when every target path \
         lies inside a path-sourced skill or rule source directory (`grim status --format json` item \
         `source: path: <p>`, `<p>` inside the repo); every other target is routed candidate and deferred.",
        PROTECTED_FILES.join(", "),
        PROTECTED_DIRS.join(", ")
    )
}

type Parts = Vec<String>;

/// Characters whose full case fold differs from their lower case, sorted by code point.
/// Generated (297 entries, Python 3.14, Unicode 16.0) by
/// `python3 -c "[print(hex(c), ascii(chr(c).casefold())) for c in range(0x110000) if chr(c).casefold() != chr(c).lower()]"`.
const FOLDS: &[(char, &str)] = &[
    ('\u{b5}', "\u{3bc}"),
    ('\u{df}', "\u{73}\u{73}"),
    ('\u{149}', "\u{2bc}\u{6e}"),
    ('\u{17f}', "\u{73}"),
    ('\u{1f0}', "\u{6a}\u{30c}"),
    ('\u{345}', "\u{3b9}"),
    ('\u{390}', "\u{3b9}\u{308}\u{301}"),
    ('\u{3b0}', "\u{3c5}\u{308}\u{301}"),
    ('\u{3c2}', "\u{3c3}"),
    ('\u{3d0}', "\u{3b2}"),
    ('\u{3d1}', "\u{3b8}"),
    ('\u{3d5}', "\u{3c6}"),
    ('\u{3d6}', "\u{3c0}"),
    ('\u{3f0}', "\u{3ba}"),
    ('\u{3f1}', "\u{3c1}"),
    ('\u{3f5}', "\u{3b5}"),
    ('\u{587}', "\u{565}\u{582}"),
    ('\u{13a0}', "\u{13a0}"),
    ('\u{13a1}', "\u{13a1}"),
    ('\u{13a2}', "\u{13a2}"),
    ('\u{13a3}', "\u{13a3}"),
    ('\u{13a4}', "\u{13a4}"),
    ('\u{13a5}', "\u{13a5}"),
    ('\u{13a6}', "\u{13a6}"),
    ('\u{13a7}', "\u{13a7}"),
    ('\u{13a8}', "\u{13a8}"),
    ('\u{13a9}', "\u{13a9}"),
    ('\u{13aa}', "\u{13aa}"),
    ('\u{13ab}', "\u{13ab}"),
    ('\u{13ac}', "\u{13ac}"),
    ('\u{13ad}', "\u{13ad}"),
    ('\u{13ae}', "\u{13ae}"),
    ('\u{13af}', "\u{13af}"),
    ('\u{13b0}', "\u{13b0}"),
    ('\u{13b1}', "\u{13b1}"),
    ('\u{13b2}', "\u{13b2}"),
    ('\u{13b3}', "\u{13b3}"),
    ('\u{13b4}', "\u{13b4}"),
    ('\u{13b5}', "\u{13b5}"),
    ('\u{13b6}', "\u{13b6}"),
    ('\u{13b7}', "\u{13b7}"),
    ('\u{13b8}', "\u{13b8}"),
    ('\u{13b9}', "\u{13b9}"),
    ('\u{13ba}', "\u{13ba}"),
    ('\u{13bb}', "\u{13bb}"),
    ('\u{13bc}', "\u{13bc}"),
    ('\u{13bd}', "\u{13bd}"),
    ('\u{13be}', "\u{13be}"),
    ('\u{13bf}', "\u{13bf}"),
    ('\u{13c0}', "\u{13c0}"),
    ('\u{13c1}', "\u{13c1}"),
    ('\u{13c2}', "\u{13c2}"),
    ('\u{13c3}', "\u{13c3}"),
    ('\u{13c4}', "\u{13c4}"),
    ('\u{13c5}', "\u{13c5}"),
    ('\u{13c6}', "\u{13c6}"),
    ('\u{13c7}', "\u{13c7}"),
    ('\u{13c8}', "\u{13c8}"),
    ('\u{13c9}', "\u{13c9}"),
    ('\u{13ca}', "\u{13ca}"),
    ('\u{13cb}', "\u{13cb}"),
    ('\u{13cc}', "\u{13cc}"),
    ('\u{13cd}', "\u{13cd}"),
    ('\u{13ce}', "\u{13ce}"),
    ('\u{13cf}', "\u{13cf}"),
    ('\u{13d0}', "\u{13d0}"),
    ('\u{13d1}', "\u{13d1}"),
    ('\u{13d2}', "\u{13d2}"),
    ('\u{13d3}', "\u{13d3}"),
    ('\u{13d4}', "\u{13d4}"),
    ('\u{13d5}', "\u{13d5}"),
    ('\u{13d6}', "\u{13d6}"),
    ('\u{13d7}', "\u{13d7}"),
    ('\u{13d8}', "\u{13d8}"),
    ('\u{13d9}', "\u{13d9}"),
    ('\u{13da}', "\u{13da}"),
    ('\u{13db}', "\u{13db}"),
    ('\u{13dc}', "\u{13dc}"),
    ('\u{13dd}', "\u{13dd}"),
    ('\u{13de}', "\u{13de}"),
    ('\u{13df}', "\u{13df}"),
    ('\u{13e0}', "\u{13e0}"),
    ('\u{13e1}', "\u{13e1}"),
    ('\u{13e2}', "\u{13e2}"),
    ('\u{13e3}', "\u{13e3}"),
    ('\u{13e4}', "\u{13e4}"),
    ('\u{13e5}', "\u{13e5}"),
    ('\u{13e6}', "\u{13e6}"),
    ('\u{13e7}', "\u{13e7}"),
    ('\u{13e8}', "\u{13e8}"),
    ('\u{13e9}', "\u{13e9}"),
    ('\u{13ea}', "\u{13ea}"),
    ('\u{13eb}', "\u{13eb}"),
    ('\u{13ec}', "\u{13ec}"),
    ('\u{13ed}', "\u{13ed}"),
    ('\u{13ee}', "\u{13ee}"),
    ('\u{13ef}', "\u{13ef}"),
    ('\u{13f0}', "\u{13f0}"),
    ('\u{13f1}', "\u{13f1}"),
    ('\u{13f2}', "\u{13f2}"),
    ('\u{13f3}', "\u{13f3}"),
    ('\u{13f4}', "\u{13f4}"),
    ('\u{13f5}', "\u{13f5}"),
    ('\u{13f8}', "\u{13f0}"),
    ('\u{13f9}', "\u{13f1}"),
    ('\u{13fa}', "\u{13f2}"),
    ('\u{13fb}', "\u{13f3}"),
    ('\u{13fc}', "\u{13f4}"),
    ('\u{13fd}', "\u{13f5}"),
    ('\u{1c80}', "\u{432}"),
    ('\u{1c81}', "\u{434}"),
    ('\u{1c82}', "\u{43e}"),
    ('\u{1c83}', "\u{441}"),
    ('\u{1c84}', "\u{442}"),
    ('\u{1c85}', "\u{442}"),
    ('\u{1c86}', "\u{44a}"),
    ('\u{1c87}', "\u{463}"),
    ('\u{1c88}', "\u{a64b}"),
    ('\u{1e96}', "\u{68}\u{331}"),
    ('\u{1e97}', "\u{74}\u{308}"),
    ('\u{1e98}', "\u{77}\u{30a}"),
    ('\u{1e99}', "\u{79}\u{30a}"),
    ('\u{1e9a}', "\u{61}\u{2be}"),
    ('\u{1e9b}', "\u{1e61}"),
    ('\u{1e9e}', "\u{73}\u{73}"),
    ('\u{1f50}', "\u{3c5}\u{313}"),
    ('\u{1f52}', "\u{3c5}\u{313}\u{300}"),
    ('\u{1f54}', "\u{3c5}\u{313}\u{301}"),
    ('\u{1f56}', "\u{3c5}\u{313}\u{342}"),
    ('\u{1f80}', "\u{1f00}\u{3b9}"),
    ('\u{1f81}', "\u{1f01}\u{3b9}"),
    ('\u{1f82}', "\u{1f02}\u{3b9}"),
    ('\u{1f83}', "\u{1f03}\u{3b9}"),
    ('\u{1f84}', "\u{1f04}\u{3b9}"),
    ('\u{1f85}', "\u{1f05}\u{3b9}"),
    ('\u{1f86}', "\u{1f06}\u{3b9}"),
    ('\u{1f87}', "\u{1f07}\u{3b9}"),
    ('\u{1f88}', "\u{1f00}\u{3b9}"),
    ('\u{1f89}', "\u{1f01}\u{3b9}"),
    ('\u{1f8a}', "\u{1f02}\u{3b9}"),
    ('\u{1f8b}', "\u{1f03}\u{3b9}"),
    ('\u{1f8c}', "\u{1f04}\u{3b9}"),
    ('\u{1f8d}', "\u{1f05}\u{3b9}"),
    ('\u{1f8e}', "\u{1f06}\u{3b9}"),
    ('\u{1f8f}', "\u{1f07}\u{3b9}"),
    ('\u{1f90}', "\u{1f20}\u{3b9}"),
    ('\u{1f91}', "\u{1f21}\u{3b9}"),
    ('\u{1f92}', "\u{1f22}\u{3b9}"),
    ('\u{1f93}', "\u{1f23}\u{3b9}"),
    ('\u{1f94}', "\u{1f24}\u{3b9}"),
    ('\u{1f95}', "\u{1f25}\u{3b9}"),
    ('\u{1f96}', "\u{1f26}\u{3b9}"),
    ('\u{1f97}', "\u{1f27}\u{3b9}"),
    ('\u{1f98}', "\u{1f20}\u{3b9}"),
    ('\u{1f99}', "\u{1f21}\u{3b9}"),
    ('\u{1f9a}', "\u{1f22}\u{3b9}"),
    ('\u{1f9b}', "\u{1f23}\u{3b9}"),
    ('\u{1f9c}', "\u{1f24}\u{3b9}"),
    ('\u{1f9d}', "\u{1f25}\u{3b9}"),
    ('\u{1f9e}', "\u{1f26}\u{3b9}"),
    ('\u{1f9f}', "\u{1f27}\u{3b9}"),
    ('\u{1fa0}', "\u{1f60}\u{3b9}"),
    ('\u{1fa1}', "\u{1f61}\u{3b9}"),
    ('\u{1fa2}', "\u{1f62}\u{3b9}"),
    ('\u{1fa3}', "\u{1f63}\u{3b9}"),
    ('\u{1fa4}', "\u{1f64}\u{3b9}"),
    ('\u{1fa5}', "\u{1f65}\u{3b9}"),
    ('\u{1fa6}', "\u{1f66}\u{3b9}"),
    ('\u{1fa7}', "\u{1f67}\u{3b9}"),
    ('\u{1fa8}', "\u{1f60}\u{3b9}"),
    ('\u{1fa9}', "\u{1f61}\u{3b9}"),
    ('\u{1faa}', "\u{1f62}\u{3b9}"),
    ('\u{1fab}', "\u{1f63}\u{3b9}"),
    ('\u{1fac}', "\u{1f64}\u{3b9}"),
    ('\u{1fad}', "\u{1f65}\u{3b9}"),
    ('\u{1fae}', "\u{1f66}\u{3b9}"),
    ('\u{1faf}', "\u{1f67}\u{3b9}"),
    ('\u{1fb2}', "\u{1f70}\u{3b9}"),
    ('\u{1fb3}', "\u{3b1}\u{3b9}"),
    ('\u{1fb4}', "\u{3ac}\u{3b9}"),
    ('\u{1fb6}', "\u{3b1}\u{342}"),
    ('\u{1fb7}', "\u{3b1}\u{342}\u{3b9}"),
    ('\u{1fbc}', "\u{3b1}\u{3b9}"),
    ('\u{1fbe}', "\u{3b9}"),
    ('\u{1fc2}', "\u{1f74}\u{3b9}"),
    ('\u{1fc3}', "\u{3b7}\u{3b9}"),
    ('\u{1fc4}', "\u{3ae}\u{3b9}"),
    ('\u{1fc6}', "\u{3b7}\u{342}"),
    ('\u{1fc7}', "\u{3b7}\u{342}\u{3b9}"),
    ('\u{1fcc}', "\u{3b7}\u{3b9}"),
    ('\u{1fd2}', "\u{3b9}\u{308}\u{300}"),
    ('\u{1fd3}', "\u{3b9}\u{308}\u{301}"),
    ('\u{1fd6}', "\u{3b9}\u{342}"),
    ('\u{1fd7}', "\u{3b9}\u{308}\u{342}"),
    ('\u{1fe2}', "\u{3c5}\u{308}\u{300}"),
    ('\u{1fe3}', "\u{3c5}\u{308}\u{301}"),
    ('\u{1fe4}', "\u{3c1}\u{313}"),
    ('\u{1fe6}', "\u{3c5}\u{342}"),
    ('\u{1fe7}', "\u{3c5}\u{308}\u{342}"),
    ('\u{1ff2}', "\u{1f7c}\u{3b9}"),
    ('\u{1ff3}', "\u{3c9}\u{3b9}"),
    ('\u{1ff4}', "\u{3ce}\u{3b9}"),
    ('\u{1ff6}', "\u{3c9}\u{342}"),
    ('\u{1ff7}', "\u{3c9}\u{342}\u{3b9}"),
    ('\u{1ffc}', "\u{3c9}\u{3b9}"),
    ('\u{ab70}', "\u{13a0}"),
    ('\u{ab71}', "\u{13a1}"),
    ('\u{ab72}', "\u{13a2}"),
    ('\u{ab73}', "\u{13a3}"),
    ('\u{ab74}', "\u{13a4}"),
    ('\u{ab75}', "\u{13a5}"),
    ('\u{ab76}', "\u{13a6}"),
    ('\u{ab77}', "\u{13a7}"),
    ('\u{ab78}', "\u{13a8}"),
    ('\u{ab79}', "\u{13a9}"),
    ('\u{ab7a}', "\u{13aa}"),
    ('\u{ab7b}', "\u{13ab}"),
    ('\u{ab7c}', "\u{13ac}"),
    ('\u{ab7d}', "\u{13ad}"),
    ('\u{ab7e}', "\u{13ae}"),
    ('\u{ab7f}', "\u{13af}"),
    ('\u{ab80}', "\u{13b0}"),
    ('\u{ab81}', "\u{13b1}"),
    ('\u{ab82}', "\u{13b2}"),
    ('\u{ab83}', "\u{13b3}"),
    ('\u{ab84}', "\u{13b4}"),
    ('\u{ab85}', "\u{13b5}"),
    ('\u{ab86}', "\u{13b6}"),
    ('\u{ab87}', "\u{13b7}"),
    ('\u{ab88}', "\u{13b8}"),
    ('\u{ab89}', "\u{13b9}"),
    ('\u{ab8a}', "\u{13ba}"),
    ('\u{ab8b}', "\u{13bb}"),
    ('\u{ab8c}', "\u{13bc}"),
    ('\u{ab8d}', "\u{13bd}"),
    ('\u{ab8e}', "\u{13be}"),
    ('\u{ab8f}', "\u{13bf}"),
    ('\u{ab90}', "\u{13c0}"),
    ('\u{ab91}', "\u{13c1}"),
    ('\u{ab92}', "\u{13c2}"),
    ('\u{ab93}', "\u{13c3}"),
    ('\u{ab94}', "\u{13c4}"),
    ('\u{ab95}', "\u{13c5}"),
    ('\u{ab96}', "\u{13c6}"),
    ('\u{ab97}', "\u{13c7}"),
    ('\u{ab98}', "\u{13c8}"),
    ('\u{ab99}', "\u{13c9}"),
    ('\u{ab9a}', "\u{13ca}"),
    ('\u{ab9b}', "\u{13cb}"),
    ('\u{ab9c}', "\u{13cc}"),
    ('\u{ab9d}', "\u{13cd}"),
    ('\u{ab9e}', "\u{13ce}"),
    ('\u{ab9f}', "\u{13cf}"),
    ('\u{aba0}', "\u{13d0}"),
    ('\u{aba1}', "\u{13d1}"),
    ('\u{aba2}', "\u{13d2}"),
    ('\u{aba3}', "\u{13d3}"),
    ('\u{aba4}', "\u{13d4}"),
    ('\u{aba5}', "\u{13d5}"),
    ('\u{aba6}', "\u{13d6}"),
    ('\u{aba7}', "\u{13d7}"),
    ('\u{aba8}', "\u{13d8}"),
    ('\u{aba9}', "\u{13d9}"),
    ('\u{abaa}', "\u{13da}"),
    ('\u{abab}', "\u{13db}"),
    ('\u{abac}', "\u{13dc}"),
    ('\u{abad}', "\u{13dd}"),
    ('\u{abae}', "\u{13de}"),
    ('\u{abaf}', "\u{13df}"),
    ('\u{abb0}', "\u{13e0}"),
    ('\u{abb1}', "\u{13e1}"),
    ('\u{abb2}', "\u{13e2}"),
    ('\u{abb3}', "\u{13e3}"),
    ('\u{abb4}', "\u{13e4}"),
    ('\u{abb5}', "\u{13e5}"),
    ('\u{abb6}', "\u{13e6}"),
    ('\u{abb7}', "\u{13e7}"),
    ('\u{abb8}', "\u{13e8}"),
    ('\u{abb9}', "\u{13e9}"),
    ('\u{abba}', "\u{13ea}"),
    ('\u{abbb}', "\u{13eb}"),
    ('\u{abbc}', "\u{13ec}"),
    ('\u{abbd}', "\u{13ed}"),
    ('\u{abbe}', "\u{13ee}"),
    ('\u{abbf}', "\u{13ef}"),
    ('\u{fb00}', "\u{66}\u{66}"),
    ('\u{fb01}', "\u{66}\u{69}"),
    ('\u{fb02}', "\u{66}\u{6c}"),
    ('\u{fb03}', "\u{66}\u{66}\u{69}"),
    ('\u{fb04}', "\u{66}\u{66}\u{6c}"),
    ('\u{fb05}', "\u{73}\u{74}"),
    ('\u{fb06}', "\u{73}\u{74}"),
    ('\u{fb13}', "\u{574}\u{576}"),
    ('\u{fb14}', "\u{574}\u{565}"),
    ('\u{fb15}', "\u{574}\u{56b}"),
    ('\u{fb16}', "\u{57e}\u{576}"),
    ('\u{fb17}', "\u{574}\u{56d}"),
];

/// Python's `str.casefold`: the full fold from [`FOLDS`], else the lower case.
fn casefold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        let hit = FOLDS
            .binary_search_by_key(&c, |(k, _)| *k)
            .ok()
            .and_then(|i| FOLDS.get(i));
        match hit {
            Some((_, folded)) => out.push_str(folded),
            None => out.extend(c.to_lowercase()),
        }
    }
    out
}

/// Case-folded components of a repo-relative path; exit 2 on anything else.
fn rel_parts(path: &Value, what: &str) -> Result<Parts, Die> {
    let shown = py_repr(path);
    let text = path.as_str().filter(|p| {
        let drive = p.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
            && p.as_bytes().get(1) == Some(&b':');
        !p.is_empty()
            && !p.chars().any(|c| u32::from(c) < 32 || u32::from(c) == 127)
            && !p.starts_with(['/', '\\'])
            && !drive
    });
    let Some(text) = text else {
        return Err(Die::invalid(format!(
            "route: {what} {shown} is not a repo-relative path"
        )));
    };
    let parts: Vec<&str> = text
        .split(['/', '\\'])
        .filter(|x| !x.is_empty() && *x != ".")
        .collect();
    if parts.contains(&"..") {
        return Err(Die::invalid(format!("route: {what} {shown} contains ..")));
    }
    Ok(parts.into_iter().map(casefold).collect())
}

fn fixed(list: &[&str]) -> Result<Vec<Parts>, Die> {
    list.iter()
        .map(|x| rel_parts(&Value::String((*x).to_owned()), "protected"))
        .collect()
}

/// The checked top of a proposals file.
struct Plan<'a> {
    mode: &'a str,
    sources: &'a [Value],
    proposals: &'a [Value],
}

fn plan(doc: &Value) -> Result<Plan<'_>, Die> {
    let ok_v = doc
        .get("v")
        .is_some_and(|v| v.as_i64() == Some(1) || v.as_u64() == Some(1));
    if !doc.is_object() || !ok_v {
        return Err(Die::invalid(
            "route: input must be an object with v 1".to_owned(),
        ));
    }
    let mode = doc.get("mode").and_then(Value::as_str);
    let Some(mode) = mode.filter(|m| ["interactive", "loop"].contains(m)) else {
        return Err(Die::invalid(
            "route: mode must be interactive or loop".to_owned(),
        ));
    };
    match (
        doc.get("sources").and_then(Value::as_array),
        doc.get("proposals").and_then(Value::as_array),
    ) {
        (Some(sources), Some(proposals)) => Ok(Plan {
            mode,
            sources,
            proposals,
        }),
        _ => Err(Die::invalid(
            "route: sources and proposals must be lists".to_owned(),
        )),
    }
}

/// What the targets of one proposal say about it.
#[derive(Default)]
struct Scan {
    protected: Vec<String>,
    outside: Vec<String>,
    paths: BTreeSet<Parts>,
    prefs: bool,
    retro: bool,
}

struct Rules {
    roots: Vec<Parts>,
    files: Vec<Parts>,
    dirs: Vec<Parts>,
}

fn scan(pid: &str, targets: &[Value], rules: &Rules) -> Result<Scan, Die> {
    let mut found = Scan::default();
    for target in targets {
        let Some(t) = target.as_str() else {
            return Err(Die::invalid(format!(
                "route: {pid}: target {} is not a string",
                py_repr(target)
            )));
        };
        let (path, anchor) = t.split_once('#').unwrap_or((t, ""));
        let parts = rel_parts(&Value::String(path.to_owned()), &format!("{pid}: target"))?;
        let Some((last, dirs)) = parts.split_last() else {
            return Err(Die::invalid(format!(
                "route: {pid}: target {} names no file",
                repr(t)
            )));
        };
        found.paths.insert(parts.clone());
        let in_dir = rules
            .dirs
            .iter()
            .any(|q| dirs.windows(q.len()).any(|w| w == q.as_slice()));
        if rules.files.iter().any(|q| parts.ends_with(q)) || in_dir {
            found.protected.push(t.to_owned());
        }
        if !rules.roots.iter().any(|r| parts.starts_with(r)) {
            found.outside.push(t.to_owned());
        }
        found.retro |= dirs.iter().any(|d| d == "hex-retro");
        found.prefs |= last == "hex.md" && casefold(py_strip(anchor)) == "preferences";
    }
    Ok(found)
}

fn route_of(mode: &str, found: &Scan, small: bool) -> &'static str {
    if found.prefs {
        "candidate"
    } else if mode == "interactive" {
        "ask"
    } else if !found.protected.is_empty() || !found.outside.is_empty() || found.retro {
        "candidate"
    } else if small {
        "apply"
    } else {
        "large"
    }
}

fn proposal(
    p: &Value,
    seen: &mut BTreeSet<String>,
    rules: &Rules,
    mode: &str,
) -> Result<Value, Die> {
    let field = |key: &str| p.get(key).filter(|_| p.is_object());
    let id = field("id");
    let Some(pid) = id
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty() && !seen.contains(*s))
    else {
        let shown = id.map_or_else(|| "None".to_owned(), py_repr);
        return Err(Die::invalid(format!(
            "route: proposal id {shown} is empty or repeated"
        )));
    };
    seen.insert(pid.to_owned());
    let targets = field("targets")
        .and_then(Value::as_array)
        .filter(|t| !t.is_empty());
    let Some(targets) = targets else {
        return Err(Die::invalid(format!(
            "route: {pid}: targets must be a non-empty list"
        )));
    };
    let lines = field("lines").and_then(|v| {
        v.as_u64()
            .or_else(|| v.as_i64().filter(|n| *n >= 0).map(i64::unsigned_abs))
    });
    let Some(lines) = lines else {
        return Err(Die::invalid(format!(
            "route: {pid}: lines must be an integer >= 0"
        )));
    };
    let found = scan(pid, targets, rules)?;
    let small = found.paths.len() == 1 && lines <= 10;
    let mut out = Map::new();
    out.insert("id".to_owned(), json!(pid));
    out.insert("protected".to_owned(), json!(found.protected));
    out.insert("outside".to_owned(), json!(found.outside));
    out.insert(
        "size".to_owned(),
        json!(if small { "small" } else { "large" }),
    );
    out.insert("route".to_owned(), json!(route_of(mode, &found, small)));
    Ok(Value::Object(out))
}

/// `route`: classifies each proposal; touches nothing.
pub(super) fn route(file: &str) -> Result<String, Die> {
    let doc = load_json(file)?;
    let Plan {
        mode,
        sources,
        proposals,
    } = plan(&doc)?;
    let rules = Rules {
        roots: sources
            .iter()
            .map(|x| rel_parts(x, "source"))
            .collect::<Result<_, _>>()?,
        files: fixed(&PROTECTED_FILES)?,
        dirs: fixed(&PROTECTED_DIRS)?,
    };
    let mut seen = BTreeSet::new();
    let out = proposals
        .iter()
        .map(|p| proposal(p, &mut seen, &rules, mode))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(emit(
        &json!({"mode": mode, "proposals": out, "brief": brief()}),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn casefold_is_python_s_full_fold() {
        // Expected values from `str.casefold()` in python3.
        assert_eq!(casefold("\u{17f}everity.MD"), "severity.md");
        assert_eq!(casefold("Stra\u{df}e"), "strasse");
        assert_eq!(casefold("\u{1e9e}"), "ss");
        assert_eq!(casefold("\u{3a3}\u{3c2}"), "\u{3c3}\u{3c3}");
        assert_eq!(casefold("\u{13a0}\u{ab70}"), "\u{13a0}\u{13a0}");
        assert_eq!(casefold("\u{130}"), "i\u{307}");
    }
}
