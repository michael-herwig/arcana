//! `http` and `hook`: the loopback hook endpoint and the C-3043 client shape.
//!
//! The shared secret is `HEX_PROBE_HOOK_SECRET`, or `probe` when unset.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant};

const HEADER: &str = "x-hex-hook";
const PATH: &str = "/hook/v1/event";
const MAX_BODY: usize = 1 << 20;
const CONNECT_TIMEOUT: Duration = Duration::from_millis(300);
const TOTAL_TIMEOUT: Duration = Duration::from_secs(1);

fn secret() -> String {
    std::env::var("HEX_PROBE_HOOK_SECRET").unwrap_or_else(|_| "probe".to_owned())
}

/// Binds an ephemeral loopback port and publishes it to `port_file` by rename,
/// so a reader never sees a half-written number.
fn bind(port_file: &Path) -> std::io::Result<TcpListener> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let staged = port_file.with_extension("tmp");
    fs::write(&staged, listener.local_addr()?.port().to_string())?;
    fs::rename(&staged, port_file)?;
    Ok(listener)
}

/// Answers `limit` connections, or forever when `None`.
fn serve(listener: &TcpListener, secret: &str, limit: Option<usize>) {
    for (served, stream) in listener.incoming().enumerate() {
        match stream.and_then(|stream| handle(&stream, secret)) {
            Ok(()) => {}
            Err(error) => eprintln!("probe-server http: {error}"),
        }
        // Checked after the answer: a check before it would block on one accept too many.
        if limit.is_some_and(|max| served + 1 >= max) {
            return;
        }
    }
}

fn handle(stream: &TcpStream, secret: &str) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    let mut reader = BufReader::new(stream);
    let mut request_line = String::new();
    reader.read_line(&mut request_line)?;
    let mut parts = request_line.split_whitespace();
    let (method, path) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let mut length = 0_usize;
    let mut presented = None;
    loop {
        let mut line = String::new();
        reader.read_line(&mut line)?;
        let Some((name, value)) = line.trim_end().split_once(':') else {
            break;
        };
        match name.to_ascii_lowercase().as_str() {
            "content-length" => length = value.trim().parse().unwrap_or(0),
            HEADER => presented = Some(value.trim().to_owned()),
            _ => {}
        }
    }
    let mut body = Vec::new();
    reader
        .take(length.min(MAX_BODY) as u64)
        .read_to_end(&mut body)?;
    let (status, answer) = if path != PATH {
        ("404 Not Found", r#"{"error":"not found"}"#)
    } else if method != "POST" {
        ("405 Method Not Allowed", r#"{"error":"method"}"#)
    } else if presented.as_deref() != Some(secret) {
        ("401 Unauthorized", r#"{"error":"hook secret"}"#)
    } else {
        ("200 OK", "{}")
    };
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
        answer.len()
    );
    let mut writer = stream;
    writer.write_all(response.as_bytes())
}

/// `POST /hook/v1/event` with the secret header; the answer body of a 200.
fn post(addr: SocketAddr, secret: &str, body: &[u8]) -> std::io::Result<String> {
    let timed_out = || std::io::Error::new(std::io::ErrorKind::TimedOut, "hook deadline");
    let deadline = Instant::now() + TOTAL_TIMEOUT;
    let mut stream = TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT)?;
    let request = format!(
        "POST {PATH} HTTP/1.1\r\nHost: {addr}\r\nX-Hex-Hook: {secret}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let remaining = |deadline: Instant| {
        deadline
            .checked_duration_since(Instant::now())
            .filter(|left| !left.is_zero())
            .ok_or_else(timed_out)
    };
    stream.set_write_timeout(Some(remaining(deadline)?))?;
    stream.write_all(request.as_bytes())?;
    stream.write_all(body)?;
    let mut raw = Vec::new();
    let mut chunk = [0_u8; 4096];
    loop {
        stream.set_read_timeout(Some(remaining(deadline)?))?;
        match stream.read(&mut chunk)? {
            0 => break,
            n => raw.extend_from_slice(chunk.get(..n).unwrap_or_default()),
        }
    }
    let text = String::from_utf8_lossy(&raw);
    let (head, answer) = text.split_once("\r\n\r\n").ok_or_else(timed_out)?;
    if head
        .lines()
        .next()
        .is_some_and(|status| status.contains(" 200"))
    {
        Ok(answer.to_owned())
    } else {
        Err(std::io::Error::other("hook answered with a failure status"))
    }
}

