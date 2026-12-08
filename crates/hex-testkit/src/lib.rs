//! Test kit for the hex port: deterministic git fixtures ([`Fixture`]),
//! oracles that answer a scenario ([`Oracle`]) and the comparison that turns a
//! difference into a diagnostic ([`compare`]). The gate's test kit is [`gate`].

pub mod compare;
pub mod fixture;
pub mod gate;
pub mod oracle;
pub mod scenarios;

pub use compare::{CheckError, Mismatch, check, compare, compare_probe, compare_sides};
pub use fixture::{Fixture, FixtureError, FixtureOptions, FixtureSpec, RepoKind, Step};
pub use oracle::{ABSENT, BINARY_INVOCATION, Oracle, OracleError, Outcome, read_probe, run_binary};
pub use scenarios::{
    Divergence, Implementation, Invocation, Isolation, Mask, Mode, Probe, ProbeKind, Program,
    Scenario,
};
