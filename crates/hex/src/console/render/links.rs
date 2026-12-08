//! Link rewriting (C-3065): where a link or image URL of a record may point.
//! Anything not allowed is [`Target::Plain`], shown as its text.

use std::fmt::Write as _;

/// What a URL of a record becomes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Target {
    /// A console path or a fragment of the page.
    Local(String),
    /// `https:` or `mailto:`: opens in a new tab and shows its host.
    External { href: String, host: String },
    /// No link: the text stands alone.
    Plain,
}

/// Classifies `url` found in the record at `record`; `image` selects `/f/` for
/// every relative path.
pub(super) fn classify(url: &str, record: &str, image: bool) -> Target {
    let url = url.trim();
    // Browsers read `\` as `/`, so `https://evil\@github.com` would open evil
    // while the host badge (split on `@`) names github.com.
    if url.is_empty()
        || url
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || c == '\\')
    {
        return Target::Plain;
    }
    if url.starts_with('#') {
        return if image {
            Target::Plain
        } else {
            Target::Local(url.to_owned())
        };
    }
    if url.starts_with("//") {
        return Target::Plain;
    }
    // A colon before any slash, `?` or `#` makes a scheme; only two are allowed.
    if let Some((scheme, rest)) = url.split_once(':')
        && !scheme.contains(['/', '?', '#'])
    {
        return external(url, &scheme.to_ascii_lowercase(), rest, image);
    }
    relative(url, record, image)
}

fn external(url: &str, scheme: &str, rest: &str, image: bool) -> Target {
    let host = match scheme {
        "https" => rest.strip_prefix("//").map(|authority| {
            let end = authority.find(['/', '?', '#']).unwrap_or(authority.len());
            let authority = authority.get(..end).unwrap_or_default();
            authority.rsplit('@').next().unwrap_or_default().to_owned()
        }),
        "mailto" if !image => {
            let address = rest.split('?').next().unwrap_or_default();
            address
                .rsplit_once('@')
                .map(|(_, domain)| domain.to_owned())
        }
        _ => None,
    };
    match host.filter(|host| !host.is_empty()) {
        Some(host) => Target::External {
            href: url.to_owned(),
            host,
        },
        None => Target::Plain,
    }
}

fn relative(url: &str, record: &str, image: bool) -> Target {
    if url.starts_with("/f/") || url.starts_with("/r/") {
        return Target::Local(encode(url));
    }
    let (path_query, fragment) = url
        .split_once('#')
        .map_or((url, None), |(p, f)| (p, Some(f)));
    let (path, query) = path_query
        .split_once('?')
        .map_or((path_query, None), |(p, q)| (p, Some(q)));
    if path.is_empty() || path.contains('\\') {
        return Target::Plain;
    }
    let mut parts: Vec<&str> = match path.strip_prefix('/') {
        Some(_) => Vec::new(),
        None => record
            .rsplit_once('/')
            .map_or("", |(dir, _)| dir)
            .split('/')
            .filter(|part| !part.is_empty())
            .collect(),
    };
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return Target::Plain;
                }
            }
            other => parts.push(other),
        }
    }
    if parts.is_empty() {
        return Target::Plain;
    }
    let markdown = path.to_ascii_lowercase().ends_with(".md");
    let mut href = String::from(if markdown && !image { "/r/" } else { "/f/" });
    href.push_str(&encode(&parts.join("/")));
    if let Some(query) = query {
        href.push('?');
        href.push_str(&encode(query));
    }
    if let Some(fragment) = fragment {
        href.push('#');
        href.push_str(&encode(fragment));
    }
    Target::Local(href)
}

/// Percent-encodes what a URL cannot carry; existing `%` escapes stay.
fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~%!$&'()*+,;=:@/".contains(&byte) {
            out.push(char::from(byte));
        } else {
            // Writing to a String cannot fail.
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const REC: &str = "docs/guide/a.md";

    fn local(url: &str, image: bool) -> Option<String> {
        match classify(url, REC, image) {
            Target::Local(href) => Some(href),
            _ => None,
        }
    }

    #[test]
    fn relative_paths_resolve_against_the_record_directory() {
        assert_eq!(
            local("../b.md#part", false).as_deref(),
            Some("/r/docs/b.md#part")
        );
        assert_eq!(local("c.md", false).as_deref(), Some("/r/docs/guide/c.md"));
        assert_eq!(
            local("img/p.png", true).as_deref(),
            Some("/f/docs/guide/img/p.png")
        );
        assert_eq!(local("/x/y.md", false).as_deref(), Some("/r/x/y.md"));
        assert_eq!(
            local("/f/paths/pic.svg", true).as_deref(),
            Some("/f/paths/pic.svg")
        );
        assert_eq!(local("#top", false).as_deref(), Some("#top"));
    }

    #[test]
    fn a_path_above_the_root_is_plain() {
        assert_eq!(classify("../../../x.md", REC, false), Target::Plain);
        assert_eq!(classify("..\\x.md", REC, false), Target::Plain);
    }

    #[test]
    fn only_https_and_mailto_leave_the_console() {
        assert!(matches!(
            classify("https://user@example.com:8080/p", REC, false),
            Target::External { host, .. } if host == "example.com:8080"
        ));
        assert!(matches!(
            classify("mailto:a@example.org", REC, false),
            Target::External { host, .. } if host == "example.org"
        ));
        for bad in [
            "http://example.com",
            "javascript:alert(1)",
            "JavaScript:alert(1)",
            "java\tscript:alert(1)",
            "data:text/html;base64,AAAA",
            "//evil.example/x",
            "ftp://x",
            "https://evil.example\\@github.com/x",
            "https://evil.example\\x",
        ] {
            assert_eq!(classify(bad, REC, false), Target::Plain, "{bad}");
        }
        assert_eq!(classify("mailto:a@example.org", REC, true), Target::Plain);
    }
}
