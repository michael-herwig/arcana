//! The diagram frame's built documents (C-3582, C-3578, C-3591): the token
//! block in `frame.html` is the generated copy of `css/tokens.css`, the
//! document has the shape the frame's CSP and boot need, and every plain
//! file in `frame/dist/` has a zstd copy that decodes to it.
//!
//! The files are build output of `crates/hex-ui/scripts/build-frame.mjs`;
//! `task web:drift:frame` checks they are current.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use regex::Regex;

fn hex_ui() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../hex-ui")
}

fn dist(name: &str) -> PathBuf {
    hex_ui().join("frame/dist").join(name)
}

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).unwrap_or_else(|error| panic!("{pattern}: {error}"))
}

fn read_text(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// Comments gone, whitespace collapsed and dropped around punctuation, so two
/// copies of one stylesheet compare equal whatever their indentation.
fn normalise_css(css: &str) -> String {
    let comments = re(r"(?s)/\*.*?\*/");
    let spaces = re(r"\s+");
    let around = re(r"\s*([{};:,])\s*");
    let css = comments.replace_all(css, "");
    let css = spaces.replace_all(&css, " ");
    around.replace_all(css.trim(), "$1").into_owned()
}

/// The rules inside tokens.css's single `@layer hex { ... }` wrapper.
fn token_rules(tokens: &str) -> String {
    let normal = normalise_css(tokens);
    let inner = normal
        .strip_prefix("@layer hex{")
        .and_then(|rest| rest.strip_suffix('}'))
        .unwrap_or_else(|| panic!("tokens.css is one @layer hex block"));
    inner.to_owned()
}

fn style_block(html: &str, id: &str) -> String {
    let pattern = format!(r#"(?s)<style id="{id}">(.*?)</style>"#);
    re(&pattern)
        .captures(html)
        .unwrap_or_else(|| panic!("frame.html has no <style id=\"{id}\">"))[1]
        .to_owned()
}

#[test]
fn frame_tokens_drift() {
    let html = read_text(&dist("frame.html"));
    let tokens = read_text(&hex_ui().join("css/tokens.css"));
    let in_frame = normalise_css(&style_block(&html, "tokens"));
    assert!(
        in_frame.contains(":root{") && in_frame.contains(r#":root[data-theme="dark"]{"#),
        "the token block holds the :root and data-theme rules: {in_frame}"
    );
    assert_eq!(
        in_frame,
        token_rules(&tokens),
        "frame.html's token block differs from css/tokens.css; run `task web:frame`"
    );
}

#[test]
fn frame_html_shape() {
    let html = read_text(&dist("frame.html"));

    // Two scripts, both by relative name (the document lives at /d/<h>/), no integrity (C-3578).
    let scripts = Regex::new(r"(?s)<script\b([^>]*)>(.*?)</script>").unwrap();
    let found: Vec<(String, String)> = scripts
        .captures_iter(&html)
        .map(|caps| (caps[1].to_owned(), caps[2].to_owned()))
        .collect();
    assert_eq!(found.len(), 2, "two script elements: {found:?}");
    let sources: Vec<&str> = found
        .iter()
        .map(|(attrs, _)| {
            let src = Regex::new(r#"\bsrc="([^"]*)""#).unwrap();
            src.captures(attrs)
                .unwrap_or_else(|| panic!("a script without src: {attrs}"))
                .get(1)
                .unwrap()
                .as_str()
        })
        .collect();
    assert_eq!(sources, ["mermaid.js", "boot.js"]);
    for (attrs, body) in &found {
        assert!(body.trim().is_empty(), "inline script text: {body}");
        assert!(!attrs.contains("type="), "a classic script: {attrs}");
    }
    assert!(
        !html.contains("integrity"),
        "no integrity attribute (C-3578)"
    );
    assert!(
        !html.contains("crossorigin"),
        "no crossorigin attribute (C-3578)"
    );

    // No record text: the body holds the two script elements and nothing else.
    let body = Regex::new(r"(?s)<body[^>]*>(.*?)</body>")
        .unwrap()
        .captures(&html)
        .expect("a body element")[1]
        .to_owned();
    let rest = scripts.replace_all(&body, "");
    assert!(
        rest.trim().is_empty(),
        "body holds more than scripts: {rest}"
    );

    // C-3585: no 1 to 2 px overflow.
    let frame = normalise_css(&style_block(&html, "frame"));
    assert!(
        frame.contains("html,body{margin:0;overflow:hidden"),
        "html, body carry margin 0 and overflow hidden: {frame}"
    );
}

/// The boots of `web/frame/test-boots/variants.ts`, served only to the test build.
const TEST_BOOTS: [&str; 9] = [
    "bad-image",
    "fails-render",
    "focus-steal",
    "hostile-drawn",
    "navigates",
    "no-guard",
    "silent",
    "twice",
    "wrong-counts",
];

fn dir_names(dir: &Path) -> BTreeSet<String> {
    fs::read_dir(dir)
        .unwrap_or_else(|error| panic!("{}: {error}", dir.display()))
        .map(|entry| {
            let entry = entry.unwrap_or_else(|error| panic!("{}: {error}", dir.display()));
            entry.file_name().to_string_lossy().into_owned()
        })
        .collect()
}

#[test]
fn test_boots_shape() {
    let root = dist("test");
    assert_eq!(
        dir_names(&root),
        TEST_BOOTS.iter().map(|name| (*name).to_owned()).collect(),
        "frame/dist/test/ holds one directory per test boot"
    );
    let frame = fs::read(dist("frame.html")).expect("frame/dist/frame.html");

    let mut boots: BTreeSet<Vec<u8>> = BTreeSet::new();
    for name in TEST_BOOTS {
        let dir = root.join(name);
        // Plain files only: no .zst, so the test build serves exactly what the page hashes.
        assert_eq!(
            dir_names(&dir),
            ["boot.js", "frame.html"].map(String::from).into(),
            "{name} holds frame.html and boot.js"
        );
        let html = fs::read(dir.join("frame.html")).unwrap();
        assert!(html == frame, "{name}/frame.html is the shipped frame.html");

        let boot = fs::read(dir.join("boot.js")).unwrap();
        let text = String::from_utf8(boot.clone())
            .unwrap_or_else(|error| panic!("{name}/boot.js: {error}"));
        assert!(
            text.starts_with("(()=>{"),
            "{name}/boot.js is one classic script: {}",
            text.chars().take(40).collect::<String>()
        );
        assert!(
            !text.contains("integrity"),
            "{name}/boot.js carries no integrity text"
        );
        assert!(
            boots.insert(boot),
            "{name}/boot.js equals another test boot"
        );
    }
}

#[test]
fn frame_zst_beside_plain() {
    for name in ["frame.html", "boot.js", "mermaid.js"] {
        let plain = fs::read(dist(name)).unwrap_or_else(|error| panic!("{name}: {error}"));
        let packed = fs::read(dist(&format!("{name}.zst")))
            .unwrap_or_else(|error| panic!("{name}.zst: {error}"));
        let decoded = zstd::decode_all(packed.as_slice())
            .unwrap_or_else(|error| panic!("{name}.zst does not decode: {error}"));
        assert!(
            decoded == plain,
            "{name}.zst decodes to different bytes than {name}"
        );
    }
}
