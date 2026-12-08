//! Contract tests of the page shell's diagram lines: the stylesheet link a
//! page with a drawn block carries and a plain page does not (C-3556, server
//! half), the `hex-frame` meta that names the frame set (C-3578), and the page
//! weight of a page of ten diagrams (S-3542, C-3099c).
//!
//! Contracts: C-3099c, C-3556, C-3578, S-3542.

use std::fs;

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod console_common;

use console_common::{Server, TempRepo, block_on, crate_dir, http_client, session_cookie};

const CSS: &str = "hex-diagram.css";

/// The five release 1 types, with the corpus files of the two diagrams each page of that type holds.
const TYPES: [&str; 5] = ["flowchart", "sequence", "state", "class", "er"];

fn corpus(name: &str) -> String {
    let path = crate_dir().join("tests/fixtures/diagrams/docs").join(name);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn fence(source: &str) -> String {
    format!("```mermaid\n{}\n```\n\n", source.trim_end())
}

/// A page of the repository's own Markdown: `intro`, then the two corpus diagrams of each type named.
fn markdown(types: &[&str]) -> String {
    let mut text = String::from("# A page\n\nSome words before the diagrams.\n\n");
    for kind in types {
        for number in ["01", "02"] {
            text.push_str(&fence(&corpus(&format!("{kind}-{number}.mmd"))));
        }
    }
    text
}

/// A started server over a repository holding `docs/plain.md` and `docs/drawn.md`.
fn serve(files: &[(&str, &str)], env: &[(&str, &std::ffi::OsStr)]) -> (TempRepo, Server, String) {
    let repo = TempRepo::new();
    for (path, text) in files {
        repo.write(path, text);
    }
    repo.commit_all("pages");
    let server = Server::start_with_env(&repo, &[], env).unwrap_or_else(|error| panic!("{error}"));
    let cookie = session_cookie(&server);
    (repo, server, cookie)
}

fn page(server: &Server, cookie: &str, record: &str) -> String {
    let url = format!("{}/r/{record}", server.base_url());
    let (status, html) = block_on(async {
        let response = http_client()
            .get(url)
            .header(reqwest::header::COOKIE, cookie)
            .header(reqwest::header::ACCEPT, "text/html")
            .send()
            .await
            .unwrap_or_else(|e| panic!("GET {record}: {e}"));
        let status = response.status().as_u16();
        (
            status,
            response.text().await.unwrap_or_else(|e| panic!("{e}")),
        )
    });
    assert_eq!(status, 200, "{record}: {html}");
    html
}

/// The `link` tags of `html` that name `hex-diagram.css`.
fn css_links(html: &str) -> usize {
    html.split("<link ")
        .skip(1)
        .filter(|rest| {
            rest.split_once('>')
                .is_some_and(|(tag, _)| tag.contains(CSS))
        })
        .count()
}

/// The head of `html`.
fn head_of(html: &str) -> &str {
    html.split_once("</head>")
        .unwrap_or_else(|| panic!("no head in {html}"))
        .0
}

/// The value of `attr` on the first tag of `html` that starts with `open`.
fn attr_of<'a>(html: &'a str, open: &str, attr: &str) -> Option<&'a str> {
    let tag = html.split_once(open)?.1.split_once('>')?.0;
    let rest = tag.split_once(&format!("{attr}=\""))?.1;
    Some(rest.split_once('"')?.0)
}

