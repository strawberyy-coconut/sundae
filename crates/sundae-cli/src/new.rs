use std::fs;
use std::path::{Path, PathBuf};

use crate::CliError;

/// Starter project templates supported by `sundae new`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Template {
    /// Vanilla-only starter.
    Vanilla,
    /// Starter configured for both vanilla and web targets.
    VanillaWeb,
}

impl Template {
    /// Parse a template name from the CLI.
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "vanilla" => Some(Self::Vanilla),
            "vanilla-web" | "vanilla_web" => Some(Self::VanillaWeb),
            _ => None,
        }
    }

    /// The canonical template name.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Vanilla => "vanilla",
            Self::VanillaWeb => "vanilla-web",
        }
    }
}

/// Options for creating a new project.
#[derive(Clone, Debug)]
pub struct NewOptions {
    /// Directory where the project should be created.
    pub path: PathBuf,
    /// Starter template.
    pub template: Template,
    /// Optional Cargo package/binary name (defaults to the directory name).
    pub name: Option<String>,
    /// Optional local path to the `sundae` facade crate.
    pub sundae_path: Option<PathBuf>,
    /// Optional local path to the `sundae-vanilla-target` target crate.
    pub sundae_vanilla_target_path: Option<PathBuf>,
    /// Optional local path to the `sundae-web-target` target crate.
    pub sundae_web_target_path: Option<PathBuf>,
}

impl NewOptions {
    /// Create options with the vanilla template and default dependency spec.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            template: Template::Vanilla,
            name: None,
            sundae_path: std::env::var_os("SUNDAE_FACADE_PATH").map(PathBuf::from),
            sundae_vanilla_target_path: std::env::var_os("SUNDAE_VANILLA_TARGET_PATH")
                .map(PathBuf::from),
            sundae_web_target_path: std::env::var_os("SUNDAE_WEB_TARGET_PATH").map(PathBuf::from),
        }
    }
}

/// Summary of a created project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewReport {
    /// Project root directory.
    pub root: PathBuf,
    /// Cargo package name.
    pub package_name: String,
    /// Template used.
    pub template: Template,
    /// Files written, relative to the project root.
    pub files: Vec<PathBuf>,
}

/// Create a new starter project.
pub fn create_project(options: &NewOptions) -> Result<NewReport, CliError> {
    if options.path.as_os_str().is_empty() {
        return Err(CliError::new("project path must not be empty"));
    }
    if options.path.exists() {
        if !options.path.is_dir() {
            return Err(CliError::new(format!(
                "`{}` already exists and is not a directory",
                options.path.display()
            )));
        }
        let mut entries = fs::read_dir(&options.path).map_err(|error| {
            CliError::new(format!(
                "could not inspect `{}`: {error}",
                options.path.display()
            ))
        })?;
        if entries.next().is_some() {
            return Err(CliError::new(format!(
                "directory `{}` already exists and is not empty",
                options.path.display()
            )));
        }
    }
    let package_name = resolve_package_name(options)?;
    fs::create_dir_all(&options.path).map_err(|error| {
        CliError::new(format!(
            "could not create project directory `{}`: {error}",
            options.path.display()
        ))
    })?;

    let dependency = sundae_dependency(options);
    let native_dependency = sundae_vanilla_target_dependency(options);
    let web_dependency = sundae_web_target_dependency(options);
    let cargo_toml = format!(
        "[package]\nname = \"{package_name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\n{dependency}\n\n[target.'cfg(not(target_arch = \"wasm32\"))'.dependencies]\n{native_dependency}\n\n[target.'cfg(target_arch = \"wasm32\")'.dependencies]\n{web_dependency}\nwasm-bindgen = \"0.2\"\n"
    );
    let manifest = format!(
        "[app]\nassets = \"assets\"\n\n[target.vanilla]\nwindow_title = \"{title}\"\n{web}",
        title = display_title(&package_name),
        web = match options.template {
            Template::Vanilla => String::new(),
            Template::VanillaWeb =>
                "\n[target.web]\ntitle = \"".to_owned()
                    + &display_title(&package_name)
                    + "\"\npublic_path = \"/\"\n",
        }
    );
    let main_rs = r#"mod routes;

#[cfg(not(target_arch = "wasm32"))]
fn main() -> sundae_vanilla_target::iced::Result {
    sundae_vanilla_target::run_app::<routes::App>()
}

#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(target_arch = "wasm32")]
#[sundae_web_target::wasm_bindgen(start)]
pub fn start() {
    let _ = sundae_web_target::run_app::<routes::App>();
}
"#;
    let routes_rs = r#"#![allow(dead_code)]

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shared {
    pub counter: counter::State,
}

pub mod counter {
    use sundae::{Cmd, Extractor, FromRef, HasShared};

    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct State {
        pub count: u32,
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum Message {
        Increment,
    }

    pub fn update(state: &mut State, message: Message) -> Cmd<Message> {
        match message {
            Message::Increment => state.count += 1,
        }
        Cmd::none()
    }

    pub fn subscriptions(
        _state: &State,
    ) -> sundae::Subscription<Message> {
        sundae::Subscription::none()
    }

    #[derive(Clone, Copy)]
    pub struct View<'a>(&'a State);

    impl View<'_> {
        pub fn count(&self) -> u32 {
            self.0.count
        }
    }

    impl<'a> FromRef<'a, super::Shared> for View<'a> {
        fn from_ref(shared: &'a super::Shared) -> Self {
            Self(&shared.counter)
        }
    }

    impl<'a, C: HasShared<Shared = super::Shared>> Extractor<'a, C> for View<'a> {
        fn extract(context: &'a C) -> Self {
            Self::from_ref(context.shared())
        }
    }
}

