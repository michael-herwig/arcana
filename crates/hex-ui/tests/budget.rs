//! The static page weight: zstd-compressed embedded sizes by type, against the
//! console's page-weight budget.

use hex_ui::{Assets, Gallery};

const KB: usize = 1024;
// Owner override 2026-12-08, per-page JS: a plain page loads `hex.js` (at most 64 KiB); a diagram
// page also loads `hex-diagram.js`, which adds at most 8 KiB (64 + 8 = 72 KiB).
const JS_MAX: usize = 64 * KB;
const DIAGRAM_PAGE_JS_MAX: usize = JS_MAX + 8 * KB;
const GATE_JS_MAX: usize = 8 * KB;
const CSS_MAX: usize = 20 * KB;
// The block's page stylesheet is its own asset, summed apart from `hex.css` (C-3099a).
const DIAGRAM_CSS: &str = "hex-diagram.css";
const DIAGRAM_CSS_MAX: usize = 6144;
const DIAGRAM_JS: &str = "hex-diagram.js";
const ICONS_MAX: usize = 8 * KB;
const TOTAL_MAX: usize = 100 * KB;

// A modest level: a server compressing on the fly rarely does better, so the
// measure errs on the large side.
const ZSTD_LEVEL: i32 = 3;

#[derive(Default)]
struct Sizes {
    js: usize,
    diagram_js: usize,
    gate_js: usize,
    css: usize,
    diagram_css: usize,
    icons: usize,
}

/// The JS limit counts the scripts one page loads: `hex.js` on a plain page, `hex.js` and
/// `hex-diagram.js` on a diagram page. The gate pages load only their own `gate-*.js`, which
/// have a ceiling of their own.
#[test]
fn compressed_assets_fit_the_page_weight_budget() {
    let mut sizes = Sizes::default();
    for name in Assets::iter() {
        let file = Assets::get(&name).expect("an iterated asset exists");
        let compressed = zstd::bulk::compress(&file.data, ZSTD_LEVEL).expect("zstd compresses");
        match name.rsplit_once('.').map(|(_, ext)| ext) {
            Some("js") if name.starts_with("gate-") => sizes.gate_js += compressed.len(),
            Some("js") if name == DIAGRAM_JS => sizes.diagram_js += compressed.len(),
            Some("js") => sizes.js += compressed.len(),
            Some("css") if name == DIAGRAM_CSS => sizes.diagram_css += compressed.len(),
            Some("css") => sizes.css += compressed.len(),
            Some("svg") => sizes.icons += compressed.len(),
            other => panic!("embedded asset {name} has unbudgeted type {other:?}"),
        }
    }
    let diagram_page_js = sizes.js + sizes.diagram_js;
    let total =
        sizes.js + sizes.diagram_js + sizes.gate_js + sizes.css + sizes.diagram_css + sizes.icons;
    eprintln!(
        "zstd bytes: plain page js {} of {JS_MAX}, diagram page js {diagram_page_js} of {DIAGRAM_PAGE_JS_MAX}, gate js {} of {GATE_JS_MAX}, css {} of {CSS_MAX}, diagram css {} of {DIAGRAM_CSS_MAX}, icons {} of {ICONS_MAX}, total {total} of {TOTAL_MAX}",
        sizes.js, sizes.gate_js, sizes.css, sizes.diagram_css, sizes.icons
    );
    assert!(
        sizes.js > 0 && sizes.css > 0 && sizes.icons > 0,
        "an asset type is empty"
    );
    assert!(
        sizes.js <= JS_MAX,
        "plain page javascript (hex.js) is {} bytes, budget {JS_MAX}",
        sizes.js
    );
    assert!(
        diagram_page_js <= DIAGRAM_PAGE_JS_MAX,
        "diagram page javascript (hex.js and {DIAGRAM_JS}) is {diagram_page_js} bytes, budget {DIAGRAM_PAGE_JS_MAX}"
    );
    assert!(
        sizes.gate_js <= GATE_JS_MAX,
        "gate page javascript (gate-*.js) is {} bytes, budget {GATE_JS_MAX}",
        sizes.gate_js
    );
    assert!(
        sizes.css <= CSS_MAX,
        "css is {} bytes, budget {CSS_MAX}",
        sizes.css
    );
    assert!(
        sizes.icons <= ICONS_MAX,
        "icons are {} bytes, budget {ICONS_MAX}",
        sizes.icons
    );
    assert!(
        total <= TOTAL_MAX,
        "static total is {total} bytes, budget {TOTAL_MAX}"
    );
}

fn asset_text(name: &str) -> String {
    let file = Assets::get(name).unwrap_or_else(|| panic!("asset {name} is not built"));
    String::from_utf8(file.data.into_owned()).unwrap_or_else(|e| panic!("{name} is not UTF-8: {e}"))
}