/// Reads the hook payload from `input`, posts it to the endpoint named in
/// `port_file`, and prints the answer to `out`. Any failure prints nothing.
fn hook(mut input: impl Read, port_file: &Path, secret: &str, out: &mut impl Write) {
    let mut payload = Vec::new();
    let answer = input
        .read_to_end(&mut payload)
        .and_then(|_| fs::read_to_string(port_file))
        .and_then(|text| {
            text.trim()
                .parse::<u16>()
                .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))
        })
        .and_then(|port| {
            post(
                SocketAddr::from((Ipv4Addr::LOCALHOST, port)),
                secret,
                &payload,
            )
        });
    if let Ok(answer) = answer {
        // A closed stdout is the client's concern; the exit stays 0.
        if out.write_all(answer.as_bytes()).is_ok() {
            drop(out.flush());
        }
    }
}

pub(crate) fn run_server(args: &[String]) -> ExitCode {
    let Some(port_file) = super::flag(args, "--port-file") else {
        return super::usage(
            "http needs --port-file <file>",
            "run `probe-server http --port-file <file>`",
        );
    };
    match bind(Path::new(port_file)) {
        Ok(listener) => {
            serve(&listener, &secret(), None);
            ExitCode::SUCCESS
        }
        Err(error) => super::usage(
            &format!("cannot bind: {error}"),
            "use a writable --port-file",
        ),
    }
}

/// Exit 0 whatever happens: the C-3043 hook never blocks the client.
pub(crate) fn run_hook(args: &[String]) -> ExitCode {
    let Some(port_file) = super::flag(args, "--port-file") else {
        return super::usage(
            "hook needs --port-file <file>",
            "run `probe-server hook --port-file <file>`",
        );
    };
    hook(
        std::io::stdin().lock(),
        Path::new(port_file),
        &secret(),
        &mut std::io::stdout(),
    );
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A running endpoint answering `limit` requests; the port file is in `dir`.
    fn endpoint(dir: &Path, limit: usize) -> (std::thread::JoinHandle<()>, std::path::PathBuf) {
        let port_file = dir.join("port");
        let listener = bind(&port_file).unwrap();
        let handle = std::thread::spawn(move || serve(&listener, "s3", Some(limit)));
        (handle, port_file)
    }

    fn run_hook_over_pipe(port_file: &Path, secret: &str, payload: &str) -> String {
        let (reader, mut writer) = std::io::pipe().unwrap();
        writer.write_all(payload.as_bytes()).unwrap();
        drop(writer);
        let mut out = Vec::new();
        hook(reader, port_file, secret, &mut out);
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn hook_posts_the_payload_and_prints_the_answer() {
        let dir = tempfile::tempdir().unwrap();
        let (server, port_file) = endpoint(dir.path(), 1);
        assert_eq!(run_hook_over_pipe(&port_file, "s3", r#"{"x":1}"#), "{}");
        server.join().unwrap();
    }

    #[test]
    fn a_wrong_secret_or_path_prints_nothing_and_never_fails() {
        let dir = tempfile::tempdir().unwrap();
        let (server, port_file) = endpoint(dir.path(), 2);
        assert_eq!(run_hook_over_pipe(&port_file, "wrong", "{}"), "");
        let port: u16 = fs::read_to_string(&port_file).unwrap().parse().unwrap();
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        stream
            .write_all(b"POST /elsewhere HTTP/1.1\r\nX-Hex-Hook: s3\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .unwrap();
        let mut reply = String::new();
        stream.read_to_string(&mut reply).unwrap();
        assert!(reply.starts_with("HTTP/1.1 404"), "{reply}");
        server.join().unwrap();
    }

    #[test]
    fn a_missing_or_dead_endpoint_prints_nothing() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(run_hook_over_pipe(&dir.path().join("none"), "s3", "{}"), "");
        // Bind and drop to learn a port nothing listens on.
        let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let port_file = dir.path().join("port");
        fs::write(&port_file, port.to_string()).unwrap();
        assert_eq!(run_hook_over_pipe(&port_file, "s3", "{}"), "");
    }
}
