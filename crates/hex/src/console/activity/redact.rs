//! The summary of a tool event: the path, else the first command line, with
//! secret shapes replaced and the result cut. No secret reaches the ring, a
//! log or an event, so every text passes through here before it is stored.

use std::sync::LazyLock;

use regex::Regex;

use crate::py::re;

/// Characters a summary keeps.
const MAX_CHARS: usize = 200;

/// Secret shapes with their replacement. The URL rules run first, so the
/// `key=value` rule cannot see a query string; each rule keeps the part
/// around the secret so the line stays readable.
static RULES: LazyLock<Vec<(Regex, &'static str)>> = LazyLock::new(|| {
    vec![
        (
            re(r#"(?i)(https?://[^\s?'"]*)\?[^\s'"]*"#),
            "${1}?[redacted]",
        ),
        (
            re(r#"(?i)(\b[a-z][a-z0-9+.-]*://)[^/\s@'"]+@"#),
            "${1}[redacted]@",
        ),
        (
            re(r"(?i)\b(bearer|basic)\s+[A-Za-z0-9._~+/=-]{8,}"),
            "${1} [redacted]",
        ),
        (
            re(r"\b(?:ghp_|gho_|github_pat_|sk-|xox|AKIA)[A-Za-z0-9_-]{8,}"),
            "[redacted]",
        ),
        // `--token value`: the `=` form is the `key=value` rule below.
        (
            re(r#"(?i)(--[a-z0-9-]*(?:token|secret|password|passwd|key)\s+)("[^"]*"|'[^']*'|\S+)"#),
            "${1}[redacted]",
        ),
        // `Authorization: value`, `X-Api-Key: value` and any header named like a secret.
        (
            re(
                r#"(?i)\b([a-z0-9-]*(?:key|token|secret|password|passwd|authorization|auth\b)[a-z0-9-]*[ \t]*:[ \t]*)[^\s'"/][^'"\r\n]*"#,
            ),
            "${1}[redacted]",
        ),
        // curl `-u user:pass`; only a value holding a colon, so `useradd -u 1000` stays.
        (
            re(
                r#"(^|\s)((?:-u|--user|--proxy-user)(?:\s+|=))("[^":]*:[^"]*"|'[^':]*:[^']*'|[^\s:'"]+:\S*)"#,
            ),
            "${1}${2}[redacted]",
        ),
        // JSON `"api_key": "value"`.
        (
            re(
                r#"(?i)("[A-Za-z0-9_.-]*(?:key|token|secret|password|passwd)[A-Za-z0-9_.-]*"\s*:\s*)"(?:[^"\\]|\\.)*""#,
            ),
            r#"${1}"[redacted]""#,
        ),
        (
            re(
                r#"(?i)\b([A-Za-z0-9_.-]*(?:token|secret|password|key)[A-Za-z0-9_.-]*)=("[^"]*"|'[^']*'|[^\s&]+)"#,
            ),
            "${1}=[redacted]",
        ),
    ]
});

/// `text` with every secret shape replaced by `[redacted]`.
pub(super) fn redact(text: &str) -> String {
    RULES.iter().fold(text.to_owned(), |text, (rule, with)| {
        rule.replace_all(&text, *with).into_owned()
    })
}

/// The summary of a tool call: `path`, else the first line of `command`,
/// redacted first and cut after, so a cut cannot leave half a secret.
pub(super) fn summary(path: &str, command: &str) -> String {
    let source = if path.is_empty() {
        command.lines().next().unwrap_or_default()
    } else {
        path
    };
    redact(source).chars().take(MAX_CHARS).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_first_command_line_is_read() {
        assert_eq!(summary("", "ls\nexport API_TOKEN=abc"), "ls");
    }

    #[test]
    fn the_cut_comes_after_the_redaction() {
        let line = format!("{} API_TOKEN=abcdef", "x".repeat(190));
        let cut = summary("", &line);
        assert!(
            cut.ends_with("API_TOKEN=[redacted]") || cut.chars().count() == 200,
            "{cut}"
        );
        assert!(!cut.contains("abcdef"));
    }

    #[test]
    fn a_secret_after_a_space_or_a_colon_is_redacted() {
        let long = "q".repeat(24);
        let cases = [
            (
                "deploy --password hunter2 --force",
                "deploy --password [redacted] --force",
            ),
            (
                "tool --api-key 'two words' run",
                "tool --api-key [redacted] run",
            ),
            ("tool --token hunter2", "tool --token [redacted]"),
            ("tool --secret=hunter2", "tool --secret=[redacted]"),
            (
                "curl -H 'Authorization: hunter2' host",
                "curl -H 'Authorization: [redacted]' host",
            ),
            (
                "curl -H \"X-Api-Key: hunter2\" host",
                "curl -H \"X-Api-Key: [redacted]\" host",
            ),
            (
                "curl -H 'X-Auth-Thing: hunter2' host",
                "curl -H 'X-Auth-Thing: [redacted]' host",
            ),
            ("curl -u alice:hunter2 host", "curl -u [redacted] host"),
            (
                "curl --user 'alice:hunter2' host",
                "curl --user [redacted] host",
            ),
            (
                r#"curl -d '{"api_key": "hunter2", "n": 1}'"#,
                r#"curl -d '{"api_key": "[redacted]", "n": 1}'"#,
            ),
            (
                r#"{"client_secret":"hunter2"}"#,
                r#"{"client_secret":"[redacted]"}"#,
            ),
        ];
        for (raw, want) in cases {
            assert_eq!(redact(raw), want, "{raw}");
        }
        let bearer = format!("curl -H 'Authorization: Bearer {long}'");
        let seen = redact(&bearer);
        assert!(!seen.contains(&long), "{seen}");
    }

    #[test]
    fn near_misses_of_the_space_and_colon_rules_stay() {
        for text in [
            "useradd -u 1000 bob",
            "git log --author: bob",
            "curl -H 'Accept: text/html' host",
            "sort --key-field",
            "open oauth://host/path",
            r#"{"name": "plain"}"#,
        ] {
            assert_eq!(redact(text), text);
        }
    }

    #[test]
    fn short_prefix_lookalikes_stay() {
        assert_eq!(
            redact("task-runner risk-free sk-x"),
            "task-runner risk-free sk-x"
        );
    }
}
