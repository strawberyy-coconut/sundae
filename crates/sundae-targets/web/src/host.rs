#![cfg(target_arch = "wasm32")]

//! Iced WebGL canvas hosting for browser Sundae applications.

use std::time::Duration;

pub use iced;
use iced::{Element, Subscription, Task};
use sundae_core::{Driver, HostedApp, RuntimeApp};

use crate::{BrowserWindowBackend, WebDriver};

/// Run a generated Sundae application on the `sundae-canvas` element.
///
/// The browser has no native history callback, so the host polls
/// [`WebDriver`] events and folds them back into the app alongside app
/// subscriptions.
pub fn run_app<A>() -> iced::Result
where
    A: HostedApp + 'static,
    A::Message: Send + 'static,
    for<'a> A::View<'a>: Into<Element<'a, A::Message>> + 'a,
{
    run_with_subscription(boot::<A>, update::<A>, view::<A>, subscription::<A>)
}

enum HostMessage<M> {
    App(M),
    PollHistory,
}

struct State<A: HostedApp> {
    app: A,
    driver: WebDriver<BrowserWindowBackend>,
}

fn boot<A>() -> (State<A>, Task<HostMessage<A::Message>>)
where
    A: HostedApp,
    A::Message: Send + 'static,
{
    let driver = WebDriver::browser();
    let capabilities = crate::capabilities();
    let mut app = A::create(capabilities);
    let location = driver.current_path();
    app.visit(&location);
    let tasks = app.take_pending_tasks();
    (State { app, driver }, tasks.map(HostMessage::App))
}

/// Consume history events and flush any pending driver action.
fn drain_history<A>(state: &mut State<A>) -> Task<HostMessage<A::Message>>
where
    A: HostedApp,
    A::Message: Send + 'static,
{
    let mut tasks = Task::none();
    for event in state.driver.take_events() {
        state.app.handle_history_event(&event);
        state.app.flush_history(&mut state.driver);
        let pending = state.app.take_pending_tasks();
        if pending.units() > 0 {
            tasks = Task::batch([tasks, pending.map(HostMessage::App)]);
        }
    }
    tasks
}

fn update<A>(
    state: &mut State<A>,
    message: HostMessage<A::Message>,
) -> Task<HostMessage<A::Message>>
where
    A: HostedApp,
    A::Message: Send + 'static,
{
    match message {
        HostMessage::App(message) => match state.app.update_with_effects(message) {
            Ok(effects) => {
                let (task, _subscriptions) = effects.into_parts();
                state.app.flush_history(&mut state.driver);
                let mut tasks = task.map(HostMessage::App);
                let history = drain_history(state);
                if history.units() > 0 {
                    tasks = Task::batch([tasks, history]);
                }
                tasks
            }
            Err(error) => {
                eprintln!("sundae update error: {error}");
                Task::none()
            }
        },
        HostMessage::PollHistory => drain_history(state),
    }
}

fn subscription<A>(state: &State<A>) -> Subscription<HostMessage<A::Message>>
where
    A: HostedApp,
    A::Message: Send + 'static,
{
    let app_subscriptions = RuntimeApp::subscriptions(&state.app).map(HostMessage::App);
    let history_poll =
        iced::time::every(Duration::from_millis(100)).map(|_| HostMessage::PollHistory);
    iced::Subscription::batch([app_subscriptions, history_poll])
}

fn view<A>(state: &State<A>) -> Element<'_, HostMessage<A::Message>>
where
    A: HostedApp + 'static,
    A::Message: Send + 'static,
    for<'a> A::View<'a>: Into<Element<'a, A::Message>> + 'a,
{
    match state.app.view() {
        Some(element) => {
            let element: Element<'_, A::Message> = element.into();
            element.map(HostMessage::App)
        }
        None => iced::widget::text("Not found").into(),
    }
}

/// Run an iced browser application on the `sundae-canvas` element.
///
/// iced's wasm windowing replaces the hosting document's canvas element with
/// its own WebGL canvas and drives the standard iced runtime, subscriptions,
/// pointer and keyboard input.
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

/// Run an iced browser application with a state-derived subscription on the
/// `sundae-canvas` element.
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
    let mut window = iced::window::Settings::default();
    window.platform_specific.target = Some("sundae-canvas".to_owned());
    iced::application(boot, update, view)
        .window(window)
        .subscription(subscription)
        .run()
}
