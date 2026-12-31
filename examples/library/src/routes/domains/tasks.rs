//! The shared task list domain.

use sundae::{Cmd, Extractor, FromRef, HasShared, Subscription};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Task {
    pub id: u64,
    pub title: String,
    pub done: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    pub tasks: Vec<Task>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            tasks: vec![
                Task {
                    id: 1,
                    title: "Read the Sundae route table".to_owned(),
                    done: false,
                },
                Task {
                    id: 2,
                    title: "Wire a second page".to_owned(),
                    done: true,
                },
            ],
        }
    }
}

impl State {
    fn next_id(&self) -> u64 {
        self.tasks.iter().map(|task| task.id).max().unwrap_or(0) + 1
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    Add(String),
    Toggle(u64),
    Remove(u64),
}

pub fn update(state: &mut State, message: Message) -> Cmd<Message> {
    match message {
        Message::Add(title) => {
            let title = title.trim().to_owned();
            if !title.is_empty() {
                let id = state.next_id();
                state.tasks.push(Task {
                    id,
                    title,
                    done: false,
                });
            }
            Cmd::none()
        }
        Message::Toggle(id) => {
            if let Some(task) = state.tasks.iter_mut().find(|task| task.id == id) {
                task.done = !task.done;
            }
            Cmd::none()
        }
        Message::Remove(id) => {
            state.tasks.retain(|task| task.id != id);
            Cmd::none()
        }
    }
}

pub fn subscriptions(_state: &State) -> Subscription<Message> {
    Subscription::none()
}

/// Read-only projection requested by pages and the layout.
#[derive(Clone, Copy)]
pub struct View<'a>(&'a State);

impl<'a> View<'a> {
    pub fn tasks(&self) -> &'a [Task] {
        &self.0.tasks
    }

    pub fn task(&self, id: u64) -> Option<&'a Task> {
        self.0.tasks.iter().find(|task| task.id == id)
    }

    pub fn total(&self) -> usize {
        self.0.tasks.len()
    }

    pub fn done(&self) -> usize {
        self.0.tasks.iter().filter(|task| task.done).count()
    }
}

impl<'a> FromRef<'a, crate::routes::Shared> for View<'a> {
    fn from_ref(shared: &'a crate::routes::Shared) -> Self {
        Self(&shared.tasks)
    }
}

impl<'a, C: HasShared<Shared = crate::routes::Shared>> Extractor<'a, C> for View<'a> {
    fn extract(context: &'a C) -> Self {
        Self::from_ref(context.shared())
    }
}
