//! Remote URL parsing: `https://`, `ssh://` and SCP-style `user@host:path`.

use std::sync::LazyLock;

use regex::Regex;

use crate::py::{py_strip, re};

static URL_RE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^([A-Za-z][A-Za-z0-9+.-]*)://(?:[^@/]*@)?(\[[^\]]+\]|[^/:@]+)(?::(\d+))?(?:/(.*))?$")
});
static SCP_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:[^@/:\s]+@)?([^/:@\s]+):(.+)$"));

/// `(host, path)` of a remote URL, or `None` when it names no host.
fn split(url: &str) -> Option<(String, Option<String>)> {
    let url = py_strip(url);
    let (host, path) = if let Some(m) = URL_RE.captures(url) {
        let scheme = m.get(1).map_or("", |g| g.as_str()).to_lowercase();
        let mut host = m.get(2).map_or("", |g| g.as_str()).to_owned();
        // An https port names the host; ssh's does not.
        if let (Some(port), "http" | "https") = (m.get(3), scheme.as_str()) {
            host.push(':');
            host.push_str(port.as_str());
        }
        (host, m.get(4).map_or("", |g| g.as_str()).to_owned())
    } else if url.contains("://") {
        return None;
    } else {
        let m = SCP_RE.captures(url)?;
        let host = m.get(1).map_or("", |g| g.as_str());
        let path = m.get(2).map_or("", |g| g.as_str());
        // A one-letter "host" is a Windows drive; `//` after the colon is a URL scheme.
        if host.chars().count() == 1 || path.starts_with("//") {
            return None;
        }
        (host.to_owned(), path.to_owned())
    };
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    Some((
        host.to_lowercase(),
        (!path.is_empty()).then(|| path.to_owned()),
    ))
}

/// The host of a remote URL (with an https port), lower-cased.
#[must_use]
pub(crate) fn remote_host(url: &str) -> Option<String> {
    split(url).map(|(host, _)| host)
}

/// `owner/repo` (or `group/.../project`) of a remote URL, without `.git`.
#[must_use]
pub(crate) fn remote_repo(url: &str) -> Option<String> {
    split(url)
        .and_then(|(_, path)| path)
        .filter(|path| path.contains('/'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_url_parsing() {
        let cases = [
            ("https://github.com/o/r.git", "github.com", "o/r"),
            ("https://github.com/o/r", "github.com", "o/r"),
            ("https://user:tok@github.com/o/r.git", "github.com", "o/r"),
            ("git@gitlab.com:g/sub/p.git", "gitlab.com", "g/sub/p"),
            ("gitlab.com:g/p.git", "gitlab.com", "g/p"),
            (
                "ssh://git@git.example.com:2222/g/p.git",
                "git.example.com",
                "g/p",
            ),
            (
                "ssh://git.example.com/g/sub/p/",
                "git.example.com",
                "g/sub/p",
            ),
            (
                "https://git.example.com:8443/g/p.git",
                "git.example.com:8443",
                "g/p",
            ),
            (
                "http://git.example.com:8080/g/p",
                "git.example.com:8080",
                "g/p",
            ),
            ("https://GitHub.com/O/R.git", "github.com", "O/R"),
        ];
        for (url, host, path) in cases {
            assert_eq!(remote_host(url).as_deref(), Some(host), "{url}");
            assert_eq!(remote_repo(url).as_deref(), Some(path), "{url}");
        }
    }

    #[test]
    fn local_remotes_have_no_host() {
        for url in [
            "/tmp/origin.git",
            "../origin.git",
            "file:///tmp/o.git",
            "",
            "origin",
        ] {
            assert_eq!(remote_host(url), None, "{url}");
            assert_eq!(remote_repo(url), None, "{url}");
        }
    }
}
