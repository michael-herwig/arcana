//! The engine frame's files as built: zstd -19 bytes, embedded as they are.
//!
//! These are plain `include_bytes!` constants, not a `rust-embed` struct: the
//! crate's `rust-embed` `compression` feature would compress them a second time.
//! Decoding and hashing belong to the server.

/// `frame/dist/frame.html`, zstd.
pub const FRAME_HTML_ZST: &[u8] = include_bytes!("../frame/dist/frame.html.zst");

/// `frame/dist/mermaid.js`, zstd.
pub const MERMAID_JS_ZST: &[u8] = include_bytes!("../frame/dist/mermaid.js.zst");

/// `frame/dist/boot.js`, zstd.
pub const BOOT_JS_ZST: &[u8] = include_bytes!("../frame/dist/boot.js.zst");
