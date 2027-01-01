//! File-persisted platform history for the custom driver.
//!
//! The stack and cursor are stored as a tiny line-oriented text file:
//!
//! ```text
//! v1 2
//! /
//! /entries
//! /entries/1
//! ```
//!
//! The file format is the driver's own business; the library only sees the
//! [`History`] trait and [`HistoryEvent`]s.

use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};

use sundae::{History, HistoryEvent};

const HEADER_PREFIX: &str = "v1 ";

/// A history stack with a cursor that is persisted to a text file.
#[derive(Clone, Debug)]
pub struct PersistentHistory {
    entries: Vec<String>,
    cursor: usize,
    events: VecDeque<HistoryEvent>,
    file: Option<PathBuf>,
    last_save_error: Option<String>,
}

impl PersistentHistory {
    /// Create a fresh history with one initial entry, optionally persisting it.
    pub fn create(initial: impl Into<String>, file: Option<PathBuf>) -> Self {
        let mut history = Self {
            entries: vec![initial.into()],
            cursor: 0,
            events: VecDeque::new(),
            file,
            last_save_error: None,
        };
        history.persist();
        history
    }

    /// Load a history from `file`, falling back to a fresh `fallback` entry.
    ///
    /// A missing or unreadable file is not an error: the app starts at the
    /// fallback location and the next change creates the file. A corrupt file
    /// behaves the same way and records the reason in [`Self::last_save_error`].
    pub fn restore(file: impl Into<PathBuf>, fallback: impl Into<String>) -> Self {
        let file = file.into();
        match read_history(&file) {
            Ok((entries, cursor)) => Self {
                entries,
                cursor,
                events: VecDeque::new(),
                file: Some(file),
                last_save_error: None,
            },
            Err(error) => {
                let mut history = Self {
                    entries: vec![fallback.into()],
                    cursor: 0,
                    events: VecDeque::new(),
                    file: Some(file),
                    last_save_error: None,
                };
                if let Some(message) = error {
                    history.last_save_error = Some(message);
                }
                history
            }
        }
    }

    /// Create an in-memory history with no persistence file.
    pub fn in_memory(initial: impl Into<String>) -> Self {
        Self::create(initial, None)
    }

    /// All recorded entries, oldest first.
    pub fn entries(&self) -> &[String] {
        &self.entries
    }

    /// The current cursor index.
    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// The persistence file, if any.
    pub fn file(&self) -> Option<&Path> {
        self.file.as_deref()
    }

    /// Take queued events emitted by back/forward.
    pub fn take_events(&mut self) -> Vec<HistoryEvent> {
        self.events.drain(..).collect()
    }

    /// The last persistence or load warning, if any.
    pub fn last_save_error(&self) -> Option<&str> {
        self.last_save_error.as_deref()
    }

    fn persist(&mut self) {
        let Some(file) = &self.file else {
            return;
        };
        if let Err(error) = write_history(file, &self.entries, self.cursor) {
            self.last_save_error = Some(format!("failed to save {}: {error}", file.display()));
        }
    }
}

impl History for PersistentHistory {
    fn current_path(&self) -> String {
        self.entries[self.cursor].clone()
    }

    fn push(&mut self, path: &str) {
        self.entries.truncate(self.cursor + 1);
        self.entries.push(path.to_owned());
        self.cursor = self.entries.len() - 1;
        self.persist();
    }

    fn replace(&mut self, path: &str) {
        self.entries[self.cursor] = path.to_owned();
        self.persist();
    }

    fn back(&mut self) {
        if self.cursor > 0 {
            self.cursor -= 1;
            self.events.push_back(HistoryEvent {
                location: self.entries[self.cursor].clone(),
            });
            self.persist();
        }
    }

    fn forward(&mut self) {
        if self.cursor + 1 < self.entries.len() {
            self.cursor += 1;
            self.events.push_back(HistoryEvent {
                location: self.entries[self.cursor].clone(),
            });
            self.persist();
        }
    }
}

fn write_history(file: &Path, entries: &[String], cursor: usize) -> std::io::Result<()> {
    let mut content = format!("{HEADER_PREFIX}{cursor}\n");
    for entry in entries {
        content.push_str(entry);
        content.push('\n');
    }
    if let Some(parent) = file.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    fs::write(file, content)
}

/// `Ok` carries the parsed history; the error string is `None` when the file
/// simply does not exist yet.
fn read_history(file: &Path) -> Result<(Vec<String>, usize), Option<String>> {
    let content = match fs::read_to_string(file) {
        Ok(content) => content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Err(None),
        Err(error) => {
            return Err(Some(format!("failed to read {}: {error}", file.display())));
        }
    };
    let mut lines = content.lines();
    let Some(header) = lines.next() else {
        return Err(Some(format!(
            "{} is empty; using fallback location",
            file.display()
        )));
    };
    let Some(cursor_text) = header.strip_prefix(HEADER_PREFIX) else {
        return Err(Some(format!(
            "{} has an unknown header; using fallback location",
            file.display()
        )));
    };
    let Ok(cursor) = cursor_text.parse::<usize>() else {
        return Err(Some(format!(
            "{} has an invalid cursor; using fallback location",
            file.display()
        )));
    };
    let entries: Vec<String> = lines
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect();
    if entries.is_empty() || cursor >= entries.len() {
        return Err(Some(format!(
            "{} has no valid current entry; using fallback location",
            file.display()
        )));
    }
    Ok((entries, cursor))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(name: &str) -> PathBuf {
        let unique = format!(
            "sundae-ledger-{name}-{}-{}.txt",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        std::env::temp_dir().join(unique)
    }

    #[test]
    fn persists_entries_cursor_and_events_across_restore() {
        let file = temp_file("roundtrip");
        let mut history = PersistentHistory::create("/", Some(file.clone()));
        history.push("/entries");
        history.push("/entries/2");
        history.replace("/entries/2?tab=detail");
        history.back();
        assert_eq!(history.current_path(), "/entries");
        assert_eq!(
            history.take_events(),
            [HistoryEvent {
                location: "/entries".to_owned()
            }]
        );

        let mut restored = PersistentHistory::restore(&file, "/fallback");
        assert_eq!(
            restored.entries(),
            ["/", "/entries", "/entries/2?tab=detail"]
        );
        assert_eq!(restored.cursor(), 1);
        assert_eq!(restored.current_path(), "/entries");
        assert_eq!(restored.take_events(), []);

        restored.forward();
        assert_eq!(restored.current_path(), "/entries/2?tab=detail");
        assert_eq!(restored.take_events().len(), 1);

        let _ = fs::remove_file(file);
    }

    #[test]
    fn missing_or_corrupt_file_falls_back_and_can_be_recreated() {
        let file = temp_file("corrupt");
        let missing = PersistentHistory::restore(&file, "/");
        assert_eq!(missing.current_path(), "/");
        assert_eq!(missing.last_save_error(), None);

        fs::write(&file, "not a history file\n").unwrap();
        let mut corrupt = PersistentHistory::restore(&file, "/fallback");
        assert_eq!(corrupt.current_path(), "/fallback");
        assert!(corrupt.last_save_error().is_some());
        corrupt.push("/entries");
        assert_eq!(
            PersistentHistory::restore(&file, "/unused").current_path(),
            "/entries"
        );

        let _ = fs::remove_file(file);
    }

    #[test]
    fn back_and_forward_at_the_edges_are_no_ops() {
        let mut history = PersistentHistory::in_memory("/");
        history.back();
        history.forward();
        assert_eq!(history.current_path(), "/");
        assert!(history.take_events().is_empty());
    }
}