pub mod shell {
    use sundae::{Cmd, LayoutOwner, Length, Theme, View, column, container, heading};

    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct Shell {
        pub title: String,
    }

    pub struct ShellView<'a> {
        title: &'a str,
    }

    impl ShellView<'_> {
        pub fn title(&self) -> &str {
            self.title
        }
    }

    impl LayoutOwner for Shell {
        type Message = Message;
        type View<'a> = ShellView<'a>;

        fn view<'a>(state: &'a Self) -> Self::View<'a> {
            ShellView { title: &state.title }
        }
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum Message {
        Noop,
    }

    pub fn init() -> (Shell, Cmd<Message>) {
        (
            Shell {
                title: "Sundae".to_owned(),
            },
            Cmd::none(),
        )
    }

    pub fn update(_state: &mut Shell, _message: Message) -> Cmd<Message> {
        Cmd::none()
    }

    pub fn subscriptions(
        _layout: &Shell,
    ) -> sundae::Subscription<Message> {
        sundae::Subscription::none()
    }

    pub fn view<M>(
        layout: &Shell,
        outlet: View<M>,
    ) -> View<M>
    where
        M: From<Message> + Clone + 'static,
    {
        let theme = Theme::light();
        let header: View<M> = heading(&theme, layout.title.clone()).into();
        let body: View<M> = container(&theme, outlet)
            .padding(theme.spacing.lg)
            .into();
        let content: View<M> = column([header, body])
            .spacing(theme.spacing.md)
            .padding(theme.spacing.lg)
            .into();
        container(&theme, content)
            .background(theme.palette.background)
            .text_color(theme.palette.text)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }
}

pub mod home {
    use sundae::{Capabilities, Cmd, Task, Theme, View, button, column, text};

    use super::counter;

    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct Page {
        pub local_clicks: u32,
        pub started_at: u64,
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum Message {
        LocalClick,
        SharedClick,
        Save,
        Saved,
    }

    pub fn init(capabilities: Capabilities) -> (Page, Cmd<Message>) {
        (
            Page {
                local_clicks: 0,
                started_at: capabilities.clock().now_millis(),
            },
            Cmd::none(),
        )
    }

    pub fn update(
        state: &mut Page,
        message: Message,
        capabilities: Capabilities,
    ) -> Cmd<Message> {
        match message {
            Message::LocalClick => state.local_clicks += 1,
            Message::SharedClick => return Cmd::send(super::counter::Message::Increment),
            Message::Save => {
                let storage = capabilities.storage();
                let value = state.local_clicks.to_string().into_bytes();
                return Cmd::task(Task::future(async move {
                    let _ = storage.set("starter/local_clicks".to_owned(), value).await;
                    Message::Saved
                }));
            }
            Message::Saved => {}
        }
        Cmd::none()
    }

    pub fn subscriptions(
        _page: &Page,
    ) -> sundae::Subscription<Message> {
        sundae::Subscription::none()
    }

    pub fn view(page: &Page, counter: counter::View) -> View<Message> {
        let theme = Theme::light();
        let local: View<Message> = text(
            &theme,
            format!("Page counter: {}", page.local_clicks),
        )
        .into();
        let local_button: View<Message> =
            button(&theme, text(&theme, "Page +1"))
                .on_press(Message::LocalClick)
                .into();
        let shared: View<Message> = text(
            &theme,
            format!("Shared counter: {}", counter.count()),
        )
        .into();
        let shared_button: View<Message> =
            button(&theme, text(&theme, "Shared +1"))
                .on_press(Message::SharedClick)
                .into();
        let save_button: View<Message> =
            button(&theme, text(&theme, "Save"))
                .on_press(Message::Save)
                .into();
        column([
            local,
            local_button,
            shared,
            shared_button,
            save_button,
        ])
        .spacing(theme.spacing.sm)
        .into()
    }
}

sundae::routes! {
    shared = Shared;
    domain counter = counter;

    layout shell::Shell {
        "/" => home::Page,
    }
}
"#;
    let readme = format!(
        "# {title}\n\nGenerated by `sundae new` with the `{template}` template.\n\n```sh\nsundae build\nsundae dev\n```\n",
        title = display_title(&package_name),
        template = options.template.as_str()
    );

