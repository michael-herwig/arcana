//! Audit of the two-way persisted-file scenarios: the goal session JSON, the
//! review ledger and a retro inbox entry are each covered in both directions
//! (a file Python wrote read by the binary, and the reverse), as
//! `adr_0029_rust_spine_runtime_floor.md` requires for rollback to a Python
//! bundle.
//!
//! The scenarios live with their verb (`goal`, `review`, `retro`), each built
//! by that module's own `two_way(label, implementation)`. This module holds no
//! scenarios; it fails a test when one direction disappears, so rollback safety
//! cannot weaken silently.

/// A persisted file kind and the prefix its two-way scenarios share:
/// `<prefix>-python-<case>` and `<prefix>-binary-<case>`.
#[cfg(test)]
const KINDS: &[(&str, &str)] = &[
    ("goal session JSON", "goal-two-way"),
    ("review ledger", "review-two-way"),
    ("retro inbox entry", "retro-two-way"),
];

#[cfg(test)]
mod tests {
    use super::KINDS;
    use crate::scenarios::{Implementation, every};

    /// Names of the scenarios under `prefix` for `label` whose setup runs `by`.
    fn seeded(prefix: &str, label: &str, by: Implementation) -> Vec<String> {
        let stem = format!("{prefix}-{label}-");
        every()
            .into_iter()
            .filter(|sc| sc.name.starts_with(&stem))
            .filter(|sc| sc.invocations.iter().any(|inv| inv.setup == Some(by)))
            .map(|sc| sc.name)
            .collect()
    }

    #[test]
    fn each_persisted_kind_has_both_directions() {
        let mut missing = Vec::new();
        for (kind, prefix) in KINDS {
            for (label, by) in [
                ("python", Implementation::Python),
                ("binary", Implementation::Binary),
            ] {
                if seeded(prefix, label, by).is_empty() {
                    missing.push(format!(
                        "{kind}: no `{prefix}-{label}-*` scenario seeded by {label}"
                    ));
                }
            }
        }
        assert!(
            missing.is_empty(),
            "missing two-way direction:\n{}",
            missing.join("\n")
        );
    }

    #[test]
    fn both_directions_hold_the_same_cases() {
        for (kind, prefix) in KINDS {
            let cases = |label: &str, by| -> Vec<String> {
                let stem = format!("{prefix}-{label}-");
                let mut names: Vec<String> = seeded(prefix, label, by)
                    .into_iter()
                    .map(|name| name.replacen(&stem, "", 1))
                    .collect();
                names.sort();
                names
            };
            assert_eq!(
                cases("python", Implementation::Python),
                cases("binary", Implementation::Binary),
                "{kind}: the Python-seeded and binary-seeded cases differ"
            );
        }
    }
}
