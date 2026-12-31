//! A plain iced host for a Sundae route tree.
//!
//! The only Sundae crates in this example's dependency tree are `sundae` and its
//! own library internals. The host loop, history driver, and window belong to
//! the application: this is what using Sundae as a library for iced looks like
//! without the downstream metaframework.

mod history;
mod routes;

use history::SessionHistory;
use iced::{Element, Subscription, Task};
use sundae::{Driver, HostedApp, RuntimeApp};

struct State {
    app: routes::App,
    history: SessionHistory,
}

fn main() -> iced::Result {
    iced::application(boot, update, view)
        .title("Reading List")
        .subscription(subscription)
        .run()
}

fn boot() -> (State, Task<routes::AppMessage>) {
    let history = SessionHistory::new("/");
    let mut app = routes::App::create();
    app.visit(&history.current_path());
    let tasks = app.take_pending_tasks();
    (State { app, history }, tasks)
}

fn update(state: &mut State, message: routes::AppMessage) -> Task<routes::AppMessage> {
    match state.app.update_with_effects(message) {
        Ok(effects) => {
            let (task, _subscriptions) = effects.into_parts();
            state.app.flush_history(&mut state.history);
            let mut tasks = task;
            for event in state.history.take_events() {
                state.app.handle_history_event(&event);
                let pending = state.app.take_pending_tasks();
                if pending.units() > 0 {
                    tasks = Task::batch([tasks, pending]);
                }
            }
            tasks
        }
        Err(error) => {
            eprintln!("sundae update error: {error}");
            Task::none()
        }
    }
}

fn subscription(state: &State) -> Subscription<routes::AppMessage> {
    RuntimeApp::subscriptions(&state.app)
}

fn view(state: &State) -> Element<'_, routes::AppMessage> {
    state
        .app
        .view()
        .unwrap_or_else(|| sundae::widget::text("Not found").into())
}
