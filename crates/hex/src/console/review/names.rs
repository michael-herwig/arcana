//! The name check: a cited, ran or CI test must be named in a test
//! file at the commit it was run at. A name check, never a semantic one, and
//! no command runs.

use super::repo::Repo;
use super::surfaces::Loaded;

/// Test definition files when no surface declares `blackbox` or `contract`.
const DEFAULT_SPECS: [&str; 9] = [
    "**/tests/**",
    "**/test/**",
    "**/e2e/**",
    "**/*_test.*",
    "**/*.test.*",
    "**/*.spec.*",
    "**/test_*.py",
    "**/*tests.rs",
    // Rust unit tests live in a `#[cfg(test)]` module of the source file.
    "**/src/**/*.rs",
];

/// The longest run of `[A-Za-z0-9_]{4,}` in `test`; the first of equals.
pub(crate) fn longest_segment(test: &str) -> Option<&str> {
    let mut best: Option<&str> = None;
    for run in test.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
        if run.len() >= 4 && best.is_none_or(|b| run.len() > b.len()) {
            best = Some(run);
        }
    }
    best
}

/// The pathspecs of the search: the declared `blackbox` and `contract` globs,
/// else the fixed list, and never `.agents/**` or the record itself.
pub(crate) fn pathspecs(surfaces: &Loaded, record: &str) -> Vec<String> {
    let declared: Vec<String> = match surfaces {
        Loaded::Declared(list) => list
            .iter()
            .flat_map(|s| s.blackbox.iter().chain(&s.contract))
            .cloned()
            .collect(),
        _ => Vec::new(),
    };
    let mut specs = if declared.is_empty() {
        DEFAULT_SPECS.iter().map(|s| (*s).to_owned()).collect()
    } else {
        declared
    };
    specs.push(":(exclude).agents".to_owned());
    if !record.starts_with(['/', ':', '-']) && !record.contains("..") {
        specs.push(format!(":(exclude,literal){record}"));
    }
    specs
}

/// `Some(true)` when the test's name occurs in a test file at `at` (at HEAD
/// when `at` is absent or unknown), `Some(false)` when it does not, `None`
/// when there is nothing to search for or git cannot say.
pub(crate) fn found(
    repo: &dyn Repo,
    at: Option<&str>,
    test: &str,
    specs: &[String],
) -> Option<bool> {
    let segment = longest_segment(test)?;
    let commit = at.and_then(|at| repo.resolve(at)).or_else(|| repo.head())?;
    repo.contains(segment, &commit, specs)
}

#[cfg(test)]
mod tests {
    use super::super::repo::Fake;
    use super::*;

    #[test]
    fn the_longest_run_of_name_characters_is_searched() {
        assert_eq!(
            longest_segment("origin::pair_null_origin_without_navigate_refused"),
            Some("pair_null_origin_without_navigate_refused")
        );
        assert_eq!(longest_segment("p-g1.json 2-file-page"), Some("json"));
        assert_eq!(longest_segment("a::b c"), None);
    }

    #[test]
    fn the_pathspecs_exclude_the_agent_home_and_the_record() {
        let specs = pathspecs(&Loaded::Absent, ".agents/reviews/r.md");
        assert!(specs.contains(&"**/tests/**".to_owned()));
        assert!(specs.contains(&"**/src/**/*.rs".to_owned()));
        assert!(specs.contains(&":(exclude).agents".to_owned()));
        assert!(specs.contains(&":(exclude,literal).agents/reviews/r.md".to_owned()));
        let hostile = pathspecs(&Loaded::Absent, "-x");
        assert!(hostile.iter().all(|s| !s.contains("-x")));
    }

    #[test]
    fn declared_globs_replace_the_fixed_list() {
        let loaded = super::super::surfaces::parse(
            "[[surface]]\nname = \"a\"\nkind = \"cli\"\nblackbox = [\"t/**\"]\ncontract = [\"g/**\"]\n",
        );
        let specs = pathspecs(&loaded, "r.md");
        assert_eq!(&specs[..2], ["t/**", "g/**"]);
    }

    #[test]
    fn a_name_is_looked_up_at_the_commit_or_at_head() {
        let repo = Fake::new(vec![]);
        assert_eq!(found(&repo, None, "known_name", &[]), Some(true));
        assert_eq!(
            found(&repo, Some("zzzzzzz"), "other_name", &[]),
            Some(false)
        );
        assert_eq!(found(&repo, None, "a b", &[]), None);
    }
}
