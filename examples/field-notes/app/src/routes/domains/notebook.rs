//! The shared notebook domain.

use sundae::{Extractor, FromRef, HasShared, Subscription};

use crate::routes::Cmd;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: u64,
    pub title: String,
    pub pinned: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    pub entries: Vec<Entry>,
    pub notice: Option<String>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            entries: vec![
                Entry {
                    id: 1,
                    title: "Welcome to Field Notes".to_owned(),
                    pinned: true,
                },
                Entry {
                    id: 2,
                    title: "Open this note to pin or delete it".to_owned(),
                    pinned: false,
                },
            ],
            notice: Some("Started a fresh notebook.".to_owned()),
        }
    }
}

impl State {
    fn next_id(&self) -> u64 {
        self.entries.iter().map(|entry| entry.id).max().unwrap_or(0) + 1
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    Add { title: String },
    TogglePin(u64),
    Delete(u64),
}

pub fn update(state: &mut State, message: Message) -> Cmd<Message> {
    match message {
        Message::Add { title } => {
            let title = title.trim().to_owned();
            if title.is_empty() {
                state.notice = Some("A note needs a title.".to_owned());
                return Cmd::none();
            }
            let id = state.next_id();
            state.entries.insert(
                0,
                Entry {
                    id,
                    title,
                    pinned: false,
                },
            );
            state.notice = Some(format!("Added note #{id}."));
            Cmd::none()
        }
        Message::TogglePin(id) => {
            if let Some(entry) = state.entries.iter_mut().find(|entry| entry.id == id) {
                entry.pinned = !entry.pinned;
            }
            Cmd::none()
        }
        Message::Delete(id) => {
            state.entries.retain(|entry| entry.id != id);
            state.notice = Some(format!("Deleted note #{id}."));
            Cmd::none()
        }
    }
}

pub fn subscriptions(_state: &State) -> Subscription<Message> {
    Subscription::none()
}

/// Read-only window into the domain for pages, layouts, and views.
///
/// `FromRef` + `Extractor` are what let any owner ask for
/// `notebook::View<'_>` as a function parameter.
#[derive(Clone, Copy)]
pub struct View<'a>(&'a State);

impl<'a> View<'a> {
    pub fn entries(&self) -> &'a [Entry] {
        &self.0.entries
    }

    pub fn entry(&self, id: u64) -> Option<&'a Entry> {
        self.0.entries.iter().find(|entry| entry.id == id)
    }

    pub fn total(&self) -> usize {
        self.0.entries.len()
    }

    pub fn pinned(&self) -> usize {
        self.0.entries.iter().filter(|entry| entry.pinned).count()
    }

    pub fn notice(&self) -> Option<&'a str> {
        self.0.notice.as_deref()
    }
}

impl<'a> FromRef<'a, crate::routes::state::State> for View<'a> {
    fn from_ref(shared: &'a crate::routes::state::State) -> Self {
        Self(&shared.notebook)
    }
}

impl<'a, C: HasShared<Shared = crate::routes::state::State>> Extractor<'a, C> for View<'a> {
    fn extract(context: &'a C) -> Self {
        Self::from_ref(context.shared())
    }
}
