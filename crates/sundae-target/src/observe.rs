use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime};

use walkdir::WalkDir;

use crate::TargetError;

/// Log severity for target diagnostics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogLevel {
    /// Informational progress.
    Info,
    /// Non-fatal warning.
    Warn,
    /// Error diagnostic.
    Error,
}

/// One captured log record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogRecord {
    /// Severity.
    pub level: LogLevel,
    /// Message text.
    pub message: String,
}

/// Target-facing logger supplied through build/dev contexts.
pub trait Logger {
    /// Record one message at a level.
    fn log(&mut self, level: LogLevel, message: &str);

    /// Record an informational message.
    fn info(&mut self, message: &str) {
        self.log(LogLevel::Info, message);
    }

    /// Record a warning.
    fn warn(&mut self, message: &str) {
        self.log(LogLevel::Warn, message);
    }

    /// Record an error.
    fn error(&mut self, message: &str) {
        self.log(LogLevel::Error, message);
    }
}

/// A logger that retains records in memory for tests and tooling.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CaptureLogger {
    records: Vec<LogRecord>,
}

impl CaptureLogger {
    /// Create an empty logger.
    pub fn new() -> Self {
        Self::default()
    }

    /// Captured records in order.
    pub fn records(&self) -> &[LogRecord] {
        &self.records
    }

    /// Captured messages in order.
    pub fn messages(&self) -> Vec<&str> {
        self.records
            .iter()
            .map(|record| record.message.as_str())
            .collect()
    }
}

impl Logger for CaptureLogger {
    fn log(&mut self, level: LogLevel, message: &str) {
        self.records.push(LogRecord {
            level,
            message: message.to_owned(),
        });
    }
}

/// A debounce timer for change bursts.
#[derive(Clone, Debug)]
pub struct Debouncer {
    window: Duration,
    pending_since: Option<Instant>,
}

impl Debouncer {
    /// Create a debouncer with the given quiet window.
    pub fn new(window: Duration) -> Self {
        Self {
            window,
            pending_since: None,
        }
    }

    /// Record a change at `now`, restarting the quiet window.
    pub fn notify(&mut self, now: Instant) {
        self.pending_since = Some(now);
    }

    /// Whether a change burst is waiting.
    pub fn is_pending(&self) -> bool {
        self.pending_since.is_some()
    }

    /// Whether the quiet window has elapsed; clears the pending state if so.
    pub fn should_run(&mut self, now: Instant) -> bool {
        let Some(since) = self.pending_since else {
            return false;
        };
        if now.duration_since(since) >= self.window {
            self.pending_since = None;
            true
        } else {
            false
        }
    }
}

/// Polling watcher for files under one or more directories.
#[derive(Clone, Debug)]
pub struct DirectoryWatcher {
    roots: Vec<PathBuf>,
    ignored: BTreeSet<String>,
    snapshot: BTreeMap<PathBuf, (u64, Option<SystemTime>)>,
}

impl DirectoryWatcher {
    /// Watch `roots`, ignoring common VCS/build directories by default.
    pub fn new(roots: impl IntoIterator<Item = impl Into<PathBuf>>) -> Self {
        Self {
            roots: roots.into_iter().map(Into::into).collect(),
            ignored: [".git", "target", "node_modules"]
                .into_iter()
                .map(str::to_owned)
                .collect(),
            snapshot: BTreeMap::new(),
        }
    }

    /// Add a directory name to ignore.
    pub fn ignore(&mut self, name: impl Into<String>) {
        self.ignored.insert(name.into());
    }

    /// Poll the filesystem and return added, changed, or removed paths.
    pub fn poll(&mut self) -> Result<Vec<PathBuf>, TargetError> {
        let mut current = BTreeMap::new();
        for root in &self.roots {
            if !root.exists() {
                continue;
            }
            let walker = WalkDir::new(root).into_iter().filter_entry(|entry| {
                if !entry.file_type().is_dir() {
                    return true;
                }
                entry.depth() == 0
                    || !entry
                        .file_name()
                        .to_str()
                        .is_some_and(|name| self.ignored.contains(name))
            });
            for entry in walker {
                let entry = entry.map_err(|error| {
                    TargetError::new(format!("could not watch `{}`: {error}", root.display()))
                })?;
                if !entry.file_type().is_file() {
                    continue;
                }
                let metadata = entry.metadata().map_err(|error| {
                    TargetError::new(format!(
                        "could not inspect `{}`: {error}",
                        entry.path().display()
                    ))
                })?;
                current.insert(
                    entry.path().to_path_buf(),
                    (metadata.len(), metadata.modified().ok()),
                );
            }
        }

        let mut changed = BTreeSet::new();
        for (path, stamp) in &current {
            if self.snapshot.get(path) != Some(stamp) {
                changed.insert(path.clone());
            }
        }
        for path in self.snapshot.keys() {
            if !current.contains_key(path) {
                changed.insert(path.clone());
            }
        }
        self.snapshot = current;
        Ok(changed.into_iter().collect())
    }

    /// Check whether a path is inside or equal to one of the watched roots.
    pub fn watches(&self, path: &Path) -> bool {
        self.roots.iter().any(|root| path.starts_with(root))
    }
}

