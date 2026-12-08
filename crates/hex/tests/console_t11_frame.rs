//! Contract tests of the engine frame's embed and identity: the zstd bytes
//! decode to the built files, the frame hash is the first 8 bytes of a SHA-256
//! over the plain files, and the test-set override exists
//! only under `test-seams`.
//!
//! The `/d/` route serves the three files to a client with no credential, in
//! the encoding it offers, with the headers of the frame route class.
//!
//! The size allowance and the shipped licence notice follow the embed.

use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use hex::console::diagram::frame::{self, FrameSet};
use reqwest::header::{HOST, HeaderMap};
use sha2::{Digest, Sha256};

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod console_common;

use console_common::{Server, TempRepo, block_on, http_client};

const FILES: [&str; 3] = ["frame.html", "mermaid.js", "boot.js"];

/// A running console, kept with its repository so both live as long as the test.
struct Served {
    _repo: TempRepo,
    server: Server,
}

fn serve(flags: &[&str]) -> Served {
    let repo = TempRepo::new();
    let server = Server::start(&repo, flags).unwrap_or_else(|error| panic!("{error}"));
    Served {
        _repo: repo,
        server,
    }
}

struct Got {
    status: u16,
    headers: HeaderMap,
    body: Vec<u8>,
}

impl Got {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).and_then(|value| value.to_str().ok())
    }

    /// The body with its `Content-Encoding` undone.
    fn decoded(&self) -> Vec<u8> {
        match self.header("content-encoding") {
            Some("zstd") => zstd::decode_all(&self.body[..]).unwrap_or_else(|e| panic!("{e}")),
            Some("gzip") => {
                let mut out = Vec::new();
                flate2::read::GzDecoder::new(&self.body[..])
                    .read_to_end(&mut out)
                    .unwrap_or_else(|e| panic!("{e}"));
                out
            }
            Some(other) => panic!("unexpected coding {other}"),
            None => self.body.clone(),
        }
    }
}

/// `GET target` with no cookie, the given `Accept-Encoding` and extra headers.
fn fetch(server: &Server, target: &str, encoding: Option<&str>, extra: &[(&str, &str)]) -> Got {
    let mut request = http_client().get(format!("{}{target}", server.base_url()));
    if let Some(encoding) = encoding {
        request = request.header("accept-encoding", encoding);
    }
    for (name, value) in extra {
        request = request.header(*name, *value);
    }
    block_on(async {
        let response = request
            .send()
            .await
            .unwrap_or_else(|error| panic!("GET {target}: {error}"));
        let status = response.status().as_u16();
        let headers = response.headers().clone();
        let body = response
            .bytes()
            .await
            .unwrap_or_else(|error| panic!("GET {target}: {error}"));
        Got {
            status,
            headers,
            body: body.to_vec(),
        }
    })
}

fn stored(file: &str) -> &'static [u8] {
    match file {
        "frame.html" => hex_ui::frame::FRAME_HTML_ZST,
        "mermaid.js" => hex_ui::frame::MERMAID_JS_ZST,
        _ => hex_ui::frame::BOOT_JS_ZST,
    }
}

fn current_hash() -> String {
    frame::frame_hash().unwrap_or_else(|| panic!("a frame is embedded"))
}

/// The SHA-256 the vendor record pins for the built `mermaid.js`.
fn pinned_mermaid_sha256() -> String {
    let record = Path::new(env!("CARGO_MANIFEST_DIR")).join("../hex-ui/frame/vendor/VENDOR.toml");
    let text = fs::read_to_string(&record).unwrap_or_else(|e| panic!("{}: {e}", record.display()));
    let table: toml::Table = text.parse().unwrap_or_else(|e| panic!("VENDOR.toml: {e}"));
    table
        .get("sha256")
        .and_then(toml::Value::as_str)
        .unwrap_or_else(|| panic!("VENDOR.toml pins a sha256"))
        .to_owned()
}

