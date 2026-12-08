//! The frame set as served: the three `/d/<h>/` files fetched from an
//! in-process console sum to at most 900 KB in each encoding a browser
//! offers (C-3099b, C-3578 item 4). The browser half is `diagram-budget.spec.ts`.
//!
//! Contracts: C-3099b, C-3578.

use hex::console::diagram::frame;

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod console_common;

use console_common::{Server, TempRepo, block_on, http_client};

const FILES: [&str; 3] = ["frame.html", "mermaid.js", "boot.js"];
const FRAME_MAX: usize = 921_600;

/// Bytes on the wire for `file` when the client offers `encoding`, and the coding the reply names.
fn served(server: &Server, hash: &str, file: &str, encoding: &str) -> (usize, String) {
    let url = format!("{}/d/{hash}/{file}", server.base_url());
    block_on(async {
        let response = http_client()
            .get(&url)
            .header("accept-encoding", encoding)
            .send()
            .await
            .unwrap_or_else(|error| panic!("GET {url}: {error}"));
        assert_eq!(response.status().as_u16(), 200, "{url}");
        let coding = response
            .headers()
            .get("content-encoding")
            .and_then(|value| value.to_str().ok())
            .unwrap_or("")
            .to_owned();
        let body = response
            .bytes()
            .await
            .unwrap_or_else(|error| panic!("GET {url}: {error}"));
        (body.len(), coding)
    })
}

/// C-3578 item 4: zstd (the stored bytes) and the gzip transcode each fit as served.
#[test]
fn frame_set_served_fits_c3099b() {
    let repo = TempRepo::new();
    let server = Server::start(&repo, &[]).unwrap_or_else(|error| panic!("{error}"));
    let hash = frame::frame_hash().unwrap_or_else(|| panic!("a frame is embedded"));
    for (offer, expected) in [("zstd", "zstd"), ("gzip, deflate", "gzip")] {
        let mut total = 0;
        for file in FILES {
            let (bytes, coding) = served(&server, &hash, file, offer);
            assert_eq!(coding, expected, "{file} offered {offer}");
            total += bytes;
        }
        eprintln!("served frame set, {expected}: {total} of {FRAME_MAX} B");
        assert!(
            total <= FRAME_MAX,
            "the frame set served as {expected} is {total} B, budget {FRAME_MAX}"
        );
    }
}
