//! Forge detection and calls (`gh`, `glab`). A library: no verb of its own,
//! called by `finalize`, `doctor` and `goal`.
//!
//! This module never mutates a forge: [`command`] builds argv lists for the
//! writes (the caller decides whether to run them) and only the read-only
//! queries in [`reads`] run. Every subprocess goes through [`run`], which
//! never fails: a missing executable is `present: false`.

pub(crate) mod command;
pub(crate) mod reads;
#[cfg(test)]
#[cfg(unix)]
mod stub;
pub(crate) mod url;

use std::path::Path;
use std::sync::LazyLock;
use std::time::Duration;

use regex::Regex;
use serde::Serialize;

use url::{remote_host, remote_repo};

use crate::git;
use crate::proc::{self, EnvFilter, Ran};
use crate::py::{py_strip, re, splitlines};
use crate::state::homes::{Homes, homes};
use crate::state::memory::find_memory;

/// The spine's default bound for one forge call.
pub(crate) const TIMEOUT: Duration = Duration::from_secs(60);

static LOGGED_IN_RE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(Logged in to|Failed to log in to) (\S+) (?:account|as) (\S+)(?: \(([^)]*)\))?")
});
static ACTIVE_RE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)Active account:\s*(true|false)"));
static SCOPES_RE: LazyLock<Regex> = LazyLock::new(|| re(r"Token scopes:\s*(.*)"));
static ENV_NAME_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^[A-Z][A-Z0-9_]*$"));

/// Which forge a repository lives on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Kind {
    Github,
    Gitlab,
    None,
}

impl Kind {
    /// The CLI that talks to this forge.
    #[must_use]
    pub(crate) fn cli(self) -> Option<&'static str> {
        match self {
            Self::Github => Some("gh"),
            Self::Gitlab => Some("glab"),
            Self::None => None,
        }
    }
}

/// Where [`detect`] got its answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Source {
    Pointer,
    Host,
    AuthProbe,
    None,
}

/// What [`detect`] found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Detected {
    pub(crate) forge: Kind,
    pub(crate) host: Option<String>,
    pub(crate) repo: Option<String>,
    pub(crate) source: Source,
}

/// What [`probe`] found about the CLI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Probe {
    pub(crate) cli: Option<&'static str>,
    pub(crate) present: bool,
    pub(crate) authenticated: bool,
    pub(crate) identity: Option<String>,
    pub(crate) credential_source: Option<String>,
    pub(crate) scopes: Option<Vec<String>>,
    pub(crate) raw_code: Option<i32>,
}

/// Runs `argv` (never a shell) with prompts and colour off, waiting at most
/// `timeout`. Code 127 and 126 (`present: false`) mean the program is missing
/// or not executable, 124 (`present: true`) a timeout.
#[must_use]
pub(crate) fn run(argv: &[&str], cwd: Option<&Path>, timeout: Duration) -> Ran {
    #[cfg(all(test, unix))]
    let redirected = stub::redirect(argv);
    #[cfg(all(test, unix))]
    let owned: Vec<&str> = redirected.iter().map(String::as_str).collect();
    #[cfg(all(test, unix))]
    let argv = owned.as_slice();
    let env = EnvFilter {
        remove: &[],
        set: &[("GH_PROMPT_DISABLED", "1"), ("NO_COLOR", "1")],
    };
    proc::run(argv, cwd, env, None, timeout)
}

fn run_owned(argv: &[String], cwd: Option<&Path>) -> Ran {
    let argv: Vec<&str> = argv.iter().map(String::as_str).collect();
    run(&argv, cwd, TIMEOUT)
}

fn origin_url(root: &Path) -> String {
    let out = git::run(root, &["remote", "get-url", "origin"]);
    if out.success() {
        py_strip(&out.stdout).to_owned()
    } else {
        String::new()
    }
}

