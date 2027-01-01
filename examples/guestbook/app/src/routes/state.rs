//! Root shared-state scope for Guestbook.
//!
//! The scope owns the session flag, the wall entries, the fetched seed data,
//! and the decoded stamp image handle. The fetch is started by a page message
//! but owned here, so it survives navigation and every page observes the same
//! loading state.

use sundae::widget::image::Handle;
use sundae::{FromRef, Subscription, Task};

use crate::platform;
use crate::routes::Cmd;

/// One entry as stored in the fetched JSON file.
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
pub struct SeedEntry {
    pub id: u64,
    pub author: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
struct SeedFile {
    messages: Vec<SeedEntry>,
}

/// Fetched static data: parsed entries plus the raw stamp PNG bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seed {
    pub entries: Vec<SeedEntry>,
    pub stamp_png: Vec<u8>,
}

/// One wall entry rendered by the app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: u64,
    pub author: String,
    pub text: String,
    /// True when the entry was added in this session rather than fetched.
    pub local: bool,
}

/// Status of the shared static-asset fetch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoadState {
    NotStarted,
    Loading,
    Loaded,
    Failed(String),
}

pub struct State {
    pub signed_in: bool,
    pub user: Option<String>,
    pub entries: Vec<Entry>,
    pub load: LoadState,
    pub stamp: Option<Handle>,
    pub notice: Option<String>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            signed_in: false,
            user: None,
            entries: Vec::new(),
            load: LoadState::NotStarted,
            stamp: None,
            notice: Some("Fetched assets are requested by the wall page.".to_owned()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    SignIn { name: String },
    SignOut,
    EnsureLoaded,
    SeedLoaded(Result<Seed, String>),
    AddEntry { author: String, text: String },
    Notice(String),
}

async fn fetch_seed() -> Result<Seed, String> {
    // Root-absolute paths are deliberate: the app is served at nested routes
    // such as /messages/2, where a relative URL would resolve under /messages/.
    let json = platform::fetch_bytes("/assets/messages.json").await?;
    let file: SeedFile = serde_json::from_slice(&json)
        .map_err(|error| format!("assets/messages.json is invalid: {error}"))?;
    let stamp_png = platform::fetch_bytes("/assets/stamp.png").await?;
    Ok(Seed {
        entries: file.messages,
        stamp_png,
    })
}

pub fn update(state: &mut State, message: Message) -> Cmd<Message> {
    match message {
        Message::SignIn { name } => {
            state.signed_in = true;
            state.user = Some(name.clone());
            state.notice = Some(format!("Signed in as {name}."));
            Cmd::none()
        }
        Message::SignOut => {
            state.signed_in = false;
            state.user = None;
            state.notice = Some("Signed out.".to_owned());
            Cmd::none()
        }
        Message::EnsureLoaded => {
            match &state.load {
                LoadState::NotStarted | LoadState::Failed(_) => {}
                LoadState::Loading | LoadState::Loaded => return Cmd::none(),
            }
            state.load = LoadState::Loading;
            // Root-owned task: results survive page changes and are visible to
            // every page through this scope.
            Cmd::task(Task::future(async {
                Message::SeedLoaded(fetch_seed().await)
            }))
        }
        Message::SeedLoaded(Ok(seed)) => {
            state.entries = seed
                .entries
                .into_iter()
                .map(|entry| Entry {
                    id: entry.id,
                    author: entry.author,
                    text: entry.text,
                    local: false,
                })
                .collect();
            state.stamp = Some(Handle::from_bytes(seed.stamp_png));
            state.load = LoadState::Loaded;
            state.notice = Some(format!("Loaded {} fetched entries.", state.entries.len()));
            Cmd::none()
        }
        Message::SeedLoaded(Err(error)) => {
            state.load = LoadState::Failed(error.clone());
            state.notice = Some(format!("Seed fetch failed: {error}"));
            Cmd::none()
        }
        Message::AddEntry { author, text } => {
            let text = text.trim().to_owned();
            if text.is_empty() {
                state.notice = Some("A message needs a body.".to_owned());
                return Cmd::none();
            }
            let id = state
                .entries
                .iter()
                .map(|entry| entry.id)
                .max()
                .unwrap_or(0)
                + 1;
            state.entries.push(Entry {
                id,
                author,
                text,
                local: true,
            });
            state.notice = Some(format!("Posted message #{id}."));
            Cmd::none()
        }
        Message::Notice(text) => {
            state.notice = Some(text);
            Cmd::none()
        }
    }
}

pub fn subscriptions(_state: &State) -> Subscription<Message> {
    Subscription::none()
}

/// Read-only projection used by pages, layouts, and the guard.
#[derive(Clone, Copy)]
pub struct View<'a>(&'a State);

impl<'a> View<'a> {
    pub fn signed_in(&self) -> bool {
        self.0.signed_in
    }

    pub fn user(&self) -> Option<&'a str> {
        self.0.user.as_deref()
    }

    pub fn entries(&self) -> &'a [Entry] {
        &self.0.entries
    }

    pub fn entry(&self, id: u64) -> Option<&'a Entry> {
        self.0.entries.iter().find(|entry| entry.id == id)
    }

    pub fn load(&self) -> &'a LoadState {
        &self.0.load
    }

    pub fn load_label(&self) -> String {
        match &self.0.load {
            LoadState::NotStarted => "not started".to_owned(),
            LoadState::Loading => "loading /assets/…".to_owned(),
            LoadState::Loaded => format!("loaded {} entries", self.0.entries.len()),
            LoadState::Failed(error) => format!("failed: {error}"),
        }
    }

    pub fn stamp(&self) -> Option<&'a Handle> {
        self.0.stamp.as_ref()
    }

    pub fn notice(&self) -> Option<&'a str> {
        self.0.notice.as_deref()
    }
}

impl<'a> FromRef<'a> for View<'a> {
    type Source = State;

    fn from_ref(state: &'a State) -> Self {
        Self(state)
    }
}