fn dist() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../hex-ui/frame/dist")
}

fn plain(file: &str) -> Vec<u8> {
    fs::read(dist().join(file)).unwrap_or_else(|error| panic!("{file}: {error}"))
}

fn hex_lower(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut out, byte| {
        let _ = write!(out, "{byte:02x}");
        out
    })
}

fn built() -> FrameSet {
    FrameSet {
        html: plain("frame.html"),
        mermaid: plain("mermaid.js"),
        boot: plain("boot.js"),
    }
}

/// The frame hash is the first 8 bytes of a SHA-256, as 16 hex digits.
#[test]
fn frame_hash_is_sixteen_hex_digits() {
    let hash = frame::frame_hash().expect("a frame is embedded");
    assert_eq!(hash.len(), 16);
    assert!(
        hash.bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
    );
}

/// The hash covers the plain files in the order `frame.html`,
/// `mermaid.js`, `boot.js`, and the same every call.
#[test]
fn frame_hash_is_stable_and_covers_the_plain_files() {
    let mut sha = Sha256::new();
    for file in ["frame.html", "mermaid.js", "boot.js"] {
        sha.update(plain(file));
    }
    let expected = hex_lower(&sha.finalize()[..8]);
    assert_eq!(frame::frame_hash(), Some(expected.clone()));
    assert_eq!(frame::frame_hash(), Some(expected.clone()));
    assert_eq!(built().hash(), Some(expected));
}

/// A changed byte in any one of the three files changes the hash.
#[test]
fn frame_hash_changes_with_any_plain_byte() {
    let base = built().hash().expect("hash");
    for which in 0..3 {
        let mut set = built();
        let file = match which {
            0 => &mut set.html,
            1 => &mut set.mermaid,
            _ => &mut set.boot,
        };
        file[0] ^= 1;
        assert_ne!(set.hash().expect("hash"), base, "file {which}");
    }
}

/// Each embedded `.zst` decodes to the plain file in `frame/dist/`.
#[test]
fn frame_zst_round_trip() {
    let set = FrameSet::embedded().expect("the embed decodes");
    assert!(set.html == plain("frame.html"), "frame.html");
    assert!(set.mermaid == plain("mermaid.js"), "mermaid.js");
    assert!(set.boot == plain("boot.js"), "boot.js");
}

/// With `test-seams` the served set takes `frame.html` and `boot.js`
/// from the override directory and keeps the shared `mermaid.js`; the hash
/// follows the served files.
#[cfg(feature = "test-seams")]
#[test]
fn frame_override_serves_its_plain_files() {
    let embedded = FrameSet::embedded().expect("the embed decodes");
    let mut names: Vec<_> = fs::read_dir(dist().join("test"))
        .expect("test boots")
        .map(|entry| entry.expect("entry").file_name())
        .collect();
    names.sort();
    assert!(names.len() > 1, "test boots: {names:?}");
    for name in names {
        let dir = dist().join("test").join(&name);
        let set = FrameSet::from_dir(&dir).expect("the override loads");
        assert!(set.html == fs::read(dir.join("frame.html")).expect("html"));
        assert!(set.boot == fs::read(dir.join("boot.js")).expect("boot"));
        assert!(set.mermaid == embedded.mermaid);
        assert_ne!(set.hash(), embedded.hash(), "{name:?}");
    }
}

/// A directory without the two files is an error, not an empty set.
#[cfg(feature = "test-seams")]
#[test]
fn frame_override_refuses_a_missing_directory() {
    assert!(FrameSet::from_dir(&dist().join("test/no-such-boot")).is_err());
}

