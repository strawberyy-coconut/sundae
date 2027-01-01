//! iced window hosting for the custom Ledger driver.

pub use iced;
use std::borrow::Cow;
use std::path::PathBuf;

use iced::{Element, Font, Subscription, Task};
use sundae::{History, HostedApp, RuntimeApp};

use crate::PersistentHistory;

/// Typed configuration for [`run_app`]. No config file is parsed.
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// Window title.
    pub title: String,
    /// Initial window width in logical pixels.
    pub window_width: f32,
    /// Initial window height in logical pixels.
    pub window_height: f32,
    /// Optional file used to persist the history stack and cursor.
    pub history_file: Option<PathBuf>,
    /// Application-supplied fonts loaded at startup.
    pub fonts: Vec<Cow<'static, [u8]>>,
    /// Optional default font applied to every widget.
    pub default_font: Option<Font>,
}

impl Config {
    /// Create a configuration with the given title.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            window_width: 960.0,
            window_height: 720.0,
            history_file: None,
            fonts: Vec::new(),
            default_font: None,
        }
    }

    /// Persist the history stack and cursor to `path`.
    pub fn with_history_file(mut self, path: impl Into<PathBuf>) -> Self {
        self.history_file = Some(path.into());
        self
    }

    /// Set the initial window size.
    pub fn with_window_size(mut self, width: f32, height: f32) -> Self {
        self.window_width = width;
        self.window_height = height;
        self
    }

    /// Register an application-supplied font (typically `include_bytes!`).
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

impl Default for Config {
    fn default() -> Self {
        Self::new("Sundae Ledger")
    }
}

/// Command-line inputs understood by the custom host.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct StartArgs {
    headless: bool,
    initial_path: Option<String>,
}

impl StartArgs {
    fn parse() -> Self {
        let mut args = Self::default();
        for arg in std::env::args().skip(1) {
            if arg == "--headless" || arg == "-h" {
                args.headless = true;
            } else if !arg.is_empty() && !arg.starts_with('-') && args.initial_path.is_none() {
                args.initial_path = Some(arg);
            }
        }
        args
    }
}

fn initial_history(config: &Config, args: &StartArgs) -> PersistentHistory {
    match (&args.initial_path, &config.history_file) {
        // An explicit path (a deep link or CLI argument) starts a fresh stack
        // at that location and overwrites the saved stack.
        (Some(path), file) => PersistentHistory::create(path.clone(), file.clone()),
        // No explicit path: restore the persisted stack when configured.
        (None, Some(file)) => PersistentHistory::restore(file.clone(), "/"),
        (None, None) => PersistentHistory::in_memory("/"),
    }
}

/// Run a generated Sundae application in the custom driver window.
///
/// The host owns the persisted history, drives each turn through
/// [`HostedApp`], flushes pending history actions (including after the initial
/// `visit`), and folds history events back into the app.
///
/// `--headless [location]` resolves the initial location without opening a
/// window, prints the resolved location and persisted history state, and exits.
pub fn run_app<A>(config: Config) -> iced::Result
where
    A: HostedApp + 'static,
    A::Message: Send + 'static,
    for<'a> A::View<'a>: Into<Element<'a, A::Message>> + 'a,
{
    let args = StartArgs::parse();
    if args.headless {
        let mut history = initial_history(&config, &args);
        let mut app = A::create();
        app.visit_and_flush(&mut history);
        println!(
            "resolved {}",
            app.location().unwrap_or_else(|| history.current_path())
        );
        println!(
            "history cursor {}/{} entries",
            history.cursor() + 1,
            history.entries().len()
        );
        if let Some(error) = history.last_save_error() {
            eprintln!("ledger history warning: {error}");
        }
        return Ok(());
    }

    let title = config.title.clone();
    let window = iced::window::Settings {
        size: iced::Size::new(config.window_width, config.window_height),
        ..Default::default()
    };
    let fonts = config.fonts.clone();
    let default_font = config.default_font;
    let boot_config = config;
    let mut application = iced::application(
        move || boot::<A>(boot_config.clone()),
        update::<A>,
        view::<A>,
    )
    .title(move |_: &State<A>| title.clone())
    .window(window)
    .subscription(subscription::<A>);
    for font in fonts {
        application = application.font(font);
    }
    if let Some(font) = default_font {
        application = application.default_font(font);
    }
    application.run()
}

struct State<A: HostedApp> {
    app: A,
    history: PersistentHistory,
}

fn boot<A>(config: Config) -> (State<A>, Task<A::Message>)
where
    A: HostedApp,
{
    let args = StartArgs::parse();
    let mut history = initial_history(&config, &args);
    let mut app = A::create();
    app.visit_and_flush(&mut history);
    let tasks = app.take_pending_tasks();
    (State { app, history }, tasks)
}

fn update<A>(state: &mut State<A>, message: A::Message) -> Task<A::Message>
where
    A: HostedApp,
{
    match state.app.update_with_effects(message) {
        Ok(effects) => {
            let (task, _subscriptions) = effects.into_parts();
            state.app.flush_history(&mut state.history);
            let mut tasks = task;
            for event in state.history.take_events() {
                state.app.handle_history_event(&event);
                state.app.flush_history(&mut state.history);
                let pending = state.app.take_pending_tasks();
                if pending.units() > 0 {
                    tasks = Task::batch([tasks, pending]);
                }
            }
            if let Some(error) = state.history.last_save_error() {
                eprintln!("ledger history warning: {error}");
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

/// Run a low-level iced application with this driver's configuration.
///
/// The `history_file` field is used only by [`run_app`]; this helper takes
/// care of the title, window size, and fonts.
pub fn run<State, Message, Boot, Update, View>(
    config: Config,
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

/// Run a low-level iced application with a state-derived subscription and this
/// driver's configuration.
pub fn run_with_subscription<State, Message, Boot, Update, View, SubscriptionFn>(
    config: Config,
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
    let Config {
        title,
        window_width,
        window_height,
        history_file: _,
        fonts,
        default_font,
    } = config;
    let window = iced::window::Settings {
        size: iced::Size::new(window_width, window_height),
        ..Default::default()
    };
    let mut application = iced::application(boot, update, view)
        .title(move |_: &State| title.clone())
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
