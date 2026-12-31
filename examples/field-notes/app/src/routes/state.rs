//! Root shared-state scope for Field Notes.
//!
//! The root scope owns app-wide state and app-level coordination. Composed
//! sub-state modules stay ordinary Rust reducers; the framework sees one state
//! scope, not individual domains.

use sundae::Subscription;

use super::Cmd;
use super::domains::notebook;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub notebook: notebook::State,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    Notebook(notebook::Message),
}

pub fn update(state: &mut State, message: Message) -> Cmd<Message> {
    match message {
        Message::Notebook(message) => {
            notebook::update(&mut state.notebook, message).map_message(Message::Notebook)
        }
    }
}

pub fn subscriptions(state: &State) -> Subscription<Message> {
    notebook::subscriptions(&state.notebook).map(Message::Notebook)
}
