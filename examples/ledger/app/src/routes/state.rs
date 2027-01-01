//! Root shared-state scope for Ledger.

use sundae::{FromRef, Subscription};

use crate::routes::Cmd;

/// One ledger entry. Amounts are stored in whole cents.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: u64,
    pub description: String,
    pub amount_cents: u32,
    pub reimbursed: bool,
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
                    description: "Coffee beans".to_owned(),
                    amount_cents: 1850,
                    reimbursed: false,
                },
                Entry {
                    id: 2,
                    description: "Train ticket".to_owned(),
                    amount_cents: 4200,
                    reimbursed: true,
                },
            ],
            notice: Some("Ledger started with two seed entries.".to_owned()),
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
    Add {
        description: String,
        amount_cents: u32,
    },
    ToggleReimbursed(u64),
    Remove(u64),
}

pub fn update(state: &mut State, message: Message) -> Cmd<Message> {
    match message {
        Message::Add {
            description,
            amount_cents,
        } => {
            let description = description.trim().to_owned();
            if description.is_empty() {
                state.notice = Some("An entry needs a description.".to_owned());
                return Cmd::none();
            }
            let id = state.next_id();
            state.entries.push(Entry {
                id,
                description,
                amount_cents,
                reimbursed: false,
            });
            state.notice = Some(format!("Added entry #{id}."));
            Cmd::none()
        }
        Message::ToggleReimbursed(id) => {
            if let Some(entry) = state.entries.iter_mut().find(|entry| entry.id == id) {
                entry.reimbursed = !entry.reimbursed;
                state.notice = Some(format!(
                    "Entry #{id} marked {}.",
                    if entry.reimbursed {
                        "reimbursed"
                    } else {
                        "outstanding"
                    }
                ));
            }
            Cmd::none()
        }
        Message::Remove(id) => {
            state.entries.retain(|entry| entry.id != id);
            state.notice = Some(format!("Removed entry #{id}."));
            Cmd::none()
        }
    }
}

pub fn subscriptions(_state: &State) -> Subscription<Message> {
    Subscription::none()
}

/// Format cents as a decimal amount.
pub fn format_cents(cents: u32) -> String {
    format!("{}.{:02}", cents / 100, cents % 100)
}

/// Read-only projection used by pages and the layout.
#[derive(Clone, Copy)]
pub struct View<'a>(&'a State);

impl<'a> View<'a> {
    pub fn entries(&self) -> &'a [Entry] {
        &self.0.entries
    }

    pub fn entry(&self, id: u64) -> Option<&'a Entry> {
        self.0.entries.iter().find(|entry| entry.id == id)
    }

    pub fn total_cents(&self) -> u32 {
        self.0.entries.iter().map(|entry| entry.amount_cents).sum()
    }

    pub fn outstanding_cents(&self) -> u32 {
        self.0
            .entries
            .iter()
            .filter(|entry| !entry.reimbursed)
            .map(|entry| entry.amount_cents)
            .sum()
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
