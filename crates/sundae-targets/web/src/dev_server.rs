use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use sundae_target::{ReloadBus, TargetError};

/// A small localhost static development server with a reload-generation endpoint.
///
/// It serves the assembled distribution directory, optionally falls back to
/// unhashed project files (such as development assets under the app root), and
/// exposes `GET /__sundae/reload` returning the current reload generation for
/// the hosting bootstrap script to poll.
pub struct DevServer {
    addr: SocketAddr,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl DevServer {
    /// Bind and start serving `root`.
    ///
    /// `source_root` is used as a fallback for unhashed development assets.
    /// Passing port `0` binds an ephemeral port.
    pub fn start(
        root: impl Into<PathBuf>,
        source_root: Option<PathBuf>,
        host: &str,
        port: u16,
        reload: ReloadBus,
    ) -> Result<Self, TargetError> {
        let root = root.into();
        let listener = TcpListener::bind((host, port)).map_err(|error| {
            TargetError::new(format!(
                "could not bind web dev server on {host}:{port}: {error}"
            ))
        })?;
        let addr = listener.local_addr().map_err(|error| {
            TargetError::new(format!("could not read web dev server address: {error}"))
        })?;
        listener.set_nonblocking(true).map_err(|error| {
            TargetError::new(format!("could not configure web dev server: {error}"))
        })?;

        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = Arc::clone(&stop);
        let thread = thread::spawn(move || {
            while !stop_thread.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let _ = handle_connection(stream, &root, source_root.as_deref(), &reload);
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });

        Ok(Self {
            addr,
            stop,
            thread: Some(thread),
        })
    }

    /// The bound socket address.
    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }

    /// The base URL clients can open.
    pub fn url(&self) -> String {
        format!("http://{}", self.addr)
    }

    /// Stop accepting requests and join the server thread.
    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for DevServer {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn handle_connection(
    mut stream: TcpStream,
    root: &Path,
    source_root: Option<&Path>,
    reload: &ReloadBus,
) -> std::io::Result<()> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let mut buffer = [0u8; 4096];
    let read = stream.read(&mut buffer)?;
    if read == 0 {
        return Ok(());
    }
    let request = String::from_utf8_lossy(&buffer[..read]);
    let Some(line) = request.lines().next() else {
        return respond(&mut stream, "400 Bad Request", "text/plain", b"bad request");
    };
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("/");
    if !matches!(method, "GET" | "HEAD") {
        return respond(
            &mut stream,
            "405 Method Not Allowed",
            "text/plain",
            b"method",
        );
    }
    let path = target.split(['?', '#']).next().unwrap_or("/");
    let accepts_html = request.lines().any(|line| {
        line.split_once(':').is_some_and(|(name, value)| {
            name.trim().eq_ignore_ascii_case("accept")
                && value.to_ascii_lowercase().contains("text/html")
        })
    });

    if path == "/__sundae/reload" {
        let body = reload.generation().to_string();
        let content_type = "text/plain; charset=utf-8";
        if method == "HEAD" {
            return respond_head(&mut stream, "200 OK", content_type, body.len());
        }
        return respond(&mut stream, "200 OK", content_type, body.as_bytes());
    }

    if path.starts_with("/__sundae/") {
        return respond(&mut stream, "404 Not Found", "text/plain", b"not found");
    }

    let Some(relative) = sanitize_request_path(path) else {
        return respond(&mut stream, "400 Bad Request", "text/plain", b"bad path");
    };
    let relative = if relative.is_empty() {
        PathBuf::from("index.html")
    } else if path.ends_with('/') {
        Path::new(&relative).join("index.html")
    } else {
        PathBuf::from(&relative)
    };

    let mut file = root.join(&relative);
    if !file.is_file()
        && let Some(source_root) = source_root
    {
        let fallback = source_root.join(&relative);
        if fallback.is_file() {
            file = fallback;
        }
    }
    if !file.is_file() && (Path::new(&relative).extension().is_none() || accepts_html) {
        // Browser history routes are client-side: serve the hosting document
        // so a direct load of /about or /notes/2 can mount the right app route.
        let index = root.join("index.html");
        if index.is_file() {
            file = index;
        }
    }
    if !file.is_file() {
        return respond(&mut stream, "404 Not Found", "text/plain", b"not found");
    }
    let bytes = fs::read(&file)?;
    let content_type = content_type_for(&file);
    if method == "HEAD" {
        return respond_head(&mut stream, "200 OK", content_type, bytes.len());
    }
    respond(&mut stream, "200 OK", content_type, &bytes)
}

fn sanitize_request_path(path: &str) -> Option<String> {
    if path.contains('\\') || path.contains('\0') {
        return None;
    }
    let trimmed = path.trim_start_matches('/');
    if trimmed.is_empty() {
        return Some(String::new());
    }
    let mut parts = Vec::new();
    for part in trimmed.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            return None;
        }
        parts.push(part);
    }
    Some(parts.join("/"))
}

fn content_type_for(path: &Path) -> &'static str {
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase);
    match extension.as_deref() {
        Some("html") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("css") => "text/css; charset=utf-8",
        Some("json") => "application/json",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("svg") => "image/svg+xml",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        Some("ttf") => "font/ttf",
        Some("txt") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn respond(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &[u8],
) -> std::io::Result<()> {
    let headers = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(headers.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

fn respond_head(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    length: usize,
) -> std::io::Result<()> {
    let headers = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {length}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(headers.as_bytes())?;
    stream.flush()
}
