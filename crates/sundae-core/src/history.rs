use std::collections::VecDeque;

/// The location-change event delivered by a history's history subscription.
///
/// A history reports changes that originate outside the router's own
/// push/replace calls: browser back/forward or popstate, native back/forward,
/// and external navigation. The router resolves the reported location through
/// the same matching and guard path as any other navigation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryEvent {
    /// The location after the change, including any query and fragment.
    pub location: String,
}

/// A history operation the router resolved and the host history implementation should apply.
///
/// Push and replace carry the final resolved location including the preserved
/// query and fragment. A guard redirect resolves to [`HistoryAction::Replace`]
/// so the denied location is not left on the back stack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HistoryAction {
    /// Push a new entry for the resolved location.
    Push(String),
    /// Replace the current entry with the resolved location.
    Replace(String),
    /// Move back one history entry.
    Back,
    /// Move forward one history entry.
    Forward,
}

/// The platform history boundary used by the router.
///
/// A history answers where the location is and records location changes. It
/// does not parse routes, construct page state, or decide whether a navigation
/// is allowed. Native, web, and test implementations share this trait.
///
/// Subscription delivery is added when the task/subscription layer lands; for
/// now [`MemoryHistory`] exposes its queued events directly for tests.
pub trait History {
    /// The current location, including any query and fragment.
    fn current_path(&self) -> String;

    /// Add a new history entry and move to it, discarding the forward stack.
    fn push(&mut self, path: &str);

    /// Replace the current history entry without adding one.
    fn replace(&mut self, path: &str);

    /// Move back one entry if possible.
    fn back(&mut self);

    /// Move forward one entry if possible.
    fn forward(&mut self);
}

/// An in-memory history implementation with explicit inspection for tests.
///
/// `push` truncates the forward stack, `replace` leaves the entry count
/// unchanged, and `back`/`forward` move the cursor and queue a
/// [`HistoryEvent`]. Events are not emitted for `push` or `replace` because
/// the router already knows about those changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemoryHistory {
    entries: Vec<String>,
    cursor: usize,
    events: VecDeque<HistoryEvent>,
}

impl MemoryHistory {
    /// Create a history with one initial history entry.
    pub fn new(initial: impl Into<String>) -> Self {
        Self {
            entries: vec![initial.into()],
            cursor: 0,
            events: VecDeque::new(),
        }
    }

    /// All recorded history entries, oldest first.
    pub fn entries(&self) -> &[String] {
        &self.entries
    }

    /// The index of the current entry.
    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// Take all queued history events, in the order they occurred.
    pub fn take_events(&mut self) -> Vec<HistoryEvent> {
        self.events.drain(..).collect()
    }

    /// Record a location change originating outside the router.
    ///
    /// This models a browser popstate or external link. It pushes the new
    /// location onto the history stack and queues an event for the next
    /// subscription poll.
    pub fn external_navigation(&mut self, location: impl Into<String>) {
        let location = location.into();
        self.entries.truncate(self.cursor + 1);
        self.entries.push(location.clone());
        self.cursor = self.entries.len() - 1;
        self.events.push_back(HistoryEvent { location });
    }
}

impl History for MemoryHistory {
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
