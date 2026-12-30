//! Deterministic fake capabilities for async tests.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use futures::channel::oneshot;

use crate::{
    Capabilities, CapabilityFuture, Clipboard, ClipboardError, Clock, HttpClient, HttpError,
    HttpRequest, HttpResponse, Storage, StorageError,
};

/// A manually controlled monotonic clock.
#[derive(Clone, Debug)]
pub struct FakeClock {
    now: Arc<AtomicU64>,
}

impl FakeClock {
    /// Create a clock starting at `start_millis`.
    pub fn new(start_millis: u64) -> Self {
        Self {
            now: Arc::new(AtomicU64::new(start_millis)),
        }
    }

    /// Set the current time.
    pub fn set(&self, millis: u64) {
        self.now.store(millis, Ordering::SeqCst);
    }

    /// Advance the current time by `delta`.
    pub fn advance(&self, delta: u64) {
        self.now.fetch_add(delta, Ordering::SeqCst);
    }
}

impl Default for FakeClock {
    fn default() -> Self {
        Self::new(0)
    }
}

impl Clock for FakeClock {
    fn now_millis(&self) -> u64 {
        self.now.load(Ordering::SeqCst)
    }
}

/// An in-memory storage capability whose operations resolve immediately.
#[derive(Clone, Debug, Default)]
pub struct MemoryStorage {
    entries: Arc<Mutex<HashMap<String, Vec<u8>>>>,
}

impl MemoryStorage {
    /// Create an empty store.
    pub fn new() -> Self {
        Self::default()
    }

    /// Read a value synchronously from test code.
    pub fn read(&self, key: &str) -> Option<Vec<u8>> {
        self.entries
            .lock()
            .expect("storage lock poisoned")
            .get(key)
            .cloned()
    }

    /// Insert a value synchronously from test code.
    pub fn write(&self, key: impl Into<String>, value: impl Into<Vec<u8>>) {
        self.entries
            .lock()
            .expect("storage lock poisoned")
            .insert(key.into(), value.into());
    }
}

impl Storage for MemoryStorage {
    fn get(&self, key: String) -> CapabilityFuture<Result<Option<Vec<u8>>, StorageError>> {
        let value = self
            .entries
            .lock()
            .expect("storage lock poisoned")
            .get(&key)
            .cloned();
        Box::pin(async move { Ok(value) })
    }

    fn set(&self, key: String, value: Vec<u8>) -> CapabilityFuture<Result<(), StorageError>> {
        self.entries
            .lock()
            .expect("storage lock poisoned")
            .insert(key, value);
        Box::pin(async move { Ok(()) })
    }
}

/// A request captured by [`FakeHttp`] and waiting for a test-controlled response.
pub struct PendingHttp {
    request: HttpRequest,
    responder: oneshot::Sender<Result<HttpResponse, HttpError>>,
}

impl PendingHttp {
    /// The request that was executed.
    pub fn request(&self) -> &HttpRequest {
        &self.request
    }

    /// Complete the request with `result`.
    ///
    /// Returns `false` when the waiting future was already dropped.
    pub fn respond(self, result: Result<HttpResponse, HttpError>) -> bool {
        self.responder.send(result).is_ok()
    }
}

struct PendingState {
    queue: VecDeque<PendingHttp>,
}

/// A deterministic HTTP capability.
///
/// `execute` records the request as a [`PendingHttp`] and returns a future that
/// remains pending until test code responds. This makes it possible to hold a
/// request in flight while navigating, then complete it and inspect where the
/// result is delivered.
#[derive(Clone)]
pub struct FakeHttp {
    pending: Arc<Mutex<PendingState>>,
}

impl Default for FakeHttp {
    fn default() -> Self {
        Self::new()
    }
}

impl FakeHttp {
    /// Create a fake with no pending requests.
    pub fn new() -> Self {
        Self {
            pending: Arc::new(Mutex::new(PendingState {
                queue: VecDeque::new(),
            })),
        }
    }

    /// Number of requests currently waiting for a response.
    pub fn pending_count(&self) -> usize {
        self.pending.lock().expect("http lock poisoned").queue.len()
    }

    /// Take the oldest pending request.
    pub fn take_pending(&self) -> Option<PendingHttp> {
        self.pending
            .lock()
            .expect("http lock poisoned")
            .queue
            .pop_front()
    }
}

impl HttpClient for FakeHttp {
    fn execute(&self, request: HttpRequest) -> CapabilityFuture<Result<HttpResponse, HttpError>> {
        let (responder, receiver) = oneshot::channel();
        self.pending
            .lock()
            .expect("http lock poisoned")
            .queue
            .push_back(PendingHttp { request, responder });

        Box::pin(async move {
            receiver.await.unwrap_or_else(|_| {
                Err(HttpError {
                    message: "request was cancelled before a response arrived".to_owned(),
                })
            })
        })
    }
}

/// A deterministic in-memory clipboard capability.
#[derive(Clone, Debug, Default)]
pub struct FakeClipboard {
    text: Arc<Mutex<Option<String>>>,
}

impl FakeClipboard {
    /// Create an empty clipboard.
    pub fn new() -> Self {
        Self::default()
    }

    /// Read the stored text synchronously from test code.
    pub fn text(&self) -> Option<String> {
        self.text.lock().expect("clipboard lock poisoned").clone()
    }

    /// Set the clipboard text synchronously from test code.
    pub fn set_text(&self, text: impl Into<String>) {
        *self.text.lock().expect("clipboard lock poisoned") = Some(text.into());
    }
}

impl Clipboard for FakeClipboard {
    fn read_text(&self) -> CapabilityFuture<Result<String, ClipboardError>> {
        let value = self
            .text
            .lock()
            .expect("clipboard lock poisoned")
            .clone()
            .unwrap_or_default();
        Box::pin(async move { Ok(value) })
    }

    fn write_text(&self, text: String) -> CapabilityFuture<Result<(), ClipboardError>> {
        *self.text.lock().expect("clipboard lock poisoned") = Some(text);
        Box::pin(async move { Ok(()) })
    }
}

/// A bundle of deterministic fakes plus the [`Capabilities`] built from them.
#[derive(Clone, Default)]
pub struct FakeEnvironment {
    /// Controllable HTTP capability.
    pub http: FakeHttp,
    /// Immediate in-memory storage.
    pub storage: MemoryStorage,
    /// Manually controlled clock starting at zero.
    pub clock: FakeClock,
    /// Immediate in-memory clipboard.
    pub clipboard: FakeClipboard,
}

impl FakeEnvironment {
    /// Create an environment with clock time zero, empty storage, and no
    /// pending requests.
    pub fn new() -> Self {
        Self::default()
    }

    /// Build the [`Capabilities`] handle passed to reducers and tasks.
    ///
    /// The returned handle shares state with the fake fields, so test code can
    /// keep using `env.http`, `env.storage`, and `env.clock` to observe and
    /// control effects.
    pub fn capabilities(&self) -> Capabilities {
        Capabilities::new(
            Arc::new(self.http.clone()),
            Arc::new(self.storage.clone()),
            Arc::new(self.clock.clone()),
            Arc::new(self.clipboard.clone()),
        )
    }
}
