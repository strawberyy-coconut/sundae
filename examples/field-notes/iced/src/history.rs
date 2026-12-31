//! A hand-written `History` implementation for the custom iced host.
//!
//! The `sundae` library owns the [`History`] trait and an in-memory history for
//! tests; a real host supplies its own platform history. This one is an
//! in-process stack so the launcher needs no delivery crate.

use std::collections::VecDeque;

use sundae::{History, HistoryEvent};

pub struct SessionHistory {
    entries: Vec<String>,
    cursor: usize,
    events: VecDeque<HistoryEvent>,
}

impl SessionHistory {
    pub fn new(initial: impl Into<String>) -> Self {
        Self {
            entries: vec![initial.into()],
            cursor: 0,
            events: VecDeque::new(),
        }
    }

    /// Take queued events emitted by back/forward, mirroring how a platform
    /// host folds external history changes back into the app.
    pub fn take_events(&mut self) -> Vec<HistoryEvent> {
        self.events.drain(..).collect()
    }
}

impl History for SessionHistory {
    fn current_path(&self) -> String {
        self.entries[self.cursor].clone()
    }

    fn push(&mut self, path: &str) {
        self.entries.truncate(self.cursor + 1);
        self.entries.push(path.to_owned());
        self.cursor = self.entries.len() - 1;
    }

    fn replace(&mut self, path: &str) {
        self.entries[self.cursor] = path.to_owned();
    }

    fn back(&mut self) {
        if self.cursor > 0 {
            self.cursor -= 1;
            self.events.push_back(HistoryEvent {
                location: self.entries[self.cursor].clone(),
            });
        }
    }

    fn forward(&mut self) {
        if self.cursor + 1 < self.entries.len() {
            self.cursor += 1;
            self.events.push_back(HistoryEvent {
                location: self.entries[self.cursor].clone(),
            });
        }
    }
}
