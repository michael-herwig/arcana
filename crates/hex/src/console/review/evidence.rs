//! The evidence model: which evidence qualifies, the confidence
//! grid and the not-verified union. Levels are kinds, never summed.

use std::collections::BTreeMap;

use super::repo::Repo;
use crate::console::render::{Doc, Entry};

/// The grid's columns, `static` to `probe`.
pub(crate) const LEVELS: [&str; 6] = [
    "static",
    "unit",
    "contract",
    "black-box",
    "real-env",
    "probe",
];

/// Levels whose pass can qualify.
const QUALIFYING: [&str; 4] = ["unit", "contract", "black-box", "real-env"];

/// How a grid cell is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum State {
    Fail,
    Pass,
    /// `cited` or `planned`: never drawn as a pass.
    Muted,
}

/// One cell: the block that decides it and the words it shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Cell {
    pub(crate) state: State,
    pub(crate) text: String,
    /// The `evidence` id behind the cell.
    pub(crate) evidence: String,
}

/// One grid row: an interface change and its cell per level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Row {
    pub(crate) id: String,
    pub(crate) label: String,
    pub(crate) cells: Vec<Option<Cell>>,
}

/// One entry of the not-verified union.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Item {
    pub(crate) id: String,
    pub(crate) label: String,
}

/// The review model of one record.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Model {
    pub(crate) rows: Vec<Row>,
    pub(crate) not_verified: Vec<Item>,
    pub(crate) breaking: usize,
}

/// Distinct `at` values asked of git per record, three calls each at most; a
/// later one reads as unresolved, so a pass at it never qualifies.
const MAX_ATS: usize = 16;

/// What git says about one `at`.
struct AtInfo {
    full: Option<String>,
    at_head: bool,
    /// Head, or an ancestor of it with no reviewed path changed since.
    clean: bool,
}

fn lookup<'a>(infos: &'a BTreeMap<String, AtInfo>, entry: &Entry) -> Option<&'a AtInfo> {
    entry.get("at").and_then(|at| infos.get(at))
}

fn short(at: &str) -> &str {
    at.get(..7).unwrap_or(at)
}

/// What git says about `at`: three calls at most.
fn ask(repo: &dyn Repo, at: &str, head: Option<&str>, reviewed: &dyn Fn(&str) -> bool) -> AtInfo {
    let full = repo.resolve(at);
    let at_head = full.is_some() && full.as_deref() == head;
    let clean = at_head
        || matches!((&full, head), (Some(full), Some(head))
            if repo.is_ancestor(full, head)
                && repo
                    .changed(full, head)
                    .is_some_and(|paths| !paths.iter().any(|p| reviewed(p))));
    AtInfo {
        full,
        at_head,
        clean,
    }
}

/// The model of `doc`. `head` is the full id of the record's Head; a path is
/// reviewed when `reviewed` says so.
pub(crate) fn build(
    doc: &Doc,
    repo: &dyn Repo,
    head: Option<&str>,
    reviewed: &dyn Fn(&str) -> bool,
) -> Model {
    let mut infos: BTreeMap<String, AtInfo> = BTreeMap::new();
    for (_, entry) in doc.of("evidence") {
        let Some(at) = entry.get("at") else { continue };
        if infos.contains_key(at) {
            continue;
        }
        let info = if infos.len() >= MAX_ATS {
            AtInfo {
                full: None,
                at_head: false,
                clean: false,
            }
        } else {
            ask(repo, at, head, reviewed)
        };
        infos.insert(at.to_owned(), info);
    }
    let evidence: Vec<&Entry> = doc.of("evidence").map(|(_, e)| e).collect();
    let info = |e: &Entry| lookup(&infos, e);
    let ran_pass = |e: &Entry| {
        matches!(e.get("source"), Some("ran" | "ci")) && e.get("result") == Some("pass")
    };
    let qualifies = |e: &Entry| {
        ran_pass(e)
            && e.get("level").is_some_and(|l| QUALIFYING.contains(&l))
            && info(e).is_some_and(|i| i.clean)
    };
    let newer = |a: &Entry, b: &Entry| match (info(a), info(b)) {
        (Some(x), _) if x.at_head => true,
        (_, Some(y)) if y.at_head => false,
        (Some(AtInfo { full: Some(x), .. }), Some(AtInfo { full: Some(y), .. })) => {
            x != y && repo.is_ancestor(y, x)
        }
        _ => false,
    };
    let mut model = Model::default();
    for (_, change) in doc.of("interface-change") {
        let Some(id) = change.id.as_deref() else {
            continue;
        };
        if change.get("compat") == Some("breaking") {
            model.breaking += 1;
        }
        let mine: Vec<&Entry> = evidence
            .iter()
            .copied()
            .filter(|e| covers(e).contains(&id))
            .collect();
        let cells = LEVELS
            .iter()
            .map(|level| {
                let here: Vec<&Entry> = mine
                    .iter()
                    .copied()
                    .filter(|e| e.get("level") == Some(*level))
                    .collect();
                cell(&here, &evidence, &infos, &newer)
            })
            .collect();
        if !mine.iter().any(|e| qualifies(e)) {
            model.not_verified.push(Item {
                id: id.to_owned(),
                label: change.label.clone(),
            });
        }
        model.rows.push(Row {
            id: id.to_owned(),
            label: change.label.clone(),
            cells,
        });
    }
    for (_, block) in doc.of("not-verified") {
        for id in covers(block) {
            if !model.not_verified.iter().any(|item| item.id == id) {
                let label = doc
                    .of("interface-change")
                    .find(|(_, c)| c.id.as_deref() == Some(id))
                    .map_or_else(|| id.to_owned(), |(_, c)| c.label.clone());
                model.not_verified.push(Item {
                    id: id.to_owned(),
                    label,
                });
            }
        }
    }
    model
}

