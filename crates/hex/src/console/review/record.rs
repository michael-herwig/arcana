//! The review record: its header, the verified commits and the
//! staleness of the review.

use super::argv::is_commit;
use super::repo::Repo;

/// The header of a review record: `- Base:`, `- Head:` and `- Plan:` in the
/// first 40 lines. A commit that fails `commit-format` is `None`, so no git
/// call ever sees it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Header {
    pub(crate) base: Option<String>,
    pub(crate) head: Option<String>,
    pub(crate) plan: Option<String>,
}

fn field(source: &str, name: &str) -> Option<String> {
    source.lines().take(40).find_map(|line| {
        let value = line
            .strip_prefix("- ")?
            .strip_prefix(name)?
            .strip_prefix(':')?;
        Some(value.trim().trim_matches('`').to_owned())
    })
}

/// The header of `source`.
pub(crate) fn header(source: &str) -> Header {
    let commit = |name| field(source, name).filter(|v| is_commit(v));
    Header {
        base: commit("Base"),
        head: commit("Head"),
        plan: field(source, "Plan").filter(|p| !p.is_empty()),
    }
}

/// `Base` and `Head` as full commit ids; `None` when git does not know them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Heads {
    pub(crate) base: Option<String>,
    pub(crate) head: Option<String>,
}

/// Verifies the commits of `header` with the repository.
pub(crate) fn verified(repo: &dyn Repo, header: &Header) -> Heads {
    Heads {
        base: header.base.as_deref().and_then(|sha| repo.resolve(sha)),
        head: header.head.as_deref().and_then(|sha| repo.resolve(sha)),
    }
}

/// Whether the reviewed code moved on after the review.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Freshness {
    Fresh,
    Stale,
    /// Git cannot tell: no repository, or a Head it does not know.
    Unknown,
}

/// A review is stale only when `git diff --name-only <Head>..HEAD`
/// touches a path other than the review record `record` itself.
pub(crate) fn freshness(repo: &dyn Repo, head: Option<&str>, record: &str) -> Freshness {
    let (Some(head), Some(now)) = (head, repo.head()) else {
        return Freshness::Unknown;
    };
    if head == now {
        return Freshness::Fresh;
    }
    match repo.changed(head, &now) {
        Some(paths) if paths.iter().all(|path| path == record) => Freshness::Fresh,
        Some(_) => Freshness::Stale,
        None => Freshness::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::super::repo::Fake;
    use super::*;

    const RECORD: &str = ".agents/reviews/review_x-1a2b3c4d.md";

    #[test]
    fn the_header_keeps_only_well_formed_commits() {
        let source = "# R\n\n## Black-box review\n\n- Base: `0641ad8`\n- Head: zz12\n- Plan: `.agents/plans/p.md`\n";
        assert_eq!(
            header(source),
            Header {
                base: Some("0641ad8".to_owned()),
                head: None,
                plan: Some(".agents/plans/p.md".to_owned()),
            }
        );
    }

    #[test]
    fn a_header_commit_that_fails_the_format_is_never_resolved() {
        let heads = verified(
            &Fake::new(vec![]),
            &header("- Head: zz12\n- Base: aaaaaaa\n"),
        );
        assert_eq!(heads.head, None);
        assert_eq!(heads.base.as_deref(), Some("aaaaaaa1"));
    }

    #[test]
    fn a_commit_of_the_record_alone_never_stales_it() {
        let repo = Fake::new(vec![("ccccccc3", RECORD)]);
        assert_eq!(freshness(&repo, Some("bbbbbbb2"), RECORD), Freshness::Fresh);
        let repo = Fake::new(vec![("ccccccc3", RECORD), ("ccccccc3", "src/lib.rs")]);
        assert_eq!(freshness(&repo, Some("bbbbbbb2"), RECORD), Freshness::Stale);
        assert_eq!(freshness(&repo, Some("ccccccc3"), RECORD), Freshness::Fresh);
        assert_eq!(freshness(&repo, None, RECORD), Freshness::Unknown);
    }
}