/// C-3099a: the block's page stylesheet is built apart, within its own budget,
/// and `hex.css` carries none of it.
#[test]
fn hex_diagram_css_apart() {
    let diagram = Assets::get(DIAGRAM_CSS)
        .unwrap_or_else(|| panic!("assets/{DIAGRAM_CSS} is not built (npm run build)"));
    let size = zstd::bulk::compress(&diagram.data, ZSTD_LEVEL)
        .unwrap_or_else(|e| panic!("zstd: {e}"))
        .len();
    let hex = zstd::bulk::compress(asset_text("hex.css").as_bytes(), ZSTD_LEVEL)
        .unwrap_or_else(|e| panic!("zstd: {e}"))
        .len();
    eprintln!("zstd bytes: hex-diagram.css {size} of {DIAGRAM_CSS_MAX}, hex.css {hex}");
    assert!(
        size > 0 && size <= DIAGRAM_CSS_MAX,
        "hex-diagram.css is {size} bytes, budget {DIAGRAM_CSS_MAX}"
    );
    assert!(
        !asset_text("hex.css").contains("hex-diagram"),
        "hex.css still holds a hex-diagram selector"
    );
}

/// C-3555, C-004: the stylesheet source names no colour literal and no rule for
/// the old label list or an SVG inside the block (the drawing is an image).
#[test]
fn hex_diagram_css_tokens_only() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/css/hex-diagram.css");
    let source = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let mut css = String::new();
    let mut rest = source.as_str();
    while let Some((before, after)) = rest.split_once("/*") {
        css.push_str(before);
        rest = after.split_once("*/").map_or("", |(_, tail)| tail);
    }
    css.push_str(rest);
    for function in [
        "rgb(", "rgba(", "hsl(", "hsla(", "hwb(", "lab(", "lch(", "oklab(", "oklch(", "color(",
    ] {
        assert!(
            !css.contains(function),
            "colour function {function} in hex-diagram.css"
        );
    }
    for (at, _) in css.match_indices('#') {
        let tail = css.get(at + 1..).unwrap_or_default();
        let digits = tail.chars().take_while(char::is_ascii_hexdigit).count();
        assert!(
            !(3..=8).contains(&digits),
            "hex colour literal at byte {at}"
        );
    }
    for old in ["labels", "svg"] {
        assert!(!css.contains(old), "hex-diagram.css still names {old}");
    }
}

/// C-3556, S-3542: nothing a plain page loads names the block's stylesheet or module. The
/// shell's own conditional link is asserted over served pages in the `hex` crate's
/// `console_t11_page`; here the static pieces every page shares stay clean.
#[test]
fn plain_page_has_no_diagram_css() {
    let shell =
        Gallery::get("shell.html").unwrap_or_else(|| panic!("gallery/shell.html is not embedded"));
    let shell = String::from_utf8_lossy(&shell.data);
    assert!(
        !shell.contains(DIAGRAM_CSS),
        "the shared frame links {DIAGRAM_CSS}"
    );
    assert!(
        !asset_text("hex.css").contains(DIAGRAM_CSS),
        "hex.css imports {DIAGRAM_CSS}"
    );
    assert!(
        !shell.contains(DIAGRAM_JS),
        "the shared frame loads {DIAGRAM_JS}"
    );
    assert!(
        !asset_text("hex.css").contains(DIAGRAM_JS),
        "hex.css names {DIAGRAM_JS}"
    );
}

const LOADER_SHARE_MAX: usize = 2048;