/// Broadcast bus used by dev servers and the CLI to trigger reloads.
#[derive(Clone)]
pub struct ReloadBus {
    inner: Arc<(Mutex<u64>, Condvar)>,
}

impl std::fmt::Debug for ReloadBus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReloadBus")
            .field("generation", &self.generation())
            .finish()
    }
}

impl Default for ReloadBus {
    fn default() -> Self {
        Self::new()
    }
}

impl ReloadBus {
    /// Create a bus at generation zero.
    pub fn new() -> Self {
        Self {
            inner: Arc::new((Mutex::new(0), Condvar::new())),
        }
    }

    /// The current reload generation.
    pub fn generation(&self) -> u64 {
        let (lock, _) = &*self.inner;
        *lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Broadcast a reload event and return the new generation.
    pub fn notify(&self) -> u64 {
        let (lock, condvar) = &*self.inner;
        let mut generation = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        *generation += 1;
        condvar.notify_all();
        *generation
    }

    /// Subscribe from the current generation.
    pub fn subscribe(&self) -> ReloadSubscription {
        ReloadSubscription {
            bus: self.clone(),
            seen: self.generation(),
        }
    }
}

/// A subscription that waits for the next reload generation.
#[derive(Clone, Debug)]
pub struct ReloadSubscription {
    bus: ReloadBus,
    seen: u64,
}

impl ReloadSubscription {
    /// The last generation observed by this subscription.
    pub fn seen(&self) -> u64 {
        self.seen
    }

    /// Block until a reload occurs, returning the new generation.
    pub fn wait(&mut self) -> u64 {
        let (lock, condvar) = &*self.bus.inner;
        let mut generation = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        loop {
            if *generation > self.seen {
                self.seen = *generation;
                return self.seen;
            }
            generation = condvar
                .wait(generation)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
        }
    }

    /// Wait up to `timeout` for a reload, returning `None` on timeout.
    pub fn wait_timeout(&mut self, timeout: Duration) -> Option<u64> {
        let deadline = Instant::now() + timeout;
        let (lock, condvar) = &*self.bus.inner;
        let mut generation = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        loop {
            if *generation > self.seen {
                self.seen = *generation;
                return Some(self.seen);
            }
            let now = Instant::now();
            if now >= deadline {
                return None;
            }
            let (guard, result) = condvar
                .wait_timeout(generation, deadline - now)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            generation = guard;
            if result.timed_out() && *generation <= self.seen {
                return None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "sundae-target-watch-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn debounces_change_bursts() {
        let start = Instant::now();
        let mut debouncer = Debouncer::new(Duration::from_millis(100));
        assert!(!debouncer.should_run(start));
        debouncer.notify(start);
        assert!(!debouncer.should_run(start + Duration::from_millis(50)));
        debouncer.notify(start + Duration::from_millis(50));
        assert!(!debouncer.should_run(start + Duration::from_millis(120)));
        assert!(debouncer.should_run(start + Duration::from_millis(150)));
        assert!(!debouncer.is_pending());
    }

    #[test]
    fn directory_watcher_reports_added_modified_and_removed_files() {
        let dir = TempDir::new();
        let mut watcher = DirectoryWatcher::new([&dir.0]);
        assert!(watcher.poll().unwrap().is_empty());

        let file = dir.0.join("a.txt");
        std::fs::write(&file, "one").unwrap();
        assert_eq!(watcher.poll().unwrap(), vec![file.clone()]);
        assert!(watcher.poll().unwrap().is_empty());

        std::fs::write(&file, "two-longer").unwrap();
        assert_eq!(watcher.poll().unwrap(), vec![file.clone()]);

        std::fs::remove_file(&file).unwrap();
        assert_eq!(watcher.poll().unwrap(), vec![file.clone()]);

        std::fs::create_dir_all(dir.0.join("target")).unwrap();
        std::fs::write(dir.0.join("target/ignored.txt"), "x").unwrap();
        assert!(watcher.poll().unwrap().is_empty());
    }

    #[test]
    fn reload_bus_wakes_subscribers_and_times_out() {
        let bus = ReloadBus::new();
        let mut subscription = bus.subscribe();
        assert_eq!(subscription.wait_timeout(Duration::from_millis(10)), None);
        assert_eq!(bus.notify(), 1);
        assert_eq!(
            subscription.wait_timeout(Duration::from_millis(10)),
            Some(1)
        );

        let mut waiting = bus.subscribe();
        let bus_clone = bus.clone();
        let handle = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(30));
            bus_clone.notify()
        });
        assert_eq!(waiting.wait_timeout(Duration::from_secs(2)), Some(2));
        assert_eq!(handle.join().unwrap(), 2);
    }

    #[test]
    fn capture_logger_records_levels() {
        let mut logger = CaptureLogger::new();
        logger.info("starting");
        logger.warn("careful");
        logger.error("failed");
        assert_eq!(logger.messages(), ["starting", "careful", "failed"]);
        assert_eq!(logger.records()[1].level, LogLevel::Warn);
    }
}