/// The route serves the override's plain bytes under the override's hash,
/// whichever encoding is offered. Setting the variable in this process needs
/// `unsafe`, which the workspace forbids, so this re-runs the ignored child
/// below in this same binary with the variable set and requires that it ran.
#[cfg(feature = "test-seams")]
#[test]
fn frame_override_is_served_by_the_route() {
    let exe = std::env::current_exe().unwrap_or_else(|e| panic!("current_exe: {e}"));
    let output = std::process::Command::new(exe)
        .args(["--ignored", "--exact", "frame_override_route_child"])
        .env("HEX_TEST_FRAME_SET", dist().join("test/silent"))
        .output()
        .unwrap_or_else(|e| panic!("the child test does not start: {e}"));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "{stdout}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        stdout.contains("1 passed"),
        "the child test did not run: {stdout}"
    );
}

#[cfg(feature = "test-seams")]
#[test]
#[ignore = "runs only as the child of frame_override_is_served_by_the_route"]
fn frame_override_route_child() {
    let dir = PathBuf::from(std::env::var_os("HEX_TEST_FRAME_SET").expect("the variable is set"));
    let set = FrameSet::from_dir(&dir).expect("the override loads");
    let hash = set.hash().expect("hash");
    assert_eq!(frame::frame_hash(), Some(hash.clone()));
    let embedded = FrameSet::embedded().expect("the embed decodes");
    assert_ne!(embedded.hash(), Some(hash.clone()));
    let served = serve(&[]);
    for (file, plain) in [
        ("frame.html", &set.html),
        ("mermaid.js", &set.mermaid),
        ("boot.js", &set.boot),
    ] {
        for offer in [None, Some("zstd"), Some("gzip")] {
            let got = fetch(&served.server, &format!("/d/{hash}/{file}"), offer, &[]);
            assert_eq!(got.status, 200, "{file} {offer:?}");
            assert!(
                &got.decoded() == plain,
                "{file} {offer:?}: the override's bytes"
            );
        }
    }
    let zstd = fetch(
        &served.server,
        &format!("/d/{hash}/frame.html"),
        Some("zstd"),
        &[],
    );
    assert!(
        zstd.body != stored("frame.html"),
        "the override is not the embedded zstd"
    );
    let old = embedded.hash().expect("hash");
    let gone = fetch(&served.server, &format!("/d/{old}/frame.html"), None, &[]);
    assert_eq!(gone.status, 404, "the embedded hash no longer answers");
}

/// A build without `test-seams` carries no trace of the override: its
/// variable name is not in the binary.
#[cfg(not(feature = "test-seams"))]
#[test]
fn frame_override_is_absent_without_test_seams() {
    let binary = fs::read(env!("CARGO_BIN_EXE_hex")).expect("the hex binary");
    let needle = b"HEX_TEST_FRAME_SET";
    assert!(!binary.windows(needle.len()).any(|window| window == needle));
}

/// The encoding follows the offer; every encoding
/// decodes to the same bytes; every reply, a 404 included, varies.
#[test]
fn frame_encodings() {
    let served = serve(&[]);
    let hash = current_hash();
    // (offer, coding sent): `zstd`, `gzip, deflate`, none, a refused zstd, `*`.
    let offers: [(Option<&str>, Option<&str>); 6] = [
        (Some("zstd"), Some("zstd")),
        (Some("gzip, deflate"), Some("gzip")),
        (None, None),
        (Some("zstd;q=0, gzip"), Some("gzip")),
        (Some("*"), Some("zstd")),
        (Some("br, identity"), None),
    ];
    for file in FILES {
        let target = format!("/d/{hash}/{file}");
        for (offer, coding) in offers {
            let got = fetch(&served.server, &target, offer, &[]);
            assert_eq!(got.status, 200, "{file} {offer:?}");
            assert_eq!(got.header("content-encoding"), coding, "{file} {offer:?}");
            assert_eq!(got.header("vary"), Some("Accept-Encoding"), "{file}");
            assert!(got.decoded() == plain(file), "{file} {offer:?}");
            if coding == Some("zstd") {
                assert!(got.body == stored(file), "{file}: the stored bytes");
            }
        }
        // The transcode is made once and kept: the second answer is the same bytes.
        let first = fetch(&served.server, &target, Some("gzip"), &[]);
        let again = fetch(&served.server, &target, Some("gzip"), &[]);
        assert!(first.body == again.body, "{file}: the cached transcode");
    }
    let mermaid = fetch(
        &served.server,
        &format!("/d/{hash}/mermaid.js"),
        Some("gzip"),
        &[],
    );
    assert_eq!(
        hex_lower(&Sha256::digest(mermaid.decoded())[..]),
        pinned_mermaid_sha256()
    );
    let missing = fetch(
        &served.server,
        &format!("/d/{hash}/nope.js"),
        Some("zstd"),
        &[],
    );
    assert_eq!(missing.status, 404);
    assert_eq!(missing.header("vary"), Some("Accept-Encoding"));
    assert_eq!(missing.header("content-encoding"), None);
}