/// Which forge `root` lives on: the Pointers `Forge:` row, else the host of
/// `origin` (github.com, gitlab.com, or whichever CLI is authenticated for
/// it), else none. `homes` is read from `hex.md` when `None`.
#[must_use]
pub(crate) fn detect(root: &Path, known: Option<&Homes>) -> Detected {
    let computed;
    let known = if let Some(known) = known {
        known
    } else {
        computed = homes(find_memory(root).as_deref());
        &computed
    };
    let url = origin_url(root);
    let (rhost, rrepo) = (remote_host(&url), remote_repo(&url));
    if let Some(ptr) = known.forge.as_ref().filter(|ptr| ptr.valid) {
        if ptr.value == "none" {
            return Detected {
                forge: Kind::None,
                host: ptr.host.clone(),
                repo: None,
                source: Source::Pointer,
            };
        }
        let forge = if ptr.value == "github" {
            Kind::Github
        } else {
            Kind::Gitlab
        };
        return Detected {
            forge,
            host: ptr.host.clone().filter(|h| !h.is_empty()).or(rhost),
            repo: rrepo,
            source: Source::Pointer,
        };
    }
    let known_host = |host: &str, forge| Detected {
        forge,
        host: Some(host.to_owned()),
        repo: rrepo.clone(),
        source: Source::Host,
    };
    match rhost.as_deref() {
        Some("github.com") => return known_host("github.com", Kind::Github),
        Some("gitlab.com") => return known_host("gitlab.com", Kind::Gitlab),
        _ => {}
    }
    if let Some(host) = rhost.as_deref() {
        for forge in [Kind::Github, Kind::Gitlab] {
            let cli = forge.cli().unwrap_or_default();
            if run(
                &[cli, "auth", "status", "--hostname", host],
                Some(root),
                TIMEOUT,
            )
            .code
                == 0
            {
                return Detected {
                    forge,
                    host: rhost,
                    repo: rrepo,
                    source: Source::AuthProbe,
                };
            }
        }
    }
    Detected {
        forge: Kind::None,
        host: rhost,
        repo: rrepo,
        source: Source::None,
    }
}

/// One account block of `auth status` output.
struct Block {
    ok: bool,
    login: String,
    source: String,
    active: Option<bool>,
    scopes: Option<String>,
}

fn blocks(text: &str) -> Vec<Block> {
    let mut found: Vec<Block> = Vec::new();
    for line in splitlines(text) {
        if let Some(m) = LOGGED_IN_RE.captures(line) {
            let group = |i| m.get(i).map_or("", |g| g.as_str()).to_owned();
            found.push(Block {
                ok: group(1) == "Logged in to",
                login: group(3),
                source: group(4),
                active: None,
                scopes: None,
            });
        } else if let Some(last) = found.last_mut() {
            if let Some(m) = ACTIVE_RE.captures(line) {
                last.active = Some(
                    m.get(1)
                        .is_some_and(|g| g.as_str().eq_ignore_ascii_case("true")),
                );
            }
            if let Some(m) = SCOPES_RE.captures(line) {
                last.scopes = Some(py_strip(m.get(1).map_or("", |g| g.as_str())).to_owned());
            }
        }
    }
    found
}

