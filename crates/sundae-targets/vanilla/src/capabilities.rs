#![cfg(not(target_arch = "wasm32"))]

//! Real native providers for Sundae's clock, storage, HTTP, and clipboard capabilities.

use std::fmt;
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::{Duration, Instant};

use futures::channel::oneshot;

use sundae_core::{
    Capabilities, CapabilityFuture, Clipboard, ClipboardError, Clock, HttpClient, HttpError,
    HttpRequest, HttpResponse, Storage, StorageError,
};

/// Monotonic wall clock backed by [`Instant`].
#[derive(Clone, Debug)]
pub struct NativeClock {
    origin: Instant,
}

impl NativeClock {
    /// Create a clock whose zero is now.
    pub fn new() -> Self {
        Self {
            origin: Instant::now(),
        }
    }
}

impl Default for NativeClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for NativeClock {
    fn now_millis(&self) -> u64 {
        self.origin.elapsed().as_millis().min(u128::from(u64::MAX)) as u64
    }
}

/// Filesystem-backed namespaced key-value storage.
///
/// Keys are hex-encoded into filenames under `root`, preventing path traversal
/// while preserving an injective key mapping.
#[derive(Clone, Debug)]
pub struct FileStorage {
    root: PathBuf,
}

impl FileStorage {
    /// Create storage rooted at `root`.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// The storage root directory.
    pub fn root(&self) -> &std::path::Path {
        &self.root
    }

    fn path_for(&self, key: &str) -> PathBuf {
        let mut name = String::with_capacity(2 + key.len() * 2);
        name.push_str("k_");
        for byte in key.as_bytes() {
            use std::fmt::Write as _;
            let _ = write!(&mut name, "{byte:02x}");
        }
        self.root.join(name)
    }
}

impl Storage for FileStorage {
    fn get(&self, key: String) -> CapabilityFuture<Result<Option<Vec<u8>>, StorageError>> {
        let path = self.path_for(&key);
        let result = match fs::read(&path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(StorageError {
                message: format!("could not read storage key `{key}`: {error}"),
            }),
        };
        Box::pin(async move { result })
    }

    fn set(&self, key: String, value: Vec<u8>) -> CapabilityFuture<Result<(), StorageError>> {
        let result = (|| {
            fs::create_dir_all(&self.root).map_err(|error| StorageError {
                message: format!(
                    "could not create storage directory `{}`: {error}",
                    self.root.display()
                ),
            })?;
            let path = self.path_for(&key);
            let temporary = path.with_extension("tmp");
            fs::write(&temporary, &value).map_err(|error| StorageError {
                message: format!("could not write storage key `{key}`: {error}"),
            })?;
            fs::rename(&temporary, &path).map_err(|error| StorageError {
                message: format!("could not commit storage key `{key}`: {error}"),
            })
        })();
        Box::pin(async move { result })
    }
}

/// Blocking HTTP client backed by `ureq` on a worker future.
///
/// HTTPS uses `ureq`'s rustls provider and the bundled Mozilla root store by
/// default. Private or self-signed roots can be configured with
/// [`NativeHttp::with_trusted_root_pem`] or
/// [`NativeHttp::with_trusted_root_der`]; that explicit certificate set
/// replaces the bundled root store. Callers that need both public and private
/// roots should pass a combined PEM bundle.
#[derive(Clone, Debug, Default)]
pub struct NativeHttp {
    tls_config: ureq::tls::TlsConfig,
}

impl NativeHttp {
    /// Configure an explicit trusted-root certificate bundle from PEM bytes.
    ///
    /// The bundle replaces the bundled webpki root store.
    pub fn with_trusted_root_pem(pem: &[u8]) -> Result<Self, String> {
        let certificates = parse_trusted_roots(pem)?;
        Ok(Self::from_trusted_roots(certificates))
    }

    /// Configure one trusted-root certificate from DER bytes.
    pub fn with_trusted_root_der(der: &[u8]) -> Self {
        let certificate = ureq::tls::Certificate::from_der(der).to_owned();
        Self::from_trusted_roots(vec![certificate])
    }

    /// Configure a complete `ureq` TLS configuration directly.
    pub fn with_tls_config(tls_config: ureq::tls::TlsConfig) -> Self {
        Self { tls_config }
    }

