use std::fmt;
use std::sync::Arc;

use iced_futures::{BoxFuture, MaybeSend, MaybeSync};

/// A capability operation future.
///
/// Native builds require `Send`; wasm builds allow browser/Javascript futures
/// that are not `Send`.
pub type CapabilityFuture<T> = BoxFuture<T>;

/// A monotonic millisecond clock supplied by the target.
pub trait Clock: MaybeSend + MaybeSync {
    /// Milliseconds from an arbitrary monotonic origin.
    fn now_millis(&self) -> u64;
}

/// A failure from the storage capability.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StorageError {
    /// A human-readable description of the failure.
    pub message: String,
}

impl fmt::Display for StorageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for StorageError {}

/// A namespaced async key-value storage capability.
///
/// Domains own their keys and value formats. The capability does not serialize
/// application state automatically; callers encode and version their own
/// values.
pub trait Storage: MaybeSend + MaybeSync {
    /// Load the bytes stored under `key`, or `None` when absent.
    fn get(&self, key: String) -> CapabilityFuture<Result<Option<Vec<u8>>, StorageError>>;

    /// Store bytes under `key`, replacing any previous value.
    fn set(&self, key: String, value: Vec<u8>) -> CapabilityFuture<Result<(), StorageError>>;
}

/// A minimal HTTP request description.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HttpRequest {
    /// The HTTP method, such as `GET`.
    pub method: String,
    /// The absolute or target-relative URL.
    pub url: String,
}

impl HttpRequest {
    /// A `GET` request for `url`.
    pub fn get(url: impl Into<String>) -> Self {
        Self {
            method: "GET".to_owned(),
            url: url.into(),
        }
    }
}

/// A minimal HTTP response description.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HttpResponse {
    /// The status code.
    pub status: u16,
    /// The response body bytes.
    pub body: Vec<u8>,
}

impl HttpResponse {
    /// A `200 OK` response with the given body.
    pub fn ok(body: impl Into<Vec<u8>>) -> Self {
        Self {
            status: 200,
            body: body.into(),
        }
    }
}

/// A failure from the HTTP capability.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HttpError {
    /// A human-readable description of the failure.
    pub message: String,
}

impl fmt::Display for HttpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for HttpError {}

/// The async HTTP capability used to construct owner-owned or shared-owned tasks.
pub trait HttpClient: MaybeSend + MaybeSync {
    /// Execute one request and resolve when the response or failure arrives.
    fn execute(&self, request: HttpRequest) -> CapabilityFuture<Result<HttpResponse, HttpError>>;
}

/// A failure from the clipboard capability, such as missing permission or an
/// unavailable platform clipboard.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClipboardError {
    /// A human-readable description of the failure.
    pub message: String,
}

impl fmt::Display for ClipboardError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ClipboardError {}

/// The async text clipboard capability supplied by the target.
pub trait Clipboard: MaybeSend + MaybeSync {
    /// Read the current clipboard text.
    fn read_text(&self) -> CapabilityFuture<Result<String, ClipboardError>>;

    /// Replace the clipboard text.
    fn write_text(&self, text: String) -> CapabilityFuture<Result<(), ClipboardError>>;
}

/// Handles for the capabilities a target injects into effect-constructing code.
///
/// The environment is passed explicitly to reducers and tasks; it is not
/// ambient state and is not stored in state domains. Tests substitute the
/// deterministic fakes from [`crate::testing`].
#[derive(Clone)]
pub struct Capabilities {
    http: Arc<dyn HttpClient>,
    storage: Arc<dyn Storage>,
    clock: Arc<dyn Clock>,
    clipboard: Arc<dyn Clipboard>,
}

impl Capabilities {
    /// Build an environment from target-provided capability handles.
    pub fn new(
        http: Arc<dyn HttpClient>,
        storage: Arc<dyn Storage>,
        clock: Arc<dyn Clock>,
        clipboard: Arc<dyn Clipboard>,
    ) -> Self {
        Self {
            http,
            storage,
            clock,
            clipboard,
        }
    }

    /// Clone the HTTP handle so a task can own it for a `'static` future.
    pub fn http(&self) -> Arc<dyn HttpClient> {
        Arc::clone(&self.http)
    }

    /// Clone the storage handle so a task can own it for a `'static` future.
    pub fn storage(&self) -> Arc<dyn Storage> {
        Arc::clone(&self.storage)
    }

    /// Clone the clock handle.
    pub fn clock(&self) -> Arc<dyn Clock> {
        Arc::clone(&self.clock)
    }

    /// Clone the clipboard handle.
    pub fn clipboard(&self) -> Arc<dyn Clipboard> {
        Arc::clone(&self.clipboard)
    }
}