/// Whether the CLI for `det` exists and is logged in, with who and how.
///
/// With several accounts the exit code reflects any broken one, so the active
/// account's block decides; a single old-format account (no marker) needs exit 0.
#[must_use]
pub(crate) fn probe(det: &Detected) -> Probe {
    let mut out = Probe {
        cli: det.forge.cli(),
        present: false,
        authenticated: false,
        identity: None,
        credential_source: None,
        scopes: None,
        raw_code: None,
    };
    let Some(cli) = out.cli else {
        return out;
    };
    let mut argv = vec![cli.to_owned(), "auth".to_owned(), "status".to_owned()];
    if let Some(host) = det.host.as_ref().filter(|h| !h.is_empty()) {
        argv.extend(["--hostname".to_owned(), host.clone()]);
    }
    let ran = run_owned(&argv, None);
    out.present = ran.present;
    out.raw_code = Some(ran.code);
    if !ran.present {
        return out;
    }
    let found = blocks(&format!("{}\n{}", ran.stdout, ran.stderr));
    let mut chosen = found.iter().find(|b| b.active == Some(true));
    if chosen.is_none() && found.iter().all(|b| b.active.is_none()) && ran.code == 0 {
        chosen = found.iter().find(|b| b.ok);
    }
    let Some(chosen) = chosen.filter(|b| b.ok) else {
        return out;
    };
    out.authenticated = true;
    out.identity = Some(chosen.login.clone());
    out.credential_source = Some(
        if ENV_NAME_RE.is_match(&chosen.source) && chosen.source.contains("TOKEN") {
            format!("env:{}", chosen.source)
        } else {
            "ambient".to_owned()
        },
    );
    if let Some(sc) = chosen
        .scopes
        .as_deref()
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("none"))
    {
        let scopes = sc
            .split(',')
            .map(|x| x.trim_matches([' ', '\'', '"']))
            .filter(|x| !x.is_empty())
            .map(str::to_owned)
            .collect();
        out.scopes = Some(scopes);
    }
    out
}

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use super::stub::Stub;
    use super::*;

    fn gh() -> Detected {
        det(Kind::Github, "github.com")
    }

    fn gl() -> Detected {
        det(Kind::Gitlab, "gitlab.com")
    }

    fn det(forge: Kind, host: &str) -> Detected {
        Detected {
            forge,
            host: Some(host.to_owned()),
            repo: None,
            source: Source::Host,
        }
    }

    fn repo_with_origin(url: Option<&str>) -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(git::run(dir.path(), &["init", "-q", "-b", "main"]).success());
        if let Some(url) = url {
            assert!(git::run(dir.path(), &["remote", "add", "origin", url]).success());
        }
        dir
    }

    fn pointers(dir: &Path, rows: &[&str]) {
        let file = dir.join(".agents/memory/hex.md");
        std::fs::create_dir_all(file.parent().expect("parent")).expect("mkdir");
        let rows = rows.join("\n- ");
        std::fs::write(file, format!("## Pointers\n\n- {rows}\n")).expect("write");
    }

    #[test]
    fn detect_pointer_wins() {
        let _stub = Stub::new();
        let repo = repo_with_origin(Some("https://github.com/o/r.git"));
        pointers(repo.path(), &["Forge: gitlab git.example.com"]);
        let d = detect(repo.path(), None);
        assert_eq!(
            (d.forge, d.host.as_deref(), d.source),
            (Kind::Gitlab, Some("git.example.com"), Source::Pointer)
        );
    }

    #[test]
    fn detect_pointer_without_host_takes_the_remote_host() {
        let _stub = Stub::new();
        let repo = repo_with_origin(Some("git@git.example.com:g/p.git"));
        pointers(repo.path(), &["Forge: gitlab"]);
        let d = detect(repo.path(), None);
        assert_eq!(
            (d.forge, d.host.as_deref(), d.repo.as_deref(), d.source),
            (
                Kind::Gitlab,
                Some("git.example.com"),
                Some("g/p"),
                Source::Pointer
            )
        );
    }

    #[test]
    fn detect_pointer_none_is_a_declared_no_forge() {
        let _stub = Stub::new();
        let repo = repo_with_origin(Some("https://github.com/o/r.git"));
        pointers(repo.path(), &["Forge: none"]);
        let d = detect(repo.path(), None);
        assert_eq!((d.forge, d.source), (Kind::None, Source::Pointer));
    }

    #[test]
    fn detect_known_hosts_need_no_probe() {
        let stub = Stub::new();
        for (url, forge, host, repo) in [
            (
                "https://github.com/o/r.git",
                Kind::Github,
                "github.com",
                "o/r",
            ),
            (
                "git@gitlab.com:g/sub/p.git",
                Kind::Gitlab,
                "gitlab.com",
                "g/sub/p",
            ),
        ] {
            let dir = repo_with_origin(Some(url));
            let d = detect(dir.path(), None);
            assert_eq!(
                (d.forge, d.host.as_deref(), d.repo.as_deref(), d.source),
                (forge, Some(host), Some(repo), Source::Host)
            );
        }
        assert_eq!(stub.calls(), Vec::<String>::new());
    }

    #[test]
    fn detect_other_host_by_auth_probe_prefers_gh() {
        let stub = Stub::new();
        let repo = repo_with_origin(Some("git@git.example.com:g/p.git"));
        stub.respond(
            "gh",
            &["auth", "status", "--hostname", "git.example.com"],
            "",
            "Logged in",
            0,
        );
        stub.respond(
            "glab",
            &["auth", "status", "--hostname", "git.example.com"],
            "",
            "Logged in",
            0,
        );
        let d = detect(repo.path(), None);
        assert_eq!((d.forge, d.source), (Kind::Github, Source::AuthProbe));
    }

    #[test]
    fn detect_other_host_by_auth_probe() {
        let stub = Stub::new();
        let repo = repo_with_origin(Some("git@git.example.com:g/p.git"));
        stub.respond(
            "gh",
            &["auth", "status", "--hostname", "git.example.com"],
            "",
            "",
            1,
        );
        stub.respond(
            "glab",
            &["auth", "status", "--hostname", "git.example.com"],
            "",
            "Logged in",
            0,
        );
        let d = detect(repo.path(), None);
        assert_eq!((d.forge, d.source), (Kind::Gitlab, Source::AuthProbe));
    }

    #[test]
    fn detect_unknown_host_without_clis_is_none() {
        let _stub = Stub::new();
        let repo = repo_with_origin(Some("git@git.example.com:g/p.git"));
        let d = detect(repo.path(), None);
        assert_eq!(
            (d.forge, d.host.as_deref(), d.source),
            (Kind::None, Some("git.example.com"), Source::None)
        );
    }

    #[test]
    fn detect_without_a_remote_is_none() {
        let _stub = Stub::new();
        let repo = repo_with_origin(None);
        assert_eq!(detect(repo.path(), None).forge, Kind::None);
    }

    #[test]
    fn detect_unsupported_pointer_value_falls_through_to_the_host() {
        let _stub = Stub::new();
        let repo = repo_with_origin(Some("https://github.com/o/r.git"));
        pointers(repo.path(), &["Forge: gitea"]);
        assert_eq!(detect(repo.path(), None).source, Source::Host);
    }

    #[test]
    fn run_never_fails_for_a_missing_executable() {
        let _stub = Stub::new();
        let res = run(&["definitely-not-installed", "x"], None, TIMEOUT);
        assert!(!res.present && res.code != 0);
    }

    #[test]
    fn run_captures_output() {
        let stub = Stub::new();
        stub.respond("gh", &["x"], "out", "err", 3);
        let res = run(&["gh", "x"], None, TIMEOUT);
        assert_eq!(
            (
                res.code,
                res.stdout.as_str(),
                res.stderr.as_str(),
                res.present
            ),
            (3, "out", "err", true)
        );
    }

    #[test]
    fn run_turns_prompts_and_colour_off() {
        let stub = Stub::new();
        stub.script(
            "envcheck",
            "printf '%s,%s' \"$GH_PROMPT_DISABLED\" \"$NO_COLOR\"",
        );
        assert_eq!(run(&["envcheck"], None, TIMEOUT).stdout, "1,1");
    }

    #[test]
    fn run_bounds_a_hanging_call() {
        let stub = Stub::new();
        stub.script("hang", "sleep 30");
        let res = run(&["hang"], None, Duration::from_millis(300));
        assert_eq!((res.code, res.present, res.timed_out), (124, true, true));
    }

    #[test]
    fn run_decodes_invalid_utf8_with_replacement() {
        let stub = Stub::new();
        stub.script("bad", "printf 'ok \\377 end'");
        let res = run(&["bad"], None, TIMEOUT);
        assert!(res.code == 0 && res.stdout.starts_with("ok") && res.stdout.ends_with("end"));
    }

    const GH_NEW: &str = "github.com
  ✓ Logged in to github.com account octocat (keyring)
  - Active account: true
  - Git operations protocol: https
  - Token: gho_************************************
  - Token scopes: 'gist', 'read:org', 'repo', 'workflow'
