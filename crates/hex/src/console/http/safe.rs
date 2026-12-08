//! Path safety for `/r/` and `/f/`: a request path becomes a regular file under
//! the worktree root or a refusal, before any byte of it is read.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::console::error::Error;
use crate::console::proto::limits;
use crate::git;

/// A `/f/` file over this many bytes is refused (policy).
pub(super) const FILE_MAX: u64 = 5 * 1024 * 1024;

/// What a request path may name.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    /// `/r/`: a Markdown record.
    Record,
    /// `/f/`: an image.
    Image,
}

/// A path that passed every check.
pub(super) struct Found {
    /// The file on disk.
    pub(super) path: PathBuf,
    /// The decoded path relative to the root, `/`-separated.
    pub(super) rel: String,
}

/// Decodes `%XX` once; `None` for a bad escape or bytes that are not UTF-8.
fn decode_once(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while let Some(&byte) = bytes.get(index) {
        if byte == b'%' {
            let pair = text.get(index + 1..index + 3)?;
            out.push(u8::from_str_radix(pair, 16).ok()?);
            index += 3;
        } else {
            out.push(byte);
            index += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn refused(why: &str) -> Error {
    Error::invalid_input(format!("the path is not allowed: {why}"))
}

/// One segment, decoded once. Each segment is decoded alone, so `%2F` can
/// never add a separator and `%2e%2e` is judged as the `..` it decodes to.
fn segment(raw: &str) -> Result<String, Error> {
    if raw.is_empty() {
        return Err(refused("an empty segment"));
    }
    if raw.contains('\\') {
        return Err(refused("a backslash"));
    }
    let text = decode_once(raw).ok_or_else(|| refused("a bad escape"))?;
    judge(text)
}

/// Judges one decoded segment.
fn judge(text: String) -> Result<String, Error> {
    if text.is_empty() {
        return Err(refused("an empty segment"));
    }
    if text == "." || text == ".." {
        return Err(refused("a dot segment"));
    }
    if text
        .chars()
        .any(|ch| ch.is_control() || "/\\:*?[".contains(ch))
    {
        return Err(refused("a separator, colon, glob or control character"));
    }
    if text
        .as_bytes()
        .windows(2)
        .any(|pair| matches!(pair, [b'~', digit] if digit.is_ascii_digit()))
    {
        return Err(refused("an 8.3 short name"));
    }
    // Windows drops a trailing dot or space, so `.git.` would open `.git`.
    if text.ends_with(['.', ' ']) {
        return Err(refused("a trailing dot or space"));
    }
    if text.eq_ignore_ascii_case(".git") {
        return Err(Error::policy("the path is under .git"));
    }
    Ok(text)
}

fn extension(name: &str) -> String {
    Path::new(name)
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

/// The content type of an image extension; `None` for anything else.
pub(super) fn image_type(name: &str) -> Option<&'static str> {
    match extension(name).as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "webp" => Some("image/webp"),
        "svg" => Some("image/svg+xml"),
        _ => None,
    }
}

/// Walks `parts` below `root` without following a link: every part must exist,
/// none may be a symlink, and the last must be a regular file. Nothing is
/// opened, so a FIFO cannot block the request.
fn walk(root: &Path, parts: &[String]) -> Result<PathBuf, Error> {
    let mut current = root.to_path_buf();
    for (index, part) in parts.iter().enumerate() {
        current.push(part);
        let meta = fs::symlink_metadata(&current).map_err(|_| Error::not_found("no such file"))?;
        let kind = meta.file_type();
        if kind.is_symlink() {
            return Err(Error::policy("the path goes through a symlink"));
        }
        if index + 1 < parts.len() {
            if !kind.is_dir() {
                return Err(Error::not_found("no such file"));
            }
        } else if !kind.is_file() {
            return Err(Error::policy("the path is not a regular file"));
        }
    }
    Ok(current)
}

/// Turns the request path `raw` (as sent, still percent-encoded) into a file
/// under `root`. Refusals: a malformed or traversing path or the wrong
/// extension (`invalid_input`), `.git`, a link, a non-regular file or a file
/// git ignores (`policy`), an absent file (`not_found`).
pub(super) fn resolve(root: &Path, raw: &str, kind: Kind) -> Result<Found, Error> {
    let parts = raw
        .split('/')
        .map(segment)
        .collect::<Result<Vec<_>, Error>>()?;
    resolve_parts(root, &parts, kind)
}

/// [`resolve`] for segments that are already decoded.
fn resolve_parts(root: &Path, parts: &[String], kind: Kind) -> Result<Found, Error> {
    let name = parts.last().map_or("", String::as_str);
    let fits = match kind {
        Kind::Record => extension(name) == "md",
        Kind::Image => image_type(name).is_some(),
    };
    if !fits {
        return Err(refused("the extension is not served here"));
    }
    let path = walk(root, parts)?;
    let rel = parts.join("/");
    match git::run(root, &["check-ignore", "-q", "--", &rel]).code {
        0 => return Err(Error::policy("git ignores this file")),
        1 => {}
        _ => {
            return Err(Error::unavailable(
                "git cannot say whether the file is ignored",
            ));
        }
    }
    Ok(Found { path, rel })
}

/// Opens `path` without following a link and checks the opened handle, so a
/// link swapped in after [`walk`] is refused and not read. A swapped parent
/// directory is not covered.
pub(crate) fn open_regular(path: &Path) -> Result<File, Error> {
    let unreadable = |_| Error::not_found("no such file");
    #[cfg(unix)]
    let file = {
        use rustix::fs::{Mode, OFlags};
        use rustix::io::Errno;
        // NONBLOCK: a FIFO swapped in after the walk must not hang the open.
        let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
        let fd = rustix::fs::open(path, flags, Mode::empty()).map_err(|errno| {
            if errno == Errno::LOOP {
                Error::policy("the path goes through a symlink")
            } else {
                Error::not_found("no such file")
            }
        })?;
        File::from(fd)
    };
    #[cfg(not(unix))]
    let file = {
        let file = File::open(path).map_err(unreadable)?;
        if fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink()) {
            return Err(Error::policy("the path goes through a symlink"));
        }
        file
    };
    if !file.metadata().map_err(unreadable)?.is_file() {
        return Err(Error::policy("the path is not a regular file"));
    }
    Ok(file)
}

/// The bytes of the `.md` record at the decoded, `/`-separated path `rel`
/// under `root`, under the same policy as `/r/`: no link, no `.git`, nothing
/// git ignores. At most one byte past the record limit is read, so a caller
/// refuses an oversized record by its length without holding all of it.
///
/// # Errors
/// As [`resolve`], plus `not_found` for an unreadable file.
pub(in crate::console) fn read_record(root: &Path, rel: &str) -> Result<Vec<u8>, Error> {
    let parts = rel
        .split('/')
        .map(|part| judge(part.to_owned()))
        .collect::<Result<Vec<_>, Error>>()?;
    let found = resolve_parts(root, &parts, Kind::Record)?;
    let mut bytes = Vec::new();
    open_regular(&found.path)?
        .take(limits::MAX_RECORD_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| Error::unavailable(format!("{rel} is unreadable: {error}")))?;
    Ok(bytes)
}

/// Reads an image under [`FILE_MAX`]; returns its bytes and content type.
pub(super) fn read_image(root: &Path, raw: &str) -> Result<(Vec<u8>, &'static str), Error> {
    let found = resolve(root, raw, Kind::Image)?;
    let content_type = image_type(&found.rel).ok_or_else(|| refused("not an image"))?;
    let unreadable = |_| Error::not_found("no such file");
    let file = open_regular(&found.path)?;
    let mut bytes = Vec::new();
    file.take(FILE_MAX + 1)
        .read_to_end(&mut bytes)
        .map_err(unreadable)?;
    if bytes.len() as u64 > FILE_MAX {
        return Err(Error::policy("the file is over 5 MiB"));
    }
    Ok((bytes, content_type))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn a_device_file_is_not_a_regular_file() {
        let refusal = walk(Path::new("/dev"), &["null".to_owned()]).unwrap_err();
        assert_eq!(refusal.class, crate::console::error::ErrorClass::Policy);
    }

    #[test]
    fn an_open_refuses_a_link_swapped_in_after_the_walk() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("secret.txt");
        fs::write(&target, "x").unwrap();
        let link = dir.path().join("pic.png");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let refusal = open_regular(&link).unwrap_err();
        assert_eq!(refusal.class, crate::console::error::ErrorClass::Policy);
        assert!(open_regular(&target).is_ok());
    }

    #[test]
    fn a_record_read_stops_one_byte_past_the_record_limit() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(git::run(dir.path(), &["init", "-q"]).code, 0);
        let limit = limits::MAX_RECORD_BYTES;
        fs::write(dir.path().join("big.md"), vec![b'x'; limit + 4096]).unwrap();
        assert_eq!(read_record(dir.path(), "big.md").unwrap().len(), limit + 1);
    }

    #[test]
    fn segments_decode_once_and_judge_the_result() {
        for bad in [
            "%2e%2e", "..", "a%2Fb", "a%5Cb", "a\\b", "a%00", "C:", "A~1", ".GIT", "", ".git.",
            ".git%20", "a.md.", "a.md%20",
        ] {
            assert!(segment(bad).is_err(), "{bad}");
        }
        assert_eq!(segment("%252e%252e").unwrap(), "%2e%2e");
        assert_eq!(segment("ok.md").unwrap(), "ok.md");
    }
}