    let files = [
        ("Cargo.toml", cargo_toml),
        ("sundae.toml", manifest),
        ("src/main.rs", main_rs.to_owned()),
        ("src/routes.rs", routes_rs.to_owned()),
        (
            "assets/README.txt",
            "Place application assets under this directory.\n".to_owned(),
        ),
        ("README.md", readme),
        (".gitignore", "/target\n/dist\n".to_owned()),
    ];

    let mut written = Vec::with_capacity(files.len());
    for (relative, content) in files {
        let path = options.path.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| {
                CliError::new(format!(
                    "could not create directory `{}`: {error}",
                    parent.display()
                ))
            })?;
        }
        fs::write(&path, content).map_err(|error| {
            CliError::new(format!("could not write `{}`: {error}", path.display()))
        })?;
        written.push(PathBuf::from(relative));
    }

    Ok(NewReport {
        root: options.path.clone(),
        package_name,
        template: options.template,
        files: written,
    })
}

fn display_title(package_name: &str) -> String {
    package_name.replace(['_', '-'], " ")
}

fn resolve_package_name(options: &NewOptions) -> Result<String, CliError> {
    if let Some(name) = &options.name {
        validate_package_name(name)?;
        return Ok(name.clone());
    }
    let raw = options
        .path
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .ok_or_else(|| CliError::new("could not derive a package name from the project path"))?;
    let mut name: String = raw
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '-' | '_') {
                character.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    if name.is_empty() {
        name.push_str("app");
    }
    if name.starts_with(|character: char| character.is_ascii_digit()) {
        name = format!("app_{name}");
    }
    validate_package_name(&name)?;
    Ok(name)
}

fn validate_package_name(name: &str) -> Result<(), CliError> {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return Err(CliError::new("package name must not be empty"));
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return Err(CliError::new(format!(
            "invalid package name `{name}`: must start with a letter or `_`"
        )));
    }
    if !chars.all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_')) {
        return Err(CliError::new(format!(
            "invalid package name `{name}`: only ASCII letters, digits, `-`, and `_` are allowed"
        )));
    }
    Ok(())
}

fn sundae_dependency(options: &NewOptions) -> String {
    match &options.sundae_path {
        Some(path) => {
            let absolute = fs::canonicalize(path).unwrap_or_else(|_| path.clone());
            let escaped = toml_escape(&absolute.to_string_lossy());
            format!("sundae = {{ path = \"{escaped}\" }}")
        }
        None => "sundae = { version = \"0.1.0\" }".to_owned(),
    }
}

fn sundae_vanilla_target_dependency(options: &NewOptions) -> String {
    let path = options.sundae_vanilla_target_path.clone().or_else(|| {
        let facade = options.sundae_path.as_ref()?;
        Some(facade.parent()?.join("sundae-targets").join("vanilla"))
    });
    match path {
        Some(path) => {
            let absolute = fs::canonicalize(&path).unwrap_or(path);
            let escaped = toml_escape(&absolute.to_string_lossy());
            format!("sundae-vanilla-target = {{ path = \"{escaped}\" }}")
        }
        None => "sundae-vanilla-target = { version = \"0.1.0\" }".to_owned(),
    }
}

fn sundae_web_target_dependency(options: &NewOptions) -> String {
    let path = options.sundae_web_target_path.clone().or_else(|| {
        let facade = options.sundae_path.as_ref()?;
        Some(facade.parent()?.join("sundae-targets").join("web"))
    });
    match path {
        Some(path) => {
            let absolute = fs::canonicalize(&path).unwrap_or(path);
            let escaped = toml_escape(&absolute.to_string_lossy());
            format!("sundae-web-target = {{ path = \"{escaped}\" }}")
        }
        None => "sundae-web-target = { version = \"0.1.0\" }".to_owned(),
    }
}

fn toml_escape(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Return whether `path` is an empty or missing target directory.
pub fn is_creatable_dir(path: &Path) -> bool {
    !path.exists()
        || (path.is_dir() && fs::read_dir(path).is_ok_and(|mut entries| entries.next().is_none()))
}