";

    fn auth(stub: &Stub, cli: &str, host: &str, stdout: &str, stderr: &str, code: i32) {
        stub.respond(
            cli,
            &["auth", "status", "--hostname", host],
            stdout,
            stderr,
            code,
        );
    }

    #[test]
    fn probe_absent_cli() {
        let _stub = Stub::new();
        let res = probe(&gh());
        assert!(!res.present && !res.authenticated);
        assert_eq!(res.cli, Some("gh"));
    }

    #[test]
    fn probe_no_forge_has_no_cli() {
        let _stub = Stub::new();
        let res = probe(&Detected {
            forge: Kind::None,
            host: None,
            repo: None,
            source: Source::None,
        });
        assert_eq!(
            (res.cli, res.present, res.authenticated),
            (None, false, false)
        );
    }

    #[test]
    fn probe_gh_ambient_login_and_scopes_either_stream() {
        for on_stdout in [true, false] {
            let stub = Stub::new();
            let (out, err) = if on_stdout {
                (GH_NEW, "")
            } else {
                ("", GH_NEW)
            };
            auth(&stub, "gh", "github.com", out, err, 0);
            let res = probe(&gh());
            assert!(res.authenticated && res.present);
            assert_eq!(
                (res.identity.as_deref(), res.credential_source.as_deref()),
                (Some("octocat"), Some("ambient"))
            );
            assert_eq!(
                res.scopes,
                Some(
                    ["gist", "read:org", "repo", "workflow"]
                        .map(str::to_owned)
                        .to_vec()
                )
            );
        }
    }

    #[test]
    fn probe_gh_older_text_with_config_path_source() {
        let stub = Stub::new();
        auth(
            &stub,
            "gh",
            "github.com",
            "github.com\n  ✓ Logged in to github.com as octocat (/home/u/.config/gh/hosts.yml)\n  ✓ Token scopes: repo, workflow\n",
            "",
            0,
        );
        let res = probe(&gh());
        assert_eq!(
            (res.identity.as_deref(), res.credential_source.as_deref()),
            (Some("octocat"), Some("ambient"))
        );
        assert_eq!(
            res.scopes,
            Some(vec!["repo".to_owned(), "workflow".to_owned()])
        );
    }

    #[test]
    fn probe_gh_env_token_source() {
        for var in ["GH_TOKEN", "GITHUB_TOKEN", "GH_ENTERPRISE_TOKEN"] {
            let stub = Stub::new();
            let text = format!(
                "  ✓ Logged in to github.com account bot ({var})\n  - Token scopes: 'repo'\n"
            );
            auth(&stub, "gh", "github.com", "", &text, 0);
            assert_eq!(probe(&gh()).credential_source, Some(format!("env:{var}")));
        }
    }

    #[test]
    fn probe_gh_without_a_scopes_line_reports_none() {
        let stub = Stub::new();
        auth(
            &stub,
            "gh",
            "github.com",
            "  ✓ Logged in to github.com account bot (GH_TOKEN)\n",
            "",
            0,
        );
        assert_eq!(probe(&gh()).scopes, None);
    }

    #[test]
    fn probe_gh_unauthenticated() {
        let stub = Stub::new();
        auth(
            &stub,
            "gh",
            "github.com",
            "",
            "You are not logged into any GitHub hosts. To log in, run: gh auth login\n",
            1,
        );
        let res = probe(&gh());
        assert!(res.present && !res.authenticated);
        assert_eq!((res.identity, res.raw_code), (None, Some(1)));
    }

    #[test]
    fn probe_glab_ambient() {
        let stub = Stub::new();
        auth(
            &stub,
            "glab",
            "gitlab.com",
            "",
            "gitlab.com\n  ✓ Logged in to gitlab.com as tanuki (/home/u/.config/glab-cli/config.yml)\n  ✓ Token: **************\n",
            0,
        );
        let res = probe(&gl());
        assert_eq!(res.cli, Some("glab"));
        assert!(res.authenticated);
        assert_eq!(
            (
                res.identity.as_deref(),
                res.credential_source.as_deref(),
                res.scopes
            ),
            (Some("tanuki"), Some("ambient"), None)
        );
    }

    const MULTI: &str = "github.com
  X Failed to log in to github.com account stale (keyring)
  - Active account: false
  - The token in keyring is invalid.

  ✓ Logged in to github.com account octocat (keyring)
  - Active account: true
  - Token scopes: 'repo'
