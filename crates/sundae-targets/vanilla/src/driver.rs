use sundae_core::{Driver, HistoryEvent, MemoryDriver};

/// The native history driver: an in-process path stack with a cursor.
///
/// The optional initial entry can come from an OS deep link or command-line
/// argument; back/forward move the cursor and emit [`HistoryEvent`]s for the
/// router to resolve.
#[derive(Clone, Debug)]
pub struct NativeDriver {
    inner: MemoryDriver,
}

impl NativeDriver {
    /// Create a driver with one initial location.
    pub fn new(initial: impl Into<String>) -> Self {
        Self {
            inner: MemoryDriver::new(initial),
        }
    }

    /// Derive the initial location from command-line arguments.
    ///
    /// The first non-empty argument that does not start with `-` is used as the
    /// starting path; otherwise `/` is used.
    pub fn from_args<I, S>(args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let initial = args
            .into_iter()
            .map(|arg| arg.as_ref().to_owned())
            .find(|arg| !arg.is_empty() && !arg.starts_with('-'))
            .unwrap_or_else(|| "/".to_owned());
        Self::new(initial)
    }

    /// All recorded history entries, oldest first.
    pub fn entries(&self) -> &[String] {
        self.inner.entries()
    }

    /// The current cursor index.
    pub fn cursor(&self) -> usize {
        self.inner.cursor()
    }

    /// Take queued history events emitted by back/forward or external changes.
    pub fn take_events(&mut self) -> Vec<HistoryEvent> {
        self.inner.take_events()
    }

    /// Record an external location change, such as a deep link or OS open URL.
    pub fn external_navigation(&mut self, location: impl Into<String>) {
        self.inner.external_navigation(location);
    }

    /// Consume the native driver and return the underlying memory driver.
    pub fn into_memory(self) -> MemoryDriver {
        self.inner
    }
}

impl Default for NativeDriver {
    fn default() -> Self {
        Self::new("/")
    }
}

impl Driver for NativeDriver {
    fn current_path(&self) -> String {
        Driver::current_path(&self.inner)
    }

    fn push(&mut self, path: &str) {
        Driver::push(&mut self.inner, path);
    }

    fn replace(&mut self, path: &str) {
        Driver::replace(&mut self.inner, path);
    }

    fn back(&mut self) {
        Driver::back(&mut self.inner);
    }

    fn forward(&mut self) {
        Driver::forward(&mut self.inner);
    }
}
