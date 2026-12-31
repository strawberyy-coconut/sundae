use std::collections::VecDeque;

use sundae::{History, HistoryEvent};

/// The browser operations needed by [`WebHistory`].
///
/// On wasm this is implemented by the wasm-bindgen bridge over the browser
/// History API and `popstate` events; tests use [`MemoryHistoryBackend`].
pub trait BrowserHistoryBackend {
    /// Read the current browser location.
    fn current_location(&self) -> String;
    /// Call `history.pushState` for the location.
    fn push_state(&mut self, location: &str);
    /// Call `history.replaceState` for the location.
    fn replace_state(&mut self, location: &str);
    /// Call `history.back()`.
    fn history_back(&mut self);
    /// Call `history.forward()`.
    fn history_forward(&mut self);
    /// Drain pending `popstate` locations observed by the backend.
    fn take_external_events(&mut self) -> Vec<String>;
}

/// An in-memory browser history backend for tests and host-side tooling.
#[derive(Clone, Debug)]
pub struct MemoryHistoryBackend {
    entries: Vec<String>,
    cursor: usize,
    external: VecDeque<String>,
}

impl MemoryHistoryBackend {
    /// Create a backend with one initial location.
    pub fn new(initial: impl Into<String>) -> Self {
        Self {
            entries: vec![initial.into()],
            cursor: 0,
            external: VecDeque::new(),
        }
    }

    /// Recorded history entries.
    pub fn entries(&self) -> &[String] {
        &self.entries
    }

    /// Current cursor index.
    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// Simulate a browser `popstate` or external navigation.
    pub fn simulate_popstate(&mut self, location: impl Into<String>) {
        let location = location.into();
        self.entries.truncate(self.cursor + 1);
        self.entries.push(location.clone());
        self.cursor = self.entries.len() - 1;
        self.external.push_back(location);
    }
}

impl BrowserHistoryBackend for MemoryHistoryBackend {
    fn current_location(&self) -> String {
        self.entries[self.cursor].clone()
    }

    fn push_state(&mut self, location: &str) {
        self.entries.truncate(self.cursor + 1);
        self.entries.push(location.to_owned());
        self.cursor = self.entries.len() - 1;
    }

    fn replace_state(&mut self, location: &str) {
        self.entries[self.cursor] = location.to_owned();
    }

    fn history_back(&mut self) {
        if self.cursor > 0 {
            self.cursor -= 1;
            self.external.push_back(self.entries[self.cursor].clone());
        }
    }

    fn history_forward(&mut self) {
        if self.cursor + 1 < self.entries.len() {
            self.cursor += 1;
            self.external.push_back(self.entries[self.cursor].clone());
        }
    }

    fn take_external_events(&mut self) -> Vec<String> {
        self.external.drain(..).collect()
    }
}

/// The web history [`History`] over a [`BrowserHistoryBackend`].
///
/// Push and replace update browser history immediately. Back/forward and
/// browser-initiated `popstate` changes are reported as [`HistoryEvent`]s from
/// [`WebHistory::take_events`] so the router resolves them through normal
/// matching and guards.
pub struct WebHistory<B: BrowserHistoryBackend> {
    backend: B,
    events: VecDeque<HistoryEvent>,
}

impl<B: BrowserHistoryBackend> WebHistory<B> {
    /// Wrap a browser history backend.
    pub fn new(backend: B) -> Self {
        Self {
            backend,
            events: VecDeque::new(),
        }
    }

    /// Borrow the backend.
    pub fn backend(&self) -> &B {
        &self.backend
    }

    /// Borrow the backend mutably for platform event pumping.
    pub fn backend_mut(&mut self) -> &mut B {
        &mut self.backend
    }

    /// Consume the history and return the backend.
    pub fn into_backend(self) -> B {
        self.backend
    }

    /// Take queued history events from back/forward and external popstate.
    pub fn take_events(&mut self) -> Vec<HistoryEvent> {
        let mut events: Vec<HistoryEvent> = self.events.drain(..).collect();
        for location in self.backend.take_external_events() {
            events.push(HistoryEvent { location });
        }
        events
    }
}

impl<B: BrowserHistoryBackend> History for WebHistory<B> {
    fn current_path(&self) -> String {
        self.backend.current_location()
    }

    fn push(&mut self, path: &str) {
        self.backend.push_state(path);
    }

    fn replace(&mut self, path: &str) {
        self.backend.replace_state(path);
    }

    fn back(&mut self) {
        self.backend.history_back();
    }

    fn forward(&mut self) {
        self.backend.history_forward();
    }
}

#[cfg(target_arch = "wasm32")]
impl WebHistory<crate::BrowserWindowBackend> {
    /// Create a web history attached to the real browser History API.
    pub fn browser() -> Self {
        Self::new(crate::BrowserWindowBackend::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_history_maps_history_operations_and_popstate_events() {
        let mut history = WebHistory::new(MemoryHistoryBackend::new("/start"));
        assert_eq!(history.current_path(), "/start");

        history.push("/users/1");
        history.replace("/users/1?tab=posts");
        assert_eq!(history.current_path(), "/users/1?tab=posts");
        assert_eq!(
            history.backend().entries(),
            ["/start", "/users/1?tab=posts"]
        );
        assert!(history.take_events().is_empty());

        history.back();
        assert_eq!(history.current_path(), "/start");
        assert_eq!(
            history.take_events(),
            [HistoryEvent {
                location: "/start".to_owned()
            }]
        );

        history.forward();
        assert_eq!(history.current_path(), "/users/1?tab=posts");
        assert_eq!(
            history.take_events(),
            [HistoryEvent {
                location: "/users/1?tab=posts".to_owned()
            }]
        );

        history.backend_mut().simulate_popstate("/external?x=1");
        assert_eq!(history.current_path(), "/external?x=1");
        assert_eq!(
            history.take_events(),
            [HistoryEvent {
                location: "/external?x=1".to_owned()
            }]
        );
        assert!(
            history
                .backend()
                .entries()
                .contains(&"/external?x=1".to_owned())
        );
    }
}