    fn from_trusted_roots(certificates: Vec<ureq::tls::Certificate<'static>>) -> Self {
        let tls_config = ureq::tls::TlsConfig::builder()
            .provider(ureq::tls::TlsProvider::Rustls)
            .root_certs(ureq::tls::RootCerts::new_with_certs(&certificates))
            .build();
        Self { tls_config }
    }

    fn execute_blocking(&self, request: HttpRequest) -> Result<HttpResponse, HttpError> {
        let config = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(30)))
            .tls_config(self.tls_config.clone())
            .build();
        let agent: ureq::Agent = config.into();
        let method = request.method.to_ascii_uppercase();
        let mut response = match method.as_str() {
            "GET" => agent.get(&request.url).call(),
            "HEAD" => agent.head(&request.url).call(),
            "DELETE" => agent.delete(&request.url).call(),
            "POST" => agent.post(&request.url).send_empty(),
            "PUT" => agent.put(&request.url).send_empty(),
            "PATCH" => agent.patch(&request.url).send_empty(),
            _ => {
                return Err(HttpError {
                    message: format!("unsupported HTTP method `{}`", request.method),
                });
            }
        }
        .map_err(|error| HttpError {
            message: format!("HTTP request to `{}` failed: {error}", request.url),
        })?;
        let status = response.status().as_u16();
        let body = if method == "HEAD" {
            Vec::new()
        } else {
            response
                .body_mut()
                .read_to_vec()
                .map_err(|error| HttpError {
                    message: format!("could not read HTTP response body: {error}"),
                })?
        };
        Ok(HttpResponse { status, body })
    }
}

impl HttpClient for NativeHttp {
    fn execute(&self, request: HttpRequest) -> CapabilityFuture<Result<HttpResponse, HttpError>> {
        let result = self.execute_blocking(request);
        Box::pin(async move { result })
    }
}

fn parse_trusted_roots(pem: &[u8]) -> Result<Vec<ureq::tls::Certificate<'static>>, String> {
    let mut certificates = Vec::new();
    for item in ureq::tls::parse_pem(pem) {
        match item {
            Ok(ureq::tls::PemItem::Certificate(certificate)) => certificates.push(certificate),
            Ok(_) => {}
            Err(error) => return Err(format!("could not parse trusted-root PEM: {error}")),
        }
    }
    if certificates.is_empty() {
        return Err("trusted-root PEM contains no certificates".to_owned());
    }
    Ok(certificates)
}

enum ClipboardRequest {
    Read(oneshot::Sender<Result<String, ClipboardError>>),
    Write(String, oneshot::Sender<Result<(), ClipboardError>>),
}

/// OS text clipboard backed by `arboard`.
///
/// A dedicated worker thread owns the platform clipboard handle so X11/Wayland
/// selection ownership survives across capability calls and clones of this
/// handle share the same clipboard.
#[derive(Clone)]
pub struct NativeClipboard {
    sender: Sender<ClipboardRequest>,
}

impl fmt::Debug for NativeClipboard {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NativeClipboard").finish()
    }
}

impl Default for NativeClipboard {
    fn default() -> Self {
        Self::new()
    }
}

impl NativeClipboard {
    /// Spawn the clipboard worker thread.
    pub fn new() -> Self {
        let (sender, receiver) = mpsc::channel::<ClipboardRequest>();
        let _ = thread::Builder::new()
            .name("sundae-vanilla-target-clipboard".to_owned())
            .spawn(move || clipboard_worker(receiver));
        Self { sender }
    }
}

fn clipboard_worker(receiver: mpsc::Receiver<ClipboardRequest>) {
    let mut clipboard: Option<arboard::Clipboard> = None;
    while let Ok(request) = receiver.recv() {
        match request {
            ClipboardRequest::Read(reply) => {
                let result = with_clipboard(&mut clipboard, |clipboard| clipboard.get_text())
                    .map_err(|error| ClipboardError {
                        message: format!("could not read clipboard: {error}"),
                    });
                let _ = reply.send(result);
            }
            ClipboardRequest::Write(text, reply) => {
                let result = with_clipboard(&mut clipboard, |clipboard| clipboard.set_text(text))
                    .map_err(|error| ClipboardError {
                        message: format!("could not write clipboard: {error}"),
                    });
                let _ = reply.send(result);
            }
        }
    }
}

