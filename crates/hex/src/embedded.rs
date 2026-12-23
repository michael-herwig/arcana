//! Shipped skill text compiled into the binary: no verb reads a skill directory.
//!
//! Every path is skill-relative (`hex-core/references/models.md`), the form
//! output prints. A file added to a family below fails the coverage test until
//! it is listed.

/// One embedded file.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Embedded {
    /// Path relative to the `hex/` tree.
    pub(crate) path: &'static str,
    /// The file's text.
    pub(crate) text: &'static str,
}

/// Embeds each path from the repository's `hex/` tree.
macro_rules! embed {
    ($($path:literal),+ $(,)?) => {
        &[$(Embedded {
            path: $path,
            text: include_str!(concat!("../../../hex/", $path)),
        }),+]
    };
}

/// The model-class table `config resolve` parses.
pub(crate) const MODELS: &str = "hex-core/references/models.md";
/// The role table `config`, `agents` and `brief` parse.
pub(crate) const WORKERS: &str = "hex-core/references/workers.md";
/// The builder role pointer a brief prints.
pub(crate) const BUILDER: &str = "hex-core/references/workers/builder.md";
/// The workflow script `doctor` copies and `brief` names as the driver source.
pub(crate) const DRIVE_JS: &str = "hex-core/workflows/drive.js";
/// The run rules the paste of `goal render` names.
pub(crate) const GOAL_PROMPT: &str = "hex-loop/assets/goal-prompt.md";
/// The goal template, whose § Permissions is the default set.
pub(crate) const GOAL_TEMPLATE: &str = "hex-init/assets/templates/goal.md";
/// The retro skill whose Thresholds section `hex retro` reads.
pub(crate) const RETRO_SKILL: &str = "hex-retro/SKILL.md";

/// The ADR template whose first comment line names `slot-errors-from` (C-3444).
pub(crate) const ADR_TEMPLATE: &str = "hex-init/assets/templates/adr.md";

/// Every embedded file, in path order within each family.
pub(crate) const ALL: &[Embedded] = embed![
    "hex-core/references/models.md",
    "hex-core/references/workers.md",
    "hex-core/references/workers/architect.md",
    "hex-core/references/workers/architecture-explorer.md",
    "hex-core/references/workers/builder.md",
    "hex-core/references/workers/doc-reviewer.md",
    "hex-core/references/workers/explorer.md",
    "hex-core/references/workers/researcher.md",
    "hex-core/references/workers/reviewer.md",
    "hex-core/references/workers/simulator.md",
    "hex-core/references/workers/tester.md",
    "hex-plan/tier-low.md",
    "hex-plan/tier-medium.md",
    "hex-plan/tier-high.md",
    "hex-plan/tier-xhigh.md",
    "hex-plan/tier-max.md",
    "hex-review/tier-low.md",
    "hex-review/tier-medium.md",
    "hex-review/tier-high.md",
    "hex-review/tier-xhigh.md",
    "hex-review/tier-max.md",
    "hex-architect/tier-low.md",
    "hex-architect/tier-medium.md",
    "hex-architect/tier-high.md",
    "hex-architect/tier-xhigh.md",
    "hex-architect/tier-max.md",
    "hex-loop/assets/goal-prompt.md",
    "hex-init/assets/templates/adr.md",
    "hex-init/assets/templates/goal.md",
    "hex-core/workflows/drive.js",
    "hex-retro/SKILL.md",
];

/// The text of an embedded file by skill-relative path, `None` when none is embedded.
#[must_use]
pub(crate) fn get(path: &str) -> Option<&'static str> {
    ALL.iter()
        .find(|file| file.path == path)
        .map(|file| file.text)
}

/// True when `path` names an embedded file: what a probe for the shipped file answers.
#[must_use]
pub(crate) fn exists(path: &str) -> bool {
    get(path).is_some()
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;

    fn tree() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../hex")
    }

    fn markdown_in(relative: &str) -> Vec<String> {
        let mut found: Vec<String> = std::fs::read_dir(tree().join(relative))
            .expect("the skill directory exists")
            .filter_map(Result::ok)
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| Path::new(name).extension().is_some_and(|ext| ext == "md"))
            .map(|name| format!("{relative}/{name}"))
            .collect();
        found.sort();
        found
    }

    #[test]
    fn every_listed_file_is_in_the_tree_with_the_same_text() {
        for file in ALL {
            let on_disk = std::fs::read_to_string(tree().join(file.path))
                .unwrap_or_else(|error| panic!("{} is missing from the tree: {error}", file.path));
            assert_eq!(file.text, on_disk, "{}", file.path);
        }
    }

    #[test]
    fn no_path_is_listed_twice() {
        let mut paths: Vec<_> = ALL.iter().map(|file| file.path).collect();
        paths.sort_unstable();
        let before = paths.len();
        paths.dedup();
        assert_eq!(paths.len(), before);
    }

    #[test]
    fn every_shipped_worker_and_tier_file_is_listed() {
        let mut wanted = markdown_in("hex-core/references/workers");
        for skill in ["hex-plan", "hex-review", "hex-architect"] {
            wanted.extend(markdown_in(skill).into_iter().filter(|path| {
                path.rsplit('/')
                    .next()
                    .is_some_and(|name| name.starts_with("tier-"))
            }));
        }
        for path in &wanted {
            assert!(exists(path), "{path} is shipped but not embedded");
        }
        for file in ALL.iter().filter(|file| {
            file.path.starts_with("hex-core/references/workers/") || file.path.contains("/tier-")
        }) {
            assert!(
                wanted.iter().any(|path| path == file.path),
                "{} is not shipped",
                file.path
            );
        }
    }

    #[test]
    fn the_named_files_resolve_and_a_missing_one_does_not() {
        for path in [
            MODELS,
            WORKERS,
            BUILDER,
            DRIVE_JS,
            GOAL_PROMPT,
            RETRO_SKILL,
            ADR_TEMPLATE,
        ] {
            assert!(get(path).is_some_and(|text| !text.is_empty()), "{path}");
        }
        assert_eq!(get("hex-core/references/no-such.md"), None);
        assert!(!exists("/abs/hex-core/references/models.md"));
    }
}