/// 16 lowercase hex digits, the shape of the frame hash.
fn is_frame_hash(text: &str) -> bool {
    text.len() == 16 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

const PLAIN: &str = "# Plain\n\nNo diagram here.\n\n```rust\nfn main() {}\n```\n";

/// C-3556 (server half), S-3542: the stylesheet is linked in the head of a page whose
/// first render holds a diagram stage, and of no other page; the page that lacks it
/// still names the asset in `template#hex-diagram-css` for `hex.js` to append. A build
/// whose bundle does not embed the asset links nothing.
#[test]
fn shell_links_diagram_css_iff_stage() {
    let drawn = markdown(&["flowchart"]);
    let (_repo, server, cookie) =
        serve(&[("docs/plain.md", PLAIN), ("docs/drawn.md", &drawn)], &[]);
    let url = hex_ui::asset_url(CSS);
    let drawn_page = page(&server, &cookie, "docs/drawn.md");
    let plain_page = page(&server, &cookie, "docs/plain.md");
    assert!(drawn_page.contains("<hex-diagram"), "{drawn_page}");
    assert!(!plain_page.contains("<hex-diagram"), "{plain_page}");

    assert_eq!(
        css_links(&plain_page),
        0,
        "a plain page requests no diagram css"
    );
    if let Some(url) = url {
        assert_eq!(css_links(&drawn_page), 1, "{drawn_page}");
        let head = head_of(&drawn_page);
        assert!(
            head.contains(&format!("<link rel=\"stylesheet\" href=\"{url}\">")),
            "the link is in the head: {head}"
        );
        for html in [&drawn_page, &plain_page] {
            assert_eq!(
                attr_of(html, "<template id=\"hex-diagram-css\"", "data-href"),
                Some(url.as_str()),
                "{html}"
            );
        }
    } else {
        eprintln!("skipped the embedded half: {CSS} is not embedded in this build");
        assert_eq!(css_links(&drawn_page), 0, "{drawn_page}");
        assert!(!drawn_page.contains("hex-diagram-css"), "{drawn_page}");
    }
}

/// C-3556, amendment 3: every page names the diagram module in `template#hex-diagram-js`
/// for `hex.js` to import, and no page links or preloads it. A build without the
/// asset names nothing.
#[test]
fn shell_names_the_diagram_module() {
    let drawn = markdown(&["flowchart"]);
    let (_repo, server, cookie) =
        serve(&[("docs/plain.md", PLAIN), ("docs/drawn.md", &drawn)], &[]);
    let url = hex_ui::asset_url("hex-diagram.js");
    for record in ["docs/drawn.md", "docs/plain.md"] {
        let html = page(&server, &cookie, record);
        match &url {
            Some(url) => {
                assert_eq!(
                    attr_of(&html, "<template id=\"hex-diagram-js\"", "data-href"),
                    Some(url.as_str()),
                    "{record}: {html}"
                );
                assert!(
                    !html.contains(&format!("src=\"{url}\"")),
                    "{record}: the module is no script tag: {html}"
                );
            }
            None => assert!(!html.contains("hex-diagram-js"), "{record}: {html}"),
        }
        assert!(!html.contains("rel=\"modulepreload\""), "{record}: {html}");
    }
}

/// C-3556: a page whose only diagram is refused holds `figure.dg-off`, no stage, and
/// still links the stylesheet that styles the refusal.
#[test]
fn shell_links_diagram_css_for_a_refusal() {
    let refused = "# Refused\n\n```mermaid\npie title Pets\n    \"Dogs\" : 3\n```\n";
    let (_repo, server, cookie) = serve(&[("docs/refused.md", refused)], &[]);
    let html = page(&server, &cookie, "docs/refused.md");
    assert!(html.contains(" class=\"dg-off\""), "{html}");
    assert!(!html.contains("<hex-diagram"), "{html}");
    if let Some(url) = hex_ui::asset_url(CSS) {
        assert_eq!(css_links(&html), 1, "{html}");
        assert!(
            head_of(&html).contains(&format!("<link rel=\"stylesheet\" href=\"{url}\">")),
            "the link is in the head: {html}"
        );
    } else {
        eprintln!("skipped the embedded half: {CSS} is not embedded in this build");
        assert_eq!(css_links(&html), 0, "{html}");
    }
}

/// C-3578: every page names the served frame set in `<meta name="hex-frame">`, as 16
/// lowercase hex digits, the hash the `/d/` route answers to.
#[test]
fn shell_frame_meta_names_the_frame_hash() {
    let drawn = markdown(&["flowchart"]);
    let (_repo, server, cookie) =
        serve(&[("docs/plain.md", PLAIN), ("docs/drawn.md", &drawn)], &[]);
    let expected = hex::console::diagram::frame::frame_hash()
        .unwrap_or_else(|| panic!("a frame set is embedded"));
    assert!(is_frame_hash(&expected), "{expected}");
    for record in ["docs/drawn.md", "docs/plain.md"] {
        let html = page(&server, &cookie, record);
        let head = head_of(&html);
        assert_eq!(
            attr_of(head, "<meta name=\"hex-frame\"", "content"),
            Some(expected.as_str()),
            "{record}: {head}"
        );
        assert_eq!(head.matches("name=\"hex-frame\"").count(), 1, "{record}");
    }
}

/// C-3578: a frame set that does not load leaves the meta out, on a drawn page and a
/// plain one; the test boot directory without the files is such a set.
#[cfg(feature = "test-seams")]
#[test]
fn shell_frame_meta_absent_without_hash() {
    let none = crate_dir().join("../hex-ui/frame/dist/test/no-such-boot");
    assert!(!none.exists(), "the boot directory must not exist");
    assert!(hex::console::diagram::frame::FrameSet::from_dir(&none).is_err());
    let drawn = markdown(&["flowchart"]);
    let (_repo, server, cookie) = serve(
        &[("docs/plain.md", PLAIN), ("docs/drawn.md", &drawn)],
        &[("HEX_TEST_FRAME_SET", none.as_os_str())],
    );
    for record in ["docs/drawn.md", "docs/plain.md"] {
        let html = page(&server, &cookie, record);
        assert!(!html.contains("hex-frame"), "{record}: {html}");
    }
}

/// The bytes the server sends for `record` when the client offers `zstd`, and the
/// decoded page.
fn served(server: &Server, cookie: &str, record: &str) -> (usize, String) {
    let url = format!("{}/r/{record}", server.base_url());
    let (encoding, body) = block_on(async {
        let response = http_client()
            .get(url)
            .header(reqwest::header::COOKIE, cookie)
            .header(reqwest::header::ACCEPT, "text/html")
            .header(reqwest::header::ACCEPT_ENCODING, "zstd")
            .send()
            .await
            .unwrap_or_else(|e| panic!("GET {record}: {e}"));
        assert_eq!(response.status().as_u16(), 200, "{record}");
        let encoding = response
            .headers()
            .get(reqwest::header::CONTENT_ENCODING)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        let body = response.bytes().await.unwrap_or_else(|e| panic!("{e}"));
        (encoding, body.to_vec())
    });
    assert_eq!(encoding.as_deref(), Some("zstd"), "{record}");
    let html = zstd::decode_all(&body[..]).unwrap_or_else(|e| panic!("{e}"));
    (
        body.len(),
        String::from_utf8(html).unwrap_or_else(|e| panic!("{e}")),
    )
}

fn zstd3(bytes: &[u8]) -> usize {
    zstd::encode_all(bytes, 3)
        .unwrap_or_else(|e| panic!("{e}"))
        .len()
}

/// S-3542, C-3099c (meta ruling 2026-12-06): the page of ten diagrams, two of each
/// release 1 type, serves at most 1.25 x the zstd level-3 size of its Markdown plus
/// 2,048 B per `hex-diagram` block counted from the served page, and at most 100 KB.
#[test]
fn ten_diagram_page_is_within_c3099c() {
    let text = markdown(&TYPES);
    let (_repo, server, cookie) = serve(&[("docs/ten.md", &text)], &[]);
    let (bytes, html) = served(&server, &cookie, "docs/ten.md");
    let blocks = html.matches("<hex-diagram").count();
    let source = zstd3(text.as_bytes());
    eprintln!(
        "ten-diagram page: {bytes} B served, {} B html, markdown zstd-3 {source}, {blocks} blocks (absolute {} B)",
        html.len(),
        100 * 1024
    );
    assert_eq!(blocks, 10, "the fixture holds ten drawn blocks");
    assert!(
        bytes * 4 <= source * 5 + blocks * 2048 * 4,
        "{bytes} B served, markdown zstd-3 {source}, {blocks} blocks"
    );
    assert!(bytes <= 100 * 1024, "{bytes} B served, over 100 KB");
}

/// C-3099c: each release 1 type's block costs at most 2,048 B compressed. The figure
/// is the page's zstd-3 size less that of the page without its blocks, over the block
/// count; a type over the allowance is reported, not allowed for.
#[test]
fn each_type_costs_at_most_2048_bytes_a_block() {
    let mut over = Vec::new();
    for kind in TYPES {
        let text = markdown(&[kind]);
        let (_repo, server, cookie) = serve(&[("docs/one.md", &text)], &[]);
        let (_, html) = served(&server, &cookie, "docs/one.md");
        let (mut stripped, mut rest) = (String::new(), html.as_str());
        while let Some((head, tail)) = rest.split_once("<hex-diagram") {
            stripped.push_str(head);
            rest = tail
                .split_once("</hex-diagram>")
                .unwrap_or_else(|| panic!("{kind}: a block is not closed"))
                .1;
        }
        stripped.push_str(rest);
        let blocks = html.matches("<hex-diagram").count();
        assert_eq!(blocks, 2, "{kind}: two drawn blocks");
        let cost = zstd3(html.as_bytes())
            .saturating_sub(zstd3(stripped.as_bytes()))
            .checked_div(blocks)
            .unwrap_or_else(|| panic!("{kind}: no block"));
        eprintln!("{kind}: {cost} B a block compressed (allowance 2048)");
        if cost > 2048 {
            over.push(format!("{kind} {cost} B"));
        }
    }
    assert!(over.is_empty(), "over 2,048 B a block: {over:?}");
}