/// No credential, the exact headers per file, and
/// a 404 for everything else with no redirect and no query accepted.
#[test]
fn frame_route_and_headers() {
    let served = serve(&["--allowed-host", "fwd.example:8443"]);
    let (hash, port) = (current_hash(), served.server.port());
    let cache = "public, max-age=31536000, immutable";
    // The frame's requests carry no cookie, `Origin: null` and a cross-site fetch.
    let cross_site = [("sec-fetch-site", "cross-site"), ("origin", "null")];
    let html = fetch(
        &served.server,
        &format!("/d/{hash}/frame.html"),
        None,
        &cross_site,
    );
    assert_eq!(html.status, 200);
    let policy = format!(
        "default-src 'none'; script-src http://127.0.0.1:{port}/d/{hash}/ \
         http://localhost:{port}/d/{hash}/ http://fwd.example:8443/d/{hash}/; \
         style-src 'unsafe-inline'; img-src data:; font-src 'none'; connect-src 'none'; \
         base-uri 'none'; form-action 'none'; frame-ancestors http://127.0.0.1:{port} \
         http://localhost:{port} http://fwd.example:8443; sandbox allow-scripts"
    );
    assert_eq!(
        html.header("content-security-policy"),
        Some(policy.as_str())
    );
    assert_eq!(
        html.header("content-type"),
        Some("text/html; charset=utf-8")
    );
    assert_eq!(html.header("x-dns-prefetch-control"), Some("off"));
    assert_eq!(html.header("cache-control"), Some(cache));
    assert_eq!(html.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(
        html.header("cross-origin-resource-policy"),
        Some("same-origin")
    );
    for file in ["mermaid.js", "boot.js"] {
        let script = fetch(
            &served.server,
            &format!("/d/{hash}/{file}"),
            None,
            &cross_site,
        );
        assert_eq!(script.status, 200, "{file}");
        assert_eq!(
            script.header("content-type"),
            Some("text/javascript"),
            "{file}"
        );
        assert_eq!(script.header("cache-control"), Some(cache), "{file}");
        assert_eq!(
            script.header("cross-origin-resource-policy"),
            Some("cross-origin"),
            "{file}"
        );
        assert_eq!(
            script.header("x-content-type-options"),
            Some("nosniff"),
            "{file}"
        );
        assert!(
            script
                .headers
                .keys()
                .all(|name| !name.as_str().starts_with("access-control-allow")),
            "{file}: no CORS grant"
        );
    }
    let foreign = fetch(
        &served.server,
        &format!("/d/{hash}/boot.js"),
        None,
        &[(HOST.as_str(), "evil.example:80")],
    );
    assert_eq!(foreign.status, 403, "the Host check still applies");
}

/// A 404 for everything but the three files at the served
/// hash, with no redirect and no query accepted.
#[test]
fn frame_route_refuses_everything_else() {
    let served = serve(&[]);
    let hash = current_hash();
    let other_hash = "0".repeat(16);
    let wide = "0123456789abcdef".repeat(4);
    // The client resolves `.`, `..`, `%2e` and `%2e%2e` segments before sending, so
    // those are the raw-socket router tests'. Every reply under `/d/` varies; the
    // bare `/d` is not under it and carries no `Vary`.
    let refused = [
        (format!("/d/{other_hash}/frame.html"), true),
        (format!("/d/{}/frame.html", hash.to_uppercase()), true),
        (
            format!(
                "/d/{}/frame.html",
                hash.chars().take(15).collect::<String>()
            ),
            true,
        ),
        (format!("/d/{hash}0/frame.html"), true),
        (format!("/d/{hash}/other.js"), true),
        (format!("/d/{hash}/frame.html?x=1"), true),
        (format!("/d/{hash}/mermaid.js?"), true),
        (format!("/d/{wide}.html"), true),
        (format!("/d/{wide}/mermaid.js"), true),
        (format!("/d/{hash}"), true),
        (format!("/d/{hash}/"), true),
        (format!("/d/{hash}%2fframe.html"), true),
        ("/d//frame.html".to_owned(), true),
        (format!("/d/{hash}//frame.html"), true),
        (format!("/d/{hash}/frame.html/"), true),
        ("/d/".to_owned(), true),
        ("/d".to_owned(), false),
    ];
    for (target, varies) in refused {
        let got = fetch(&served.server, &target, None, &[]);
        assert_eq!(got.status, 404, "{target}");
        assert_eq!(got.header("location"), None, "{target}");
        assert_eq!(
            got.header("vary"),
            varies.then_some("Accept-Encoding"),
            "{target}"
        );
    }
}

fn repo_toml(relative: &str) -> toml::Table {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(relative);
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    text.parse()
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn size_field(table: &toml::Table, key: &str) -> u64 {
    table
        .get(key)
        .and_then(toml::Value::as_integer)
        .and_then(|value| u64::try_from(value).ok())
        .unwrap_or_else(|| panic!("size.toml carries an integer `{key}`"))
}

/// The frame embed's in-tree delta is recorded, its allowance is the delta
/// plus 10% (rounded up) and under the outer bound, and `max_bytes` is at
/// least the recorded base plus that allowance.
#[test]
fn size_allowance_t11() {
    let size = repo_toml("size.toml");
    let delta = size_field(&size, "t11_delta_bytes");
    let allowance = size_field(&size, "t11_allowance_bytes");
    assert!(delta > 0, "the delta is a measurement");
    assert_eq!(allowance, (delta * 11).div_ceil(10), "ceil(delta x 1.1)");
    // The bound is the measured delta plus 10%, under the 1,048,576 B outer bound.
    assert!(
        allowance <= 766_146,
        "allowance {allowance} B over 766,146 B"
    );
    // The reset to the measured size plus 5% on merge of the last pipelines only raises the bound.
    assert!(
        size_field(&size, "max_bytes") >= size_field(&size, "t11_base_max_bytes") + allowance,
        "max_bytes is at least the base plus the allowance"
    );
    // Since that reset the bound is the measured size plus 5% (rounded up), exactly.
    let measured = size_field(&size, "measured_bytes");
    assert_eq!(
        size_field(&size, "max_bytes"),
        measured + measured.div_ceil(20),
        "max_bytes is the measured size plus 5%"
    );
}

/// The vendored engine's licence notice ships in every release archive.
#[test]
fn frame_licenses_shipped() {
    const NOTICE: &str = "crates/hex-ui/frame/vendor/LICENSES.md";
    let dist = repo_toml("../../dist-workspace.toml");
    let include = dist
        .get("dist")
        .and_then(|table| table.get("include"))
        .and_then(toml::Value::as_array)
        .unwrap_or_else(|| panic!("dist-workspace.toml has `[dist] include`"));
    assert!(
        include.iter().any(|entry| entry.as_str() == Some(NOTICE)),
        "dist-workspace.toml `include` must list {NOTICE}"
    );
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(NOTICE);
    assert!(file.is_file(), "{} exists", file.display());
}
