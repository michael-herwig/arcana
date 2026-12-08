//! The gallery server: `cargo run -p hex-ui --example gallery`.
//!
//! Serves the gallery page and its assets on a free local port so the
//! browser tests run before the console binary exists. It sets the headers
//! the console sets, the Trusted Types policy included, so a stray HTML sink
//! fails here first.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

use hex_ui::{Assets, asset_url, gallery_html};

const MAX_HEAD: usize = 16 * 1024;
const IO_TIMEOUT: Duration = Duration::from_secs(10);

struct Response {
    status: &'static str,
    content_type: &'static str,
    cache: &'static str,
    html: bool,
    body: Vec<u8>,
}

fn main() -> ExitCode {
    let listener = match TcpListener::bind("127.0.0.1:0") {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("hex console: cannot bind 127.0.0.1: {error}");
            return ExitCode::FAILURE;
        }
    };
    let port = match listener.local_addr() {
        Ok(addr) => addr.port(),
        Err(error) => {
            eprintln!("hex console: no local address: {error}");
            return ExitCode::FAILURE;
        }
    };
    eprintln!("hex console: listening on http://127.0.0.1:{port}/");

    for stream in listener.incoming() {
        match stream {
            // Detached on purpose: a connection thread holds nothing the
            // server needs back, and a panic in one must not stop the others.
            Ok(stream) => drop(thread::spawn(move || serve(stream, port))),
            Err(error) => eprintln!("hex console: accept failed: {error}"),
        }
    }
    ExitCode::SUCCESS
}

fn serve(mut stream: TcpStream, port: u16) {
    if stream.set_read_timeout(Some(IO_TIMEOUT)).is_err()
        || stream.set_write_timeout(Some(IO_TIMEOUT)).is_err()
    {
        return;
    }
    let Some(head) = read_head(&mut stream) else {
        return;
    };
    let response = route(&head);
    if let Err(error) = write_response(&mut stream, &response, port) {
        eprintln!("hex console: write failed: {error}");
    }
}

/// Reads up to the blank line that ends the request head.
fn read_head(stream: &mut TcpStream) -> Option<String> {
    let mut head = Vec::new();
    let mut chunk = [0_u8; 1024];
    while !head.windows(4).any(|window| window == b"\r\n\r\n") {
        if head.len() > MAX_HEAD {
            return None;
        }
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return None,
            Ok(read) => head.extend_from_slice(chunk.get(..read)?),
        }
    }
    String::from_utf8(head).ok()
}

fn route(head: &str) -> Response {
    let mut parts = head.lines().next().unwrap_or("").split(' ');
    let (Some(method), Some(target)) = (parts.next(), parts.next()) else {
        return text(
            "400 Bad Request",
            "invalid_input (not retryable): malformed request\n",
        );
    };
    if method != "GET" {
        return text(
            "405 Method Not Allowed",
            "invalid_input (not retryable): GET only\n",
        );
    }
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    if path == "/gallery" {
        return match gallery_html(query == "ws=1") {
            Ok(page) => Response {
                status: "200 OK",
                content_type: "text/html; charset=utf-8",
                cache: "no-store",
                html: true,
                body: page.into_bytes(),
            },
            Err(error) => text(
                "500 Internal Server Error",
                &format!("unavailable (retryable): {error}\n"),
            ),
        };
    }
    if let Some(rest) = path.strip_prefix("/assets/")
        && let Some(response) = asset(path, rest)
    {
        return response;
    }
    text(
        "404 Not Found",
        "not_found (not retryable): no such route\n",
    )
}

/// A hashed asset, only under the hash it currently has.
fn asset(path: &str, rest: &str) -> Option<Response> {
    let (_, file) = rest.split_once('/')?;
    if asset_url(file).as_deref() != Some(path) {
        return None;
    }
    let embedded = Assets::get(file)?;
    let content_type = match file.rsplit_once('.').map(|(_, ext)| ext) {
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("svg") => "image/svg+xml",
        _ => return None,
    };
    Some(Response {
        status: "200 OK",
        content_type,
        cache: "public, max-age=31536000, immutable",
        html: false,
        body: embedded.data.into_owned(),
    })
}

fn text(status: &'static str, body: &str) -> Response {
    Response {
        status,
        content_type: "text/plain; charset=utf-8",
        cache: "no-store",
        html: false,
        body: body.as_bytes().to_vec(),
    }
}

fn write_response(stream: &mut TcpStream, response: &Response, port: u16) -> std::io::Result<()> {
    let mut head = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: {}\r\n\
X-Content-Type-Options: nosniff\r\nCross-Origin-Resource-Policy: same-origin\r\n\
Referrer-Policy: no-referrer\r\nConnection: close\r\n",
        response.status,
        response.content_type,
        response.body.len(),
        response.cache,
    );
    if response.html {
        let policy = format!(
            "Content-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self'; \
img-src 'self' data:; font-src 'self'; connect-src 'self' ws://127.0.0.1:{port} ws://localhost:{port}; \
base-uri 'none'; form-action 'none'; frame-ancestors 'none'; \
require-trusted-types-for 'script'; trusted-types hex-morph\r\n\
Cross-Origin-Opener-Policy: same-origin\r\n"
        );
        head.push_str(&policy);
    }
    if response.status.starts_with("405") {
        head.push_str("Allow: GET\r\n");
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    stream.write_all(&response.body)?;
    stream.flush()
}
