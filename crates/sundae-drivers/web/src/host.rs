#![cfg(target_arch = "wasm32")]

//! Iced WebGL canvas hosting for browser Sundae applications.

use std::borrow::Cow;
use std::time::Duration;

pub use iced;
use iced::{Element, Font, Subscription, Task};
use sundae::{HostedApp, RuntimeApp};

use crate::{BrowserWindowBackend, WebHistory};

/// Browser host configuration supplied by the application in Rust.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct WebConfig {
    /// Application-supplied fonts loaded at startup (typically `include_bytes!`).
    pub fonts: Vec<Cow<'static, [u8]>>,
    /// Optional default font applied to every widget.
    pub default_font: Option<Font>,
}

impl WebConfig {
    /// Create an empty browser host configuration.
    pub fn new() -> Self {
        Self::default()
    }

    /// Register an application-supplied font.
    pub fn with_font(mut self, bytes: impl Into<Cow<'static, [u8]>>) -> Self {
        self.fonts.push(bytes.into());
        self
    }

    /// Set the default font, usually naming one of the registered fonts.
    pub fn with_default_font(mut self, font: Font) -> Self {
        self.default_font = Some(font);
        self
    }
}

/// Run a generated Sundae application on the `sundae-canvas` element.
///
/// The browser has no native history callback, so the host polls
/// [`WebHistory`] events and folds them back into the app alongside app
/// subscriptions.
pub fn run_app<A>(config: WebConfig) -> iced::Result
where
    A: HostedApp + 'static,
    A::Message: Send + 'static,
    for<'a> A::View<'a>: Into<Element<'a, A::Message>> + 'a,
{
    run_with_subscription(config, boot::<A>, update::<A>, view::<A>, subscription::<A>)
}

enum HostMessage<M> {
    App(M),
    PollHistory,
}

struct State<A: HostedApp> {
    app: A,
    history: WebHistory<BrowserWindowBackend>,
}

fn boot<A>() -> (State<A>, Task<HostMessage<A::Message>>)
where
    A: HostedApp,
    A::Message: Send + 'static,
{
    let mut history = WebHistory::browser();
    let mut app = A::create();
    app.visit_and_flush(&mut history);
    let tasks = app.take_pending_tasks();
    (State { app, history }, tasks.map(HostMessage::App))
}

/// Consume history events and flush any pending history action.
fn drain_history<A>(state: &mut State<A>) -> Task<HostMessage<A::Message>>
where
    A: HostedApp,
    A::Message: Send + 'static,
{
    let mut tasks = Task::none();
    for event in state.history.take_events() {
        state.app.handle_history_event(&event);
        state.app.flush_history(&mut state.history);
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
                state.app.flush_history(&mut state.history);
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

/// Run an iced browser application on the `sundae-canvas` element with the
/// browser driver's configuration.
///
/// iced's wasm windowing replaces the hosting document's canvas element with
/// its own WebGL canvas and drives the standard iced runtime, subscriptions,
/// pointer and keyboard input.
pub fn run<State, Message, Boot, Update, View>(
    config: WebConfig,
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
    run_with_subscription(config, boot, update, view, |_| Subscription::none())
}

/// Run an iced browser application with a state-derived subscription on the
/// `sundae-canvas` element and the browser driver's configuration.
pub fn run_with_subscription<State, Message, Boot, Update, View, SubscriptionFn>(
    config: WebConfig,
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
    let WebConfig {
        fonts,
        default_font,
    } = config;
    let mut application = iced::application(boot, update, view)
        .window(window)
        .subscription(subscription);
    for font in fonts {
        application = application.font(font);
    }
    if let Some(font) = default_font {
        application = application.default_font(font);
    }
    application.run()
}
