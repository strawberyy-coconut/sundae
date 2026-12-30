//! The shared notebook domain.

use serde::{Deserialize, Serialize};
use sundae::{Capabilities, Cmd, Extractor, FromRef, HasShared, StorageError, Subscription, Task};

/// Versioned storage key; bump the suffix when the encoded shape changes.
pub const STORAGE_KEY: &str = "field-notes/notebook/v1";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub id: u64,
    pub title: String,
    pub pinned: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct State {
    #[serde(default)]
    pub entries: Vec<Entry>,
    /// Runtime-only flags, skipped when encoding the persisted snapshot.
    #[serde(skip)]
    pub loaded: bool,
    #[serde(skip)]
    pub notice: Option<String>,
}

impl State {
    fn next_id(&self) -> u64 {
        self.entries.iter().map(|entry| entry.id).max().unwrap_or(0) + 1
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    /// Ask storage for the saved notebook. Sent once when the shell mounts.
    Hydrate,
    Hydrated(Result<Option<Vec<u8>>, StorageError>),
    Add {
        title: String,
    },
    TogglePin(u64),
    Delete(u64),
    /// Result of writing the notebook back to storage.
    Saved(Result<(), StorageError>),
}

pub fn update(state: &mut State, message: Message, capabilities: Capabilities) -> Cmd<Message> {
    match message {
        Message::Hydrate => {
            if state.loaded {
                return Cmd::none();
            }
            let storage = capabilities.storage();
            Cmd::task(Task::future(async move {
                let result = storage.get(STORAGE_KEY.to_owned()).await;
                Message::Hydrated(result)
            }))
        }
        Message::Hydrated(result) => {
            state.loaded = true;
            match result {
                Ok(Some(bytes)) => match serde_json::from_slice::<Vec<Entry>>(&bytes) {
                    Ok(entries) => {
                        state.entries = entries;
                        state.notice = None;
                    }
                    Err(error) => {
                        state.notice = Some(format!("Stored notebook unreadable: {error}"));
                    }
                },
                Ok(None) => {
                    state.entries = vec![
                        Entry {
                            id: 1,
                            title: "Welcome to Field Notes".to_owned(),
                            pinned: true,
                        },
                        Entry {
                            id: 2,
                            title: "Open this note to try copy, pin, and delete".to_owned(),
                            pinned: false,
                        },
                    ];
                    state.notice = Some("Started a fresh notebook.".to_owned());
                }
                Err(error) => {
                    state.notice = Some(format!("Could not load notebook: {error}"));
                }
            }
            Cmd::none()
        }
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
            persist(state, &capabilities)
        }
        Message::TogglePin(id) => {
            if let Some(entry) = state.entries.iter_mut().find(|entry| entry.id == id) {
                entry.pinned = !entry.pinned;
            }
            persist(state, &capabilities)
        }
        Message::Delete(id) => {
            state.entries.retain(|entry| entry.id != id);
            state.notice = Some(format!("Deleted note #{id}."));
            persist(state, &capabilities)
        }
        Message::Saved(result) => {
            if let Err(error) = result {
                state.notice = Some(format!("Could not save notebook: {error}"));
            }
            Cmd::none()
        }
    }
}

/// Encode the entries and hand the write to the storage capability. The
/// returned task delivers `Message::Saved` once the write completes.
fn persist(state: &State, capabilities: &Capabilities) -> Cmd<Message> {
    let bytes = match serde_json::to_vec(&state.entries) {
        Ok(bytes) => bytes,
        Err(error) => {
            return Cmd::task(Task::done(Message::Saved(Err(StorageError {
                message: error.to_string(),
            }))));
        }
    };
    let storage = capabilities.storage();
    Cmd::task(Task::future(async move {
        let result = storage.set(STORAGE_KEY.to_owned(), bytes).await;
        Message::Saved(result)
    }))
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
    pub fn loaded(&self) -> bool {
        self.0.loaded
    }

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

impl<'a> FromRef<'a, crate::routes::Shared> for View<'a> {
    fn from_ref(shared: &'a crate::routes::Shared) -> Self {
        Self(&shared.notebook)
    }
}

impl<'a, C: HasShared<Shared = crate::routes::Shared>> Extractor<'a, C> for View<'a> {
    fn extract(context: &'a C) -> Self {
        Self::from_ref(context.shared())
    }
}
