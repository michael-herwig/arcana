//! One loopback `POST /hook/v1/ingest` under a total deadline.

use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::{Duration, Instant};

use serde_json::{Map, Value};

/// Connect timeout; a closed loopback port fails at once anyway.
const CONNECT: Duration = Duration::from_millis(300);
/// Total time for connect, send and receive.
pub(super) const TOTAL: Duration = Duration::from_secs(1);
/// Largest answer read; a bigger one is a failure.
const MAX_REPLY: usize = 1 << 20;

fn failed(reason: &str) -> io::Error {
    io::Error::other(reason.to_owned())
}

fn left(deadline: Instant) -> io::Result<Duration> {
    deadline
        .checked_duration_since(Instant::now())
        .filter(|rest| !rest.is_zero())
        .ok_or_else(|| io::Error::new(io::ErrorKind::TimedOut, "hook deadline passed"))
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// The header block and the declared body length once the headers are in.
fn head(buf: &[u8]) -> Option<(usize, Option<usize>)> {
    let end = find(buf, b"\r\n\r\n")? + 4;
    let text = String::from_utf8_lossy(buf.get(..end)?).to_ascii_lowercase();
    let length = text.lines().find_map(|line| {
        line.strip_prefix("content-length:")
            .and_then(|value| value.trim().parse().ok())
    });
    Some((end, length))
}

/// Posts `body` to the server at `port` with the hook secret.
///
/// Returns the answer's JSON object (`None` for an empty body or an empty
/// object), or an error for a transport failure, a non-2xx status or an answer
/// that is not a JSON object.
pub(super) fn post(
    port: u16,
    secret: &str,
    body: &[u8],
    total: Duration,
) -> io::Result<Option<Map<String, Value>>> {
    let deadline = Instant::now() + total;
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream = TcpStream::connect_timeout(&addr, CONNECT.min(left(deadline)?))?;
    let request = format!(
        "POST /hook/v1/ingest HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-Hex-Hook: {secret}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.set_write_timeout(Some(left(deadline)?))?;
    stream.write_all(request.as_bytes())?;
    stream.write_all(body)?;
    let mut buf = Vec::new();
    let mut chunk = [0_u8; 4096];
    loop {
        stream.set_read_timeout(Some(left(deadline)?))?;
        let read = stream.read(&mut chunk)?;
        if read == 0 {
            break;
        }
        buf.extend_from_slice(chunk.get(..read).unwrap_or_default());
        if buf.len() > MAX_REPLY {
            return Err(failed("reply too large"));
        }
        if matches!(head(&buf), Some((end, Some(length))) if buf.len() >= end + length) {
            break;
        }
    }
    parse(&buf)
}

fn parse(buf: &[u8]) -> io::Result<Option<Map<String, Value>>> {
    let (end, length) = head(buf).ok_or_else(|| failed("no complete reply"))?;
    let status = String::from_utf8_lossy(buf.get(..end).unwrap_or_default())
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or_else(|| failed("no status line"))?;
    if !(200..300).contains(&status) {
        return Err(failed("server refused the call"));
    }
    let rest = buf.get(end..).unwrap_or_default();
    // A chunked reply has no length and is not decoded: it fails the parse below, and the server never sends one.
    let payload = length.map_or(rest, |length| rest.get(..length).unwrap_or(rest));
    if payload.iter().all(u8::is_ascii_whitespace) {
        return Ok(None);
    }
    match serde_json::from_slice::<Value>(payload) {
        Ok(Value::Object(map)) if map.is_empty() => Ok(None),
        Ok(Value::Object(map)) => Ok(Some(map)),
        _ => Err(failed("reply is not a JSON object")),
    }
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn parse_takes_an_object_and_rejects_the_rest() {
        let ok = b"HTTP/1.1 200 OK\r\nContent-Length: 7\r\n\r\n{\"a\":1}";
        assert!(matches!(parse(ok), Ok(Some(map)) if map.len() == 1));
        let empty = b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n";
        assert!(matches!(parse(empty), Ok(None)));
        let array = b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\n[1]";
        assert!(parse(array).is_err());
        let denied = b"HTTP/1.1 401 X\r\nContent-Length: 2\r\n\r\n{}";
        assert!(parse(denied).is_err());
    }
}