";

    #[test]
    fn probe_gh_several_accounts_the_active_one_decides() {
        let stub = Stub::new();
        auth(&stub, "gh", "github.com", "", MULTI, 1);
        let res = probe(&gh());
        assert!(res.authenticated);
        assert_eq!(res.identity.as_deref(), Some("octocat"));
        assert_eq!(res.scopes, Some(vec!["repo".to_owned()]));
    }

    #[test]
    fn probe_gh_broken_active_account_is_unauthenticated() {
        let stub = Stub::new();
        let swapped = MULTI
            .replace("Active account: false", "Active account: TMP")
            .replace("Active account: true", "Active account: false")
            .replace("Active account: TMP", "Active account: true");
        auth(&stub, "gh", "github.com", "", &swapped, 1);
        let res = probe(&gh());
        assert!(!res.authenticated);
        assert_eq!(res.identity, None);
    }

    #[test]
    fn probe_gh_scopes_none_is_unknown() {
        let stub = Stub::new();
        auth(
            &stub,
            "gh",
            "github.com",
            "  ✓ Logged in to github.com account bot (GH_TOKEN)\n  - Token scopes: none\n",
            "",
            0,
        );
        assert_eq!(probe(&gh()).scopes, None);
    }

    #[test]
    fn probe_glab_env_name_in_parentheses() {
        let stub = Stub::new();
        auth(
            &stub,
            "glab",
            "gitlab.com",
            "  ✓ Logged in to gitlab.com as tanuki (GITLAB_TOKEN)\n",
            "",
            0,
        );
        assert_eq!(
            probe(&gl()).credential_source.as_deref(),
            Some("env:GITLAB_TOKEN")
        );
    }
}