pub(crate) fn covers(entry: &Entry) -> Vec<&str> {
    entry
        .get("covers")
        .unwrap_or_default()
        .split([',', ' '])
        .filter(|id| !id.is_empty())
        .collect()
}

/// A `fail` dominates; else the pass with the newest `at`, at Head
/// first; else `cited` or `planned`, muted.
fn cell(
    here: &[&Entry],
    all: &[&Entry],
    infos: &BTreeMap<String, AtInfo>,
    newer: &dyn Fn(&Entry, &Entry) -> bool,
) -> Option<Cell> {
    let ran = |e: &&Entry| matches!(e.get("source"), Some("ran" | "ci"));
    let decided = here
        .iter()
        .find(|e| ran(e) && e.get("result") == Some("fail"))
        .copied()
        .or_else(|| {
            here.iter()
                .filter(|e| ran(e) && e.get("result") == Some("pass"))
                .copied()
                .reduce(|best, e| {
                    if newer(e, best) && !newer(best, e) {
                        e
                    } else {
                        best
                    }
                })
        });
    if let Some(entry) = decided {
        let result = entry.get("result").unwrap_or_default();
        let claim = match entry.get("source") {
            Some("ci") => "reported by CI",
            _ if all.iter().any(|r| rechecks(r, entry)) => "re-checked",
            _ => "author's claim",
        };
        let when = match lookup(infos, entry) {
            Some(AtInfo { at_head: true, .. }) => {
                format!("run at {}", short(entry.get("at").unwrap_or_default()))
            }
            Some(AtInfo { full: Some(_), .. }) => "run at an older commit".to_owned(),
            _ => "run at an unknown commit".to_owned(),
        };
        return Some(Cell {
            state: if result == "fail" {
                State::Fail
            } else {
                State::Pass
            },
            text: format!("{result}, {claim}, {when}"),
            evidence: entry.id.clone().unwrap_or_default(),
        });
    }
    let muted = |source: &str, text: &str| {
        here.iter()
            .find(|e| e.get("source") == Some(source))
            .map(|e| Cell {
                state: State::Muted,
                text: text.to_owned(),
                evidence: e.id.clone().unwrap_or_default(),
            })
    };
    muted("planned", "planned, not run").or_else(|| muted("cited", "cited, not run"))
}

