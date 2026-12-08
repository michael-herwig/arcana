//! Forge merges: `gh pr merge`, `glab mr merge`, and `gh api` / `glab api` writes to a merge endpoint.

use std::sync::LazyLock;

use regex::Regex;

use crate::py::re;

/// `pulls/<n>/merge`, `.../merges` and `merge_requests/<n>/merge` as an endpoint.
static MERGE_API_RE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"pulls/[^/\s\x1c-\x1f]+/merge\b|/merges\n?$|merge_requests/[^/\s\x1c-\x1f]+/merge\b")
});
/// Request fields: they default the method to POST.
const API_FIELD: [&str; 5] = ["-f", "-F", "--field", "--raw-field", "--input"];
/// Options of `api` that take a value the endpoint scan must skip.
const API_VALUE: [&str; 10] = [
    "-H",
    "--header",
    "-q",
    "--jq",
    "-t",
    "--template",
    "--hostname",
    "--cache",
    "-p",
    "--preview",
];

/// What `gh api` / `glab api` would write, when it merges. Field values are data, never an endpoint.
fn api_merge(name: &str, args: &[String]) -> Option<String> {
    let (mut endpoint, mut method, mut fields) = (None::<&str>, None::<String>, false);
    let mut i = 0;
    while let Some(arg) = args.get(i) {
        let a = arg.as_str();
        if a == "-X" || a == "--method" {
            method = args.get(i + 1).map(|m| m.to_uppercase());
            i += 2;
            continue;
        }
        if a.starts_with("--method=") || a.starts_with("-X") {
            method = Some(
                a.split_once('=')
                    .map_or(a.get(2..).unwrap_or_default(), |(_, v)| v)
                    .to_uppercase(),
            );
        } else if API_FIELD.contains(&a)
            || API_FIELD.iter().any(|f| {
                f.starts_with("--") && a.strip_prefix(f).is_some_and(|r| r.starts_with('='))
            })
        {
            fields = true;
            i += if a.contains('=') { 1 } else { 2 };
            continue;
        } else if API_VALUE.contains(&a) {
            i += 2;
            continue;
        } else if !a.starts_with('-') && endpoint.is_none() {
            endpoint = Some(a);
        }
        i += 1;
    }
    if endpoint == Some("graphql") {
        let text = args.join(" ");
        return (text.contains("mergePullRequest") || text.contains("enablePullRequestAutoMerge"))
            .then(|| format!("`{name} api graphql` (a merge mutation)"));
    }
    let writes = matches!(method.as_deref(), Some("PUT" | "POST")) || (method.is_none() && fields);
    let endpoint = endpoint.filter(|e| !e.is_empty())?;
    (writes && MERGE_API_RE.is_match(endpoint)).then(|| format!("`{name} api {endpoint}`"))
}

/// The merge a `gh` or `glab` segment would run, named for the reason text.
pub(super) fn forge_merge(name: &str, argv: &[String]) -> Option<String> {
    let mut words: Vec<&str> = Vec::new();
    let mut i = 1;
    while let Some(arg) = argv.get(i) {
        if matches!(arg.as_str(), "-R" | "--repo" | "--hostname") {
            i += 2;
            continue;
        }
        if !arg.starts_with('-') {
            words.push(arg);
        }
        i += 1;
    }
    let first = *words.first()?;
    if first == "api" {
        let at = argv.iter().position(|a| a == "api")?;
        return api_merge(name, argv.get(at + 1..).unwrap_or_default());
    }
    match (name, first, words.get(1)) {
        ("gh", "pr", Some(&"merge")) => Some("`gh pr merge`".to_owned()),
        ("glab", "mr", Some(&second @ ("merge" | "accept"))) => Some(format!("`glab mr {second}`")),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_owned).collect()
    }

    fn merge(line: &str) -> Option<String> {
        let argv = words(line);
        forge_merge(&argv[0], &argv)
    }

    #[test]
    fn the_merge_commands_are_named() {
        assert_eq!(merge("gh pr merge 3").as_deref(), Some("`gh pr merge`"));
        assert_eq!(
            merge("gh -R o/r pr merge").as_deref(),
            Some("`gh pr merge`")
        );
        assert_eq!(
            merge("glab mr accept 4").as_deref(),
            Some("`glab mr accept`")
        );
        assert_eq!(merge("glab mr merge").as_deref(), Some("`glab mr merge`"));
        for none in [
            "gh pr view 3",
            "gh",
            "glab mr list",
            "gh issue merge",
            "gh -R x",
        ] {
            assert_eq!(merge(none), None, "{none}");
        }
    }

    #[test]
    fn api_writes_to_a_merge_endpoint_merge() {
        for (line, want) in [
            (
                "gh api -X PUT repos/o/r/pulls/3/merge",
                Some("`gh api repos/o/r/pulls/3/merge`"),
            ),
            (
                "gh api --method=post repos/o/r/pulls/3/merge",
                Some("`gh api repos/o/r/pulls/3/merge`"),
            ),
            (
                "gh api repos/o/r/pulls/3/merge -f a=b",
                Some("`gh api repos/o/r/pulls/3/merge`"),
            ),
            ("gh api repos/o/r/pulls/3/merge", None),
            ("gh api -X GET repos/o/r/pulls/3/merge", None),
            ("gh api -X PUT repos/o/r/pulls/3/files", None),
            (
                "gh api -X POST repos/o/r/merges",
                Some("`gh api repos/o/r/merges`"),
            ),
            (
                "glab api -XPUT projects/1/merge_requests/2/merge",
                Some("`glab api projects/1/merge_requests/2/merge`"),
            ),
            ("gh api -f x=repos/o/r/pulls/3/merge repos/o/r", None),
            (
                "gh api graphql -f query=mergePullRequest",
                Some("`gh api graphql` (a merge mutation)"),
            ),
            ("gh api graphql -f query=viewer", None),
            ("gh api -X PUT", None),
        ] {
            assert_eq!(merge(line).as_deref(), want, "{line}");
        }
    }
}
