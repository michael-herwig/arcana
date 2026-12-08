//! The `status` scenario catalogue and the types that describe one.

use crate::fixture::{FixtureSpec, RepoKind, Step};

mod discussions;
mod dossier;
mod dossier_research;
mod dossier_states;
mod federation;
mod goals;
mod memory;
mod model;
mod plans;
mod refs;
mod repo;
mod text;
pub mod verbs;

pub use model::{
    Divergence, Implementation, Invocation, Isolation, Mask, Mode, Probe, ProbeDivergence,
    ProbeKind, Program, Scenario,
};

/// Every `status` scenario, one per branch of `hexlib/state.py`.
#[must_use]
pub fn all() -> Vec<Scenario> {
    [
        repo::scenarios(),
        memory::scenarios(),
        federation::scenarios(),
        plans::scenarios(),
        discussions::scenarios(),
        refs::scenarios(),
        goals::scenarios(),
        dossier::scenarios(),
        dossier_states::scenarios(),
        dossier_research::scenarios(),
        text::scenarios(),
    ]
    .concat()
}

/// Every scenario of every catalogue: the `status` one and each verb family's.
#[must_use]
pub fn every() -> Vec<Scenario> {
    [all(), verbs::all()].concat()
}

/// The memory file every scenario that needs one writes.
pub(crate) const MEMORY: &str = ".agents/memory/hex.md";

/// A `(path, content)` pair for a commit.
pub(crate) fn file(path: &str, content: &str) -> (String, String) {
    (path.to_owned(), content.to_owned())
}

/// Commits `files` in one commit.
pub(crate) fn commit(files: &[(&str, &str)]) -> Step {
    Step::Commit {
        message: "chore: fixture".to_owned(),
        files: files.iter().map(|(p, c)| file(p, c)).collect(),
    }
}

/// Writes a file without staging it.
pub(crate) fn write(path: &str, content: &str) -> Step {
    Step::Write {
        path: path.to_owned(),
        content: content.to_owned(),
    }
}

/// Creates a symlink at `path` pointing at `target`.
pub(crate) fn symlink(path: &str, target: &str) -> Step {
    Step::Symlink {
        path: path.to_owned(),
        target: target.to_owned(),
    }
}

/// A git repository built from `steps`.
pub(crate) fn git(steps: Vec<Step>) -> FixtureSpec {
    FixtureSpec {
        kind: RepoKind::Git,
        root_subdir: None,
        steps,
    }
}

/// A directory outside any repository.
pub(crate) fn plain(steps: Vec<Step>) -> FixtureSpec {
    FixtureSpec {
        kind: RepoKind::NotGit,
        root_subdir: None,
        steps,
    }
}

/// A `hex.md` with a `## Pointers` and a `## Memory` section.
pub(crate) fn memory(pointers: &str, memory_section: &str) -> String {
    format!("# hex\n\n## Pointers\n\n{pointers}\n\n## Memory\n\n{memory_section}\n")
}

/// A scenario with a JSON and a text invocation for each `(slug, extra args)`
/// run; the argv is `--root {root} status <extra args>`.
pub(crate) fn runs(name: &str, spec: FixtureSpec, runs: &[(&str, &[&str])]) -> Scenario {
    let mut invocations = Vec::new();
    for (slug, extra) in runs {
        for (suffix, mode) in [("json", Mode::Json), ("text", Mode::Text)] {
            let mut argv: Vec<String> = ["--root", "{root}", "status"]
                .into_iter()
                .map(str::to_owned)
                .collect();
            argv.extend(extra.iter().map(|a| (*a).to_owned()));
            invocations.push(Invocation {
                name: format!("{slug}-{suffix}"),
                argv,
                mode,
                ..Invocation::default()
            });
        }
    }
    Scenario::new(name, spec, invocations)
}

/// A scenario with the one plain `status` run.
pub(crate) fn one(name: &str, spec: FixtureSpec) -> Scenario {
    runs(name, spec, &[("status", &[])])
}

#[cfg(test)]
mod catalogue_tests {
    use super::*;

    // Both modes per call, scenario pairs included, are pinned by
    // c007_every_catalogue_shape_holds_for_the_status_and_the_family_catalogues_together.
    #[test]
    fn every_catalogue_name_is_unique() {
        let mut seen = std::collections::HashSet::new();
        for sc in every() {
            assert!(
                seen.insert(sc.name.clone()),
                "duplicate scenario {}",
                sc.name
            );
        }
    }

    #[test]
    fn every_declared_divergence_cites_the_decision_record_in_one_line() {
        let declared: Vec<_> = every()
            .iter()
            .flat_map(|sc| sc.invocations.iter().map(move |i| (sc.name.clone(), i)))
            .filter_map(|(name, i)| i.divergence.as_ref().map(|d| (name, d.clone())))
            .collect();
        assert!(
            !declared.is_empty(),
            "the bad --root divergence is declared"
        );
        for (name, divergence) in declared {
            assert!(
                divergence.reason_is_valid(),
                "{name}: {}",
                divergence.reason()
            );
        }
    }

    #[test]
    fn the_bad_root_scenario_declares_exit_2_with_empty_stdout() {
        let sc = all()
            .into_iter()
            .find(|s| s.name == "repo-dangling-root")
            .expect("scenario");
        for inv in &sc.invocations {
            assert_eq!(
                inv.divergence,
                Some(Divergence::exit(
                    2,
                    "",
                    inv.divergence.as_ref().map_or("", Divergence::reason)
                ))
            );
        }
    }

    #[test]
    fn the_calls_builder_yields_a_json_and_a_text_invocation_per_run() {
        let sc = verbs::calls(
            "kb-lint",
            FixtureSpec::default(),
            &[
                ("lint", &["--root", "{root}", "kb", "lint"]),
                ("lint-all", &["kb", "lint", "--all"]),
            ],
        );
        let names: Vec<_> = sc
            .invocations
            .iter()
            .map(|i| (i.name.as_str(), i.mode))
            .collect();
        assert_eq!(
            names,
            [
                ("lint-json", Mode::Json),
                ("lint-text", Mode::Text),
                ("lint-all-json", Mode::Json),
                ("lint-all-text", Mode::Text)
            ]
        );
        assert_eq!(sc.invocations[0].argv, ["--root", "{root}", "kb", "lint"]);
        assert_eq!(sc.isolation, Isolation::Shared);
    }
}
