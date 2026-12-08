//! The engine frame's files and identity: the three embedded zstd files
//! decoded, and the hash over their plain bytes that names the `/d/<h>/` path.

use std::io;
use std::sync::OnceLock;

use sha2::{Digest, Sha256};

/// The variable naming a directory of test boots; it exists only under `test-seams`.
#[cfg(feature = "test-seams")]
const OVERRIDE_ENV: &str = "HEX_TEST_FRAME_SET";

/// Whether a test boot directory replaces `frame.html` and `boot.js`.
#[cfg(feature = "test-seams")]
pub(crate) fn overridden() -> bool {
    std::env::var_os(OVERRIDE_ENV).is_some()
}

/// Whether a test boot directory replaces `frame.html` and `boot.js`: never, in this build.
#[cfg(not(feature = "test-seams"))]
pub(crate) const fn overridden() -> bool {
    false
}

static EMBEDDED: OnceLock<Option<String>> = OnceLock::new();

/// The three frame files as plain bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameSet {
    pub html: Vec<u8>,
    pub mermaid: Vec<u8>,
    pub boot: Vec<u8>,
}

impl FrameSet {
    /// The embedded set, decoded.
    ///
    /// # Errors
    ///
    /// Returns the decoder's error when an embedded file is not valid zstd.
    pub fn embedded() -> io::Result<Self> {
        Ok(Self {
            html: zstd::decode_all(hex_ui::frame::FRAME_HTML_ZST)?,
            mermaid: zstd::decode_all(hex_ui::frame::MERMAID_JS_ZST)?,
            boot: zstd::decode_all(hex_ui::frame::BOOT_JS_ZST)?,
        })
    }

    /// The set a test boot directory names: its plain `frame.html` and
    /// `boot.js`, with the embedded `mermaid.js` every boot shares.
    ///
    /// # Errors
    ///
    /// Returns the I/O error of a file the directory lacks.
    #[cfg(feature = "test-seams")]
    pub fn from_dir(dir: &std::path::Path) -> io::Result<Self> {
        Ok(Self {
            html: std::fs::read(dir.join("frame.html"))?,
            mermaid: zstd::decode_all(hex_ui::frame::MERMAID_JS_ZST)?,
            boot: std::fs::read(dir.join("boot.js"))?,
        })
    }

    /// The first 8 bytes of the SHA-256 over `frame.html`, `mermaid.js` and
    /// `boot.js` in that order, as 16 hex digits.
    #[must_use]
    pub fn hash(&self) -> Option<String> {
        let mut sha = Sha256::new();
        for file in [&self.html, &self.mermaid, &self.boot] {
            sha.update(file);
        }
        let digest = sha.finalize();
        let head = digest.first_chunk::<8>()?;
        Some(format!("{:016x}", u64::from_be_bytes(*head)))
    }
}

/// One served frame file as plain bytes, decoding only that file: the test
/// boot directory's under `test-seams`, else the embedded one. Decoding is CPU
/// work, so call it off the async threads.
///
/// # Errors
///
/// Returns the I/O error of a file that does not load or is not a frame file.
pub(crate) fn served_file(file: &str) -> io::Result<Vec<u8>> {
    let embedded = match file {
        "frame.html" => hex_ui::frame::FRAME_HTML_ZST,
        "mermaid.js" => hex_ui::frame::MERMAID_JS_ZST,
        "boot.js" => hex_ui::frame::BOOT_JS_ZST,
        _ => return Err(io::ErrorKind::NotFound.into()),
    };
    #[cfg(feature = "test-seams")]
    if file != "mermaid.js"
        && let Some(dir) = std::env::var_os(OVERRIDE_ENV)
    {
        return std::fs::read(std::path::Path::new(&dir).join(file));
    }
    zstd::decode_all(embedded)
}

/// The hash of the served set, or `None` when it does not load. The embedded
/// set is decoded once and only its hash is kept. The first call decodes
/// ~2.9 MB: call it off the async threads, or use `frame_hash_async`.
#[must_use]
pub fn frame_hash() -> Option<String> {
    #[cfg(feature = "test-seams")]
    if let Some(dir) = std::env::var_os(OVERRIDE_ENV) {
        return FrameSet::from_dir(std::path::Path::new(&dir)).ok()?.hash();
    }
    EMBEDDED
        .get_or_init(|| {
            let hash = FrameSet::embedded().ok().and_then(|set| set.hash());
            if hash.is_none() {
                tracing::warn!(
                    "the embedded frame files do not decode: every /d/ request is a 404"
                );
            }
            hash
        })
        .clone()
}

/// The embedded set's hash when it is already computed: `Some(None)` is a
/// set that did not decode, `None` is not yet known. Never blocks.
pub(crate) fn cached_hash() -> Option<&'static Option<String>> {
    EMBEDDED.get()
}

/// [`frame_hash`] for the request path: the warmed value is read, and a request
/// that beats the warm-up waits for it on a blocking thread, not a worker.
pub(crate) async fn frame_hash_async() -> Option<String> {
    if !overridden()
        && let Some(known) = cached_hash()
    {
        return known.clone();
    }
    // A failed task is a set that did not load: the caller answers as for a decode failure.
    tokio::task::spawn_blocking(frame_hash).await.ok().flatten()
}
