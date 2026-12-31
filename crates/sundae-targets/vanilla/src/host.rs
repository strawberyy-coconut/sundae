#![cfg(not(target_arch = "wasm32"))]

//! iced window hosting for native Sundae applications.

pub use iced;
use iced::{Element, Subscription, Task};
use sundae_core::{Driver, HostedApp, RuntimeApp};

use crate::NativeDriver;

/// Native window configuration supplied by the application in Rust.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowConfig {
    /// Window title.
    pub title: String,
}

impl WindowConfig {
    /// Create a window configuration with the given title.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
        }
    }
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self::new("Sundae")
    }
}

/// Run a generated Sundae application in a native iced window.
///
/// The host owns the history driver, drives each turn through [`HostedApp`],
/// and folds history events back into the app. The default asset strategy
/// resolves assets relative to the current working directory, so running from
/// the project root or from a bundle folder finds `assets/...`.
///
/// `--headless` resolves the initial location without opening a window and
/// prints `resolved <location>`.
pub fn run_app<A>(config: WindowConfig) -> iced::Result
where
    A: HostedApp + 'static,
    A::Message: Send + 'static,
    for<'a> A::View<'a>: Into<Element<'a, A::Message>> + 'a,
{
    if headless_requested() {
        let driver = NativeDriver::from_args(std::env::args().skip(1));
        let mut app = A::create();
        let location = driver.current_path();
        app.visit(&location);
        println!("resolved {}", app.location().unwrap_or(location));
        return Ok(());
    }
    let title = config.title;
    iced::application(boot::<A>, update::<A>, view::<A>)
        .title(move |_: &State<A>| title.clone())
        .subscription(subscription::<A>)
        .run()
}

fn headless_requested() -> bool {
    std::env::args().any(|arg| arg == "--headless") || std::env::var_os("SUNDAE_HEADLESS").is_some()
}

struct State<A: HostedApp> {
    app: A,
    driver: NativeDriver,
}

fn boot<A>() -> (State<A>, Task<A::Message>)
where
    A: HostedApp,
{
    let driver = NativeDriver::from_args(std::env::args().skip(1));
    let mut app = A::create();
    app.visit(&driver.current_path());
    let tasks = app.take_pending_tasks();
    (State { app, driver }, tasks)
}

fn update<A>(state: &mut State<A>, message: A::Message) -> Task<A::Message>
where
    A: HostedApp,
{
    match state.app.update_with_effects(message) {
        Ok(effects) => {
            let (task, _subscriptions) = effects.into_parts();
            state.app.flush_history(&mut state.driver);
            let mut tasks = task;
            for event in state.driver.take_events() {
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

fn subscription<A>(state: &State<A>) -> Subscription<A::Message>
where
    A: HostedApp,
{
    RuntimeApp::subscriptions(&state.app)
}

fn view<A>(state: &State<A>) -> Element<'_, A::Message>
where
    A: HostedApp + 'static,
    A::Message: Send + 'static,
    for<'a> A::View<'a>: Into<Element<'a, A::Message>> + 'a,
{
    state
        .app
        .view()
        .map(Into::into)
        .unwrap_or_else(|| iced::widget::text("Not found").into())
}

/// Run a low-level iced application using a generic window title.
pub fn run<State, Message, Boot, Update, View>(
    boot: Boot,
    update: Update,
    view: View,
) -> iced::Result
where
    State: 'static,
    Message: Send + 'static,
    Boot: Fn() -> (State, Task<Message>) + 'static,
    Update: Fn(&mut State, Message) -> Task<Message> + 'static,
    View: for<'a> Fn(&'a State) -> Element<'a, Message> + 'static,
{
    run_with_subscription(boot, update, view, |_| Subscription::none())
}

/// Run a low-level iced application with a state-derived subscription.
pub fn run_with_subscription<State, Message, Boot, Update, View, SubscriptionFn>(
    boot: Boot,
    update: Update,
    view: View,
    subscription: SubscriptionFn,
) -> iced::Result
where
    State: 'static,
    Message: Send + 'static,
    Boot: Fn() -> (State, Task<Message>) + 'static,
    Update: Fn(&mut State, Message) -> Task<Message> + 'static,
    View: for<'a> Fn(&'a State) -> Element<'a, Message> + 'static,
    SubscriptionFn: Fn(&State) -> Subscription<Message> + 'static,
{
    iced::application(boot, update, view)
        .title("Sundae")
        .subscription(subscription)
        .run()
}