/// The minified `web/index.ts` bundle, with the `hex-diagram-load.ts` import and its
/// call dropped when `without_loader` is set.
fn bundle(without_loader: bool) -> Vec<u8> {
    use std::io::Write as _;
    use std::process::{Command, Stdio};

    let root = env!("CARGO_MANIFEST_DIR");
    let source = std::fs::read_to_string(format!("{root}/web/index.ts"))
        .unwrap_or_else(|e| panic!("web/index.ts: {e}"));
    let source = if without_loader {
        let kept: Vec<&str> = source
            .lines()
            .filter(|line| !line.contains("loadDiagram"))
            .collect();
        assert_eq!(
            kept.len() + 2,
            source.lines().count(),
            "the import and the call"
        );
        kept.join("\n")
    } else {
        source
    };
    let mut child = Command::new(format!("{root}/node_modules/.bin/esbuild"))
        .args([
            "--bundle",
            "--format=esm",
            "--target=es2022",
            "--minify",
            "--legal-comments=none",
            "--loader=ts",
        ])
        .current_dir(format!("{root}/web"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| panic!("esbuild does not start (npm ci in crates/hex-ui): {e}"));
    child
        .stdin
        .take()
        .unwrap_or_else(|| panic!("no stdin"))
        .write_all(source.as_bytes())
        .unwrap_or_else(|e| panic!("esbuild stdin: {e}"));
    let out = child
        .wait_with_output()
        .unwrap_or_else(|e| panic!("esbuild: {e}"));
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}

fn zstd_len(bytes: &[u8]) -> usize {
    zstd::bulk::compress(bytes, ZSTD_LEVEL)
        .unwrap_or_else(|e| panic!("zstd: {e}"))
        .len()
}

fn esbuild_installed() -> bool {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("node_modules/.bin/esbuild")
        .exists()
}

/// C-3571 as amended, S-3542: the diagram loader's share of `hex.js` is the bundle
/// with `hex-diagram-load.ts` less the bundle built without it, at most 2,048 B zstd-3.
#[test]
fn diagram_loader_share_of_hex_js() {
    if !esbuild_installed() {
        eprintln!(
            "skipped diagram_loader_share_of_hex_js: node_modules/.bin/esbuild is not installed"
        );
        return;
    }
    let (with, without) = (zstd_len(&bundle(false)), zstd_len(&bundle(true)));
    let share = with.saturating_sub(without);
    eprintln!(
        "zstd bytes: hex.js {with}, without the loader {without}, loader share {share} of {LOADER_SHARE_MAX}"
    );
    assert!(
        with > without,
        "hex-diagram-load.ts adds nothing to the bundle"
    );
    assert!(
        share <= LOADER_SHARE_MAX,
        "the diagram loader share of hex.js is {share} bytes, budget {LOADER_SHARE_MAX}"
    );
}

/// Meta ruling 2026-12-06, envelope: the loader share of `hex.js` is at most 2,048 B and
/// with the module at most 6,144 B zstd-3; with `hex.js` the scripts of a diagram page
/// total at most 73,728 B (owner override 2026-12-08, per-page JS). Skipped while the module is not built or esbuild is missing.
#[test]
fn diagram_module_and_scripts_fit() {
    const ENVELOPE_MAX: usize = 6144;
    const SCRIPTS_MAX: usize = DIAGRAM_PAGE_JS_MAX;
    let Some(module) = Assets::get(DIAGRAM_JS) else {
        eprintln!("skipped diagram_module_and_scripts_fit: assets/{DIAGRAM_JS} is not built");
        return;
    };
    if !esbuild_installed() {
        eprintln!(
            "skipped diagram_module_and_scripts_fit: node_modules/.bin/esbuild is not installed"
        );
        return;
    }
    let module = zstd_len(&module.data);
    let hex = zstd_len(asset_text("hex.js").as_bytes());
    let share = zstd_len(&bundle(false)).saturating_sub(zstd_len(&bundle(true)));
    eprintln!(
        "zstd bytes: loader share {share} of {LOADER_SHARE_MAX}, {DIAGRAM_JS} {module}, envelope {} of {ENVELOPE_MAX}, hex.js {hex}, scripts {} of {SCRIPTS_MAX}",
        share + module,
        hex + module
    );
    assert!(
        share <= LOADER_SHARE_MAX,
        "the loader share is {share} bytes, budget {LOADER_SHARE_MAX}"
    );
    assert!(
        share + module <= ENVELOPE_MAX,
        "loader share and {DIAGRAM_JS} are {} bytes together, budget {ENVELOPE_MAX} (meta ruling 2026-12-06, envelope)",
        share + module
    );
    assert!(
        hex + module <= SCRIPTS_MAX,
        "hex.js and {DIAGRAM_JS} are {} bytes together, budget {SCRIPTS_MAX} (meta ruling 2026-12-06, per-page JS)",
        hex + module
    );
}

/// C-3571: the module is built apart and carries no second copy of the core's key
/// registry: `hex.js` hands `bindKeys` and `announce` to its `define`. Skipped while
/// the module is not built.
#[test]
fn diagram_module_shares_the_core() {
    let Some(module) = Assets::get(DIAGRAM_JS) else {
        eprintln!("skipped diagram_module_shares_the_core: assets/{DIAGRAM_JS} is not built");
        return;
    };
    let text = String::from_utf8_lossy(&module.data);
    for own in ["is a character key", "is a sequence", "hex-status"] {
        assert!(
            !text.contains(own),
            "{DIAGRAM_JS} bundles core code ({own:?})"
        );
    }
    assert!(text.contains("export{"), "{DIAGRAM_JS} is not an ES module");
}

/// C-3099b: the frame set's three files, each zstd-3, total at most 900 KB. Skipped
/// while the frame is not built.
#[test]
fn frame_set_fits_c3099b() {
    const FRAME_MAX: usize = 921_600;
    let dist = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("frame/dist");
    if !dist.join("frame.html").exists() {
        eprintln!("skipped frame_set_fits_c3099b: frame/dist/frame.html is not built");
        return;
    }
    let total: usize = ["frame.html", "mermaid.js", "boot.js"]
        .iter()
        .map(|name| {
            let bytes = std::fs::read(dist.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
            zstd::bulk::compress(&bytes, ZSTD_LEVEL)
                .unwrap_or_else(|e| panic!("zstd: {e}"))
                .len()
        })
        .sum();
    eprintln!("zstd bytes: frame set {total} of {FRAME_MAX}");
    assert!(
        total <= FRAME_MAX,
        "the frame set is {total} bytes, budget {FRAME_MAX}"
    );
}