/// A block with `by=review`, the same `cmd` and `at`, that passed.
fn rechecks(other: &Entry, claim: &Entry) -> bool {
    other.get("by") == Some("review")
        && other.get("result") == Some("pass")
        && other.get("cmd") == claim.get("cmd")
        && other.get("at") == claim.get("at")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::console::render::doc_of;

    use std::fmt::Write as _;

    use super::super::repo::Fake;

    fn fake(touched: Vec<(&'static str, &'static str)>) -> Fake {
        Fake::new(touched)
    }

    fn record(evidence: &str) -> String {
        format!(
            "# R\n\n## Black-box review\n\n- Base: `aaaaaaa`\n- Head: `ccccccc`\n\nOne.\n\n\
             ::::interface-change[Route]{{#ic-a surface=s kind=changed compat=breaking}}\nx\n::::\n\n\
             {evidence}\n:::not-verified{{#nv-1}}\n- none\n:::\n"
        )
    }

    fn reviewed(path: &str) -> bool {
        !path.starts_with(".agents/")
    }

    fn model(evidence: &str, repo: &Fake) -> Model {
        build(
            &doc_of(&record(evidence)),
            repo,
            Some("ccccccc3"),
            &reviewed,
        )
    }

    fn cell_text(model: &Model, level: &str) -> String {
        let at = LEVELS.iter().position(|l| *l == level).unwrap_or(0);
        model.rows[0].cells[at]
            .as_ref()
            .map_or_else(String::new, |c| c.text.clone())
    }

    const PASS_AT_HEAD: &str = ":::evidence[E]{#e1 level=black-box source=ran result=pass covers=ic-a cmd=\"t\" at=ccccccc}\nx\n:::\n";

    #[test]
    fn a_ran_pass_at_head_qualifies_and_reads_as_the_authors_claim() {
        let m = model(PASS_AT_HEAD, &fake(vec![]));
        assert_eq!(
            cell_text(&m, "black-box"),
            "pass, author's claim, run at ccccccc"
        );
        assert_eq!(m.not_verified, []);
        assert_eq!(m.breaking, 1);
    }

    #[test]
    fn a_probe_never_qualifies_and_planned_is_muted() {
        let source = ":::evidence[P]{#e1 level=probe source=ran result=pass covers=ic-a cmd=\"t\" at=ccccccc}\nx\n:::\n\n\
                      :::evidence[Q]{#e2 level=black-box source=planned result=not-run covers=ic-a test=a_test step=D1.1}\nx\n:::\n";
        let m = model(source, &fake(vec![]));
        assert_eq!(m.not_verified.len(), 1);
        assert_eq!(cell_text(&m, "black-box"), "planned, not run");
        assert_eq!(
            cell_text(&m, "probe"),
            "pass, author's claim, run at ccccccc"
        );
        assert_eq!(
            m.rows[0].cells[3].as_ref().map(|c| c.state),
            Some(State::Muted)
        );
    }

    #[test]
    fn an_older_pass_qualifies_only_while_no_reviewed_path_changed() {
        let source = ":::evidence[E]{#e1 level=unit source=ran result=pass covers=ic-a cmd=\"t\" at=aaaaaaa}\nx\n:::\n";
        let clean = model(source, &fake(vec![("bbbbbbb2", ".agents/notes.md")]));
        assert_eq!(clean.not_verified, []);
        assert_eq!(
            cell_text(&clean, "unit"),
            "pass, author's claim, run at an older commit"
        );
        let dirty = model(source, &fake(vec![("bbbbbbb2", "src/lib.rs")]));
        assert_eq!(dirty.not_verified.len(), 1);
        assert_eq!(dirty.not_verified[0].label, "Route");
    }

    #[test]
    fn a_fail_dominates_and_the_newest_pass_wins() {
        let source = ":::evidence[F]{#e1 level=black-box source=ci result=fail covers=ic-a run=101 at=ccccccc}\nx\n:::\n\n\
                      :::evidence[P]{#e2 level=black-box source=ci result=pass covers=ic-a run=102 at=ccccccc}\nx\n:::\n";
        let m = model(source, &fake(vec![]));
        assert!(cell_text(&m, "black-box").starts_with("fail"));
        let source = ":::evidence[O]{#e1 level=unit source=ran result=pass covers=ic-a cmd=\"t\" at=aaaaaaa}\nx\n:::\n\n\
                      :::evidence[N]{#e2 level=unit source=ran result=pass covers=ic-a cmd=\"t\" at=ccccccc}\nx\n:::\n";
        let m = model(source, &fake(vec![]));
        assert!(cell_text(&m, "unit").ends_with("run at ccccccc"));
    }

    #[test]
    fn a_review_block_with_the_same_cmd_and_at_re_checks_the_claim() {
        let source = format!(
            "{PASS_AT_HEAD}\n:::evidence[R]{{#e2 level=black-box source=ran result=pass covers=ic-a cmd=\"t\" at=ccccccc by=review}}\nx\n:::\n"
        );
        let m = model(&source, &fake(vec![]));
        assert_eq!(
            cell_text(&m, "black-box"),
            "pass, re-checked, run at ccccccc"
        );
    }

    #[test]
    fn the_union_adds_the_ids_a_not_verified_block_names() {
        let source =
            format!("{PASS_AT_HEAD}\n:::not-verified{{#nv-2 covers=\"ic-gone\"}}\n- x\n:::\n");
        let m = model(&source, &fake(vec![]));
        assert_eq!(
            m.not_verified
                .iter()
                .map(|i| i.id.as_str())
                .collect::<Vec<_>>(),
            ["ic-gone"]
        );
    }

    /// Counts the resolve calls of the repository it wraps.
    struct Counting {
        inner: Fake,
        resolves: std::cell::Cell<usize>,
    }

    impl Repo for Counting {
        fn resolve(&self, sha: &str) -> Option<String> {
            self.resolves.set(self.resolves.get() + 1);
            self.inner.resolve(sha)
        }
        fn head(&self) -> Option<String> {
            self.inner.head()
        }
        fn is_ancestor(&self, older: &str, newer: &str) -> bool {
            self.inner.is_ancestor(older, newer)
        }
        fn changed(&self, older: &str, newer: &str) -> Option<Vec<String>> {
            self.inner.changed(older, newer)
        }
        fn numstat(&self, base: &str, head: &str) -> Option<Vec<(String, u64, u64)>> {
            self.inner.numstat(base, head)
        }
        fn contains(&self, segment: &str, commit: &str, specs: &[String]) -> Option<bool> {
            self.inner.contains(segment, commit, specs)
        }
    }

    #[test]
    fn git_is_asked_about_a_bounded_number_of_distinct_commits() {
        let blocks = (0..40).fold(String::new(), |mut all, n| {
            let _ = write!(all, ":::evidence[E]{{#e{n} level=unit source=ran result=pass covers=ic-a cmd=\"t\" at=dddd{n:04}}}\nx\n:::\n\n");
            all
        });
        let repo = Counting {
            inner: fake(vec![]),
            resolves: std::cell::Cell::new(0),
        };
        let doc = doc_of(&record(&blocks));
        build(&doc, &repo, Some("ccccccc3"), &reviewed);
        assert_eq!(repo.resolves.get(), MAX_ATS);
    }
}
