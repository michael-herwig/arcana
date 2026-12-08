//! The scenario catalogues of the verbs other than `status`, one module per
//! family, and the builders they share.

use crate::fixture::FixtureSpec;
use crate::scenarios::{Invocation, Mode, Scenario};

pub mod agents;
pub mod brief;
pub mod common;
pub mod config;
pub mod doctor;
pub mod finalize;
pub mod goal;
pub mod guard;
pub mod handoff;
pub mod kb;
pub mod persisted;
pub mod plan;
pub mod retro;
pub mod review;
pub mod width;
pub mod worktree;

/// Every family's scenarios, in family order.
#[must_use]
pub fn all() -> Vec<Scenario> {
    [
        kb::all(),
        agents::all(),
        config::all(),
        plan::all(),
        width::all(),
        finalize::all(),
        doctor::all(),
        worktree::all(),
        brief::all(),
        goal::all(),
        handoff::all(),
        review::all(),
        retro::all(),
        guard::all(),
    ]
    .concat()
}

/// A scenario with a JSON and a text invocation, named `<slug>-json` and
/// `<slug>-text`, for each `(slug, argv)` run. The argv is complete and
/// verbatim, `--root {root}` and the verb included; the `--json` flag is
/// appended by the runner in JSON mode.
#[must_use]
pub fn calls(name: &str, spec: FixtureSpec, runs: &[(&str, &[&str])]) -> Scenario {
    let invocations = runs
        .iter()
        .flat_map(|(slug, argv)| {
            [("json", Mode::Json), ("text", Mode::Text)]
                .map(|(suffix, mode)| Invocation::new(&format!("{slug}-{suffix}"), argv, mode))
        })
        .collect();
    Scenario::new(name, spec, invocations)
}