fn with_clipboard<T>(
    slot: &mut Option<arboard::Clipboard>,
    operation: impl FnOnce(&mut arboard::Clipboard) -> Result<T, arboard::Error>,
) -> Result<T, ClipboardError> {
    if slot.is_none() {
        *slot = Some(arboard::Clipboard::new().map_err(|error| ClipboardError {
            message: format!("could not open clipboard: {error}"),
        })?);
    }
    operation(slot.as_mut().expect("clipboard initialized above")).map_err(|error| ClipboardError {
        message: error.to_string(),
    })
}

impl Clipboard for NativeClipboard {
    fn read_text(&self) -> CapabilityFuture<Result<String, ClipboardError>> {
        let (reply, response) = oneshot::channel();
        let sent = self.sender.send(ClipboardRequest::Read(reply));
        Box::pin(async move {
            if sent.is_err() {
                return Err(ClipboardError {
                    message: "clipboard worker is no longer running".to_owned(),
                });
            }
            response.await.unwrap_or_else(|_| {
                Err(ClipboardError {
                    message: "clipboard worker stopped before replying".to_owned(),
                })
            })
        })
    }

    fn write_text(&self, text: String) -> CapabilityFuture<Result<(), ClipboardError>> {
        let (reply, response) = oneshot::channel();
        let sent = self.sender.send(ClipboardRequest::Write(text, reply));
        Box::pin(async move {
            if sent.is_err() {
                return Err(ClipboardError {
                    message: "clipboard worker is no longer running".to_owned(),
                });
            }
            response.await.unwrap_or_else(|_| {
                Err(ClipboardError {
                    message: "clipboard worker stopped before replying".to_owned(),
                })
            })
        })
    }
}

/// Native capability providers grouped for an application runtime.
#[derive(Clone, Debug)]
pub struct NativeEnvironment {
    /// Monotonic clock provider.
    pub clock: NativeClock,
    /// Filesystem storage provider.
    pub storage: FileStorage,
    /// HTTP client provider.
    pub http: NativeHttp,
    /// Clipboard provider.
    pub clipboard: NativeClipboard,
}

impl NativeEnvironment {
    /// Create an environment with storage rooted at `storage_root`.
    pub fn new(storage_root: impl Into<PathBuf>) -> Self {
        Self {
            clock: NativeClock::new(),
            storage: FileStorage::new(storage_root),
            http: NativeHttp::default(),
            clipboard: NativeClipboard::new(),
        }
    }

    /// Replace the HTTP provider, for example to configure trusted TLS roots.
    pub fn with_http(mut self, http: NativeHttp) -> Self {
        self.http = http;
        self
    }

    /// Configure an explicit trusted-root bundle for HTTPS requests.
    ///
    /// This replaces the bundled webpki roots for this environment.
    pub fn with_trusted_root_pem(mut self, pem: &[u8]) -> Result<Self, String> {
        self.http = NativeHttp::with_trusted_root_pem(pem)?;
        Ok(self)
    }

    /// Create an environment from `SUNDAE_STORAGE_DIR` or the current
    /// directory's `.sundae-storage` folder.
    pub fn from_env() -> Self {
        let root = std::env::var_os("SUNDAE_STORAGE_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                std::env::current_dir()
                    .unwrap_or_else(|_| PathBuf::from("."))
                    .join(".sundae-storage")
            });
        Self::new(root)
    }

    /// Build the [`Capabilities`] handle passed to generated applications.
    pub fn capabilities(&self) -> Capabilities {
        Capabilities::new(
            Arc::new(self.http.clone()),
            Arc::new(self.storage.clone()),
            Arc::new(self.clock.clone()),
            Arc::new(self.clipboard.clone()),
        )
    }
}

/// Build real native capabilities from the environment.
pub fn capabilities() -> Capabilities {
    NativeEnvironment::from_env().capabilities()
}

/// Build real native capabilities with an explicit trusted-root PEM bundle.
pub fn capabilities_with_trusted_root_pem(pem: &[u8]) -> Result<Capabilities, String> {
    Ok(NativeEnvironment::from_env()
        .with_trusted_root_pem(pem)?
        .capabilities())
}
