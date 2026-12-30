//! The `sundae` command-line orchestrator.
//!
//! The library is a thin coordinator over [`sundae_target::Target`]
//! implementations: it parses project configuration, validates the selected
//! target's options and compile target before invoking Cargo, and delegates
//! build and dev work to the target. Applications can register linked targets
//! through [`TargetRegistry`] and reuse the same orchestration.

#![forbid(unsafe_code)]

mod external;
pub mod new;

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use sundae_build::{Config, ConfigError};
use sundae_target::{
    Artifacts, BuildCtx, BuildRequest, CaptureLogger, CompileTargetRequirement, DevCtx, DevSession,
    LogRecord, Target, TargetError, ValidationError, validate_target,
};
use sundae_vanilla_target::NativeTarget;
use sundae_web_target::WebTarget;

pub use external::{ExternalTarget, find_external_program};
pub use new::{NewOptions, NewReport, Template, create_project};
pub use sundae_target::Profile;

/// A CLI diagnostic.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CliError {
    message: String,
    help: Option<String>,
}

impl CliError {
    /// Create a CLI error with a concise message.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            help: None,
        }
    }

    /// Attach a help line.
    pub fn with_help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }

    /// The primary message.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// The optional help line.
    pub fn help_text(&self) -> Option<&str> {
        self.help.as_deref()
    }
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "error: {}", self.message)?;
        if let Some(help) = &self.help {
            write!(f, "\n  help: {help}")?;
        }
        Ok(())
    }
}

impl std::error::Error for CliError {}

impl From<TargetError> for CliError {
    fn from(error: TargetError) -> Self {
        let mut cli = Self::new(error.message());
        if let Some(help) = error.help_text() {
            cli = cli.with_help(help);
        }
        cli
    }
}

impl From<ValidationError> for CliError {
    fn from(error: ValidationError) -> Self {
        Self::new(error.to_string())
    }
}

impl From<ConfigError> for CliError {
    fn from(error: ConfigError) -> Self {
        Self::new(error.to_string())
    }
}

/// A registry of delivery targets available to the CLI.
#[derive(Default)]
pub struct TargetRegistry {
    targets: BTreeMap<String, Box<dyn Target>>,
    external_search_paths: Vec<PathBuf>,
}

impl TargetRegistry {
    /// Create an empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Create a registry containing the built-in vanilla and web targets.
    pub fn builtin() -> Self {
        let mut registry = Self::new();
        registry.register(Box::new(NativeTarget::new()));
        registry.register(Box::new(WebTarget::new()));
        registry
    }

    /// Restrict external `sundae-target-<name>` discovery to these directories.
    ///
    /// An empty list uses the process `PATH`.
    pub fn with_external_search_paths(
        mut self,
        paths: impl IntoIterator<Item = impl Into<PathBuf>>,
    ) -> Self {
        self.external_search_paths = paths.into_iter().map(Into::into).collect();
        self
    }

    /// Directories searched for external target executables.
    pub fn external_search_paths(&self) -> &[PathBuf] {
        &self.external_search_paths
    }

    /// Register or replace a target by its name.
    pub fn register(&mut self, target: Box<dyn Target>) {
        self.targets.insert(target.name().to_owned(), target);
    }

    /// Look up a target by name.
    pub fn target(&self, name: &str) -> Option<&dyn Target> {
        self.targets.get(name).map(|target| target.as_ref())
    }

    /// Registered target names in sorted order.
    pub fn names(&self) -> Vec<&str> {
        self.targets.keys().map(String::as_str).collect()
    }
}

/// The result of a successful build command.
#[derive(Debug)]
pub struct BuildReport {
    /// Target name.
    pub target: String,
    /// Build profile.
    pub profile: Profile,
    /// Produced artifacts.
    pub artifacts: Artifacts,
    /// Target log records emitted during the build.
    pub logs: Vec<LogRecord>,
}

/// The result of a successful dev command.
#[derive(Debug)]
pub struct DevReport {
    /// Target name.
    pub target: String,
    /// Build profile.
    pub profile: Profile,
    /// Live development session; stop it or drop it to clean up.
    pub session: DevSession,
    /// Target log records emitted while starting the session.
    pub logs: Vec<LogRecord>,
}

/// The result of executing one CLI command.
#[derive(Debug)]
pub enum Execution {
    /// Project scaffolding completed.
    New(NewReport),
    /// A target build completed.
    Build(BuildReport),
    /// A development session started.
    Dev(DevReport),
    /// Help text should be printed.
    Help(String),
    /// Version text should be printed.
    Version(String),
}

/// Execute CLI arguments using the built-in target registry.
pub fn execute(args: &[String]) -> Result<Execution, CliError> {
    execute_with_registry(args, &TargetRegistry::builtin())
}

/// Execute CLI arguments with a caller-provided target registry.
pub fn execute_with_registry(
    args: &[String],
    registry: &TargetRegistry,
) -> Result<Execution, CliError> {
    let Some(command) = args.first() else {
        return Ok(Execution::Help(help_text()));
    };
    match command.as_str() {
        "--help" | "-h" | "help" => Ok(Execution::Help(help_text())),
        "--version" | "-V" | "version" => Ok(Execution::Version(format!(
            "sundae {}",
            env!("CARGO_PKG_VERSION")
        ))),
        "new" => parse_new(&args[1..]),
        "build" => run_build_or_dev(&args[1..], false, registry),
        "dev" => run_build_or_dev(&args[1..], true, registry),
        other => Err(CliError::new(format!("unknown command `{other}`"))
            .with_help("run `sundae --help` to see available commands")),
    }
}

fn parse_new(args: &[String]) -> Result<Execution, CliError> {
    let mut path: Option<PathBuf> = None;
    let mut template = Template::Vanilla;
    let mut name: Option<String> = None;
    let mut sundae_path: Option<PathBuf> = None;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--template" => {
                let value = flag_value(args, &mut index, "--template")?;
                template = Template::parse(value).ok_or_else(|| {
                    CliError::new(format!("unknown template `{value}`"))
                        .with_help("use `vanilla` or `vanilla-web`")
                })?;
            }
            "--name" => {
                name = Some(flag_value(args, &mut index, "--name")?.to_owned());
            }
            "--sundae-path" => {
                sundae_path = Some(PathBuf::from(flag_value(
                    args,
                    &mut index,
                    "--sundae-path",
                )?));
            }
            value if value.starts_with('-') => {
                return Err(CliError::new(format!("unknown option `{value}`"))
                    .with_help("usage: sundae new <path> [--template vanilla|vanilla-web] [--name <package>]"));
            }
            value => {
                if path.is_some() {
                    return Err(CliError::new(format!(
                        "unexpected extra argument `{value}`; `sundae new` takes one path"
                    )));
                }
                path = Some(PathBuf::from(value));
            }
        }
        index += 1;
    }
    let path = path.ok_or_else(|| {
        CliError::new("`sundae new` requires a project path")
            .with_help("usage: sundae new <path> [--template vanilla|vanilla-web]")
    })?;
    let mut options = NewOptions::new(path);
    options.template = template;
    options.name = name;
    if sundae_path.is_some() {
        options.sundae_path = sundae_path;
    }
    create_project(&options).map(Execution::New)
}

#[derive(Debug, Default)]
struct CommonOptions {
    target: Option<String>,
    release: bool,
    manifest_path: Option<PathBuf>,
    output_dir: Option<PathBuf>,
    config_path: Option<PathBuf>,
}

fn parse_common(args: &[String], development: bool) -> Result<CommonOptions, CliError> {
    let mut options = CommonOptions::default();
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--target" => {
                options.target = Some(flag_value(args, &mut index, "--target")?.to_owned());
            }
            "--release" => options.release = true,
            "--manifest-path" => {
                options.manifest_path = Some(PathBuf::from(flag_value(
                    args,
                    &mut index,
                    "--manifest-path",
                )?));
            }
            "--output-dir" => {
                options.output_dir =
                    Some(PathBuf::from(flag_value(args, &mut index, "--output-dir")?));
            }
            "--config" => {
                options.config_path =
                    Some(PathBuf::from(flag_value(args, &mut index, "--config")?));
            }
            value if value.starts_with('-') => {
                let command = if development { "dev" } else { "build" };
                return Err(CliError::new(format!("unknown option `{value}`"))
                    .with_help(format!(
                        "usage: sundae {command} [--target <name>] [--release] [--manifest-path <Cargo.toml>] [--output-dir <dir>]"
                    )));
            }
            value => {
                return Err(CliError::new(format!(
                    "unexpected positional argument `{value}`"
                )));
            }
        }
        index += 1;
    }
    Ok(options)
}

fn flag_value<'a>(args: &'a [String], index: &mut usize, flag: &str) -> Result<&'a str, CliError> {
    *index += 1;
    args.get(*index)
        .map(String::as_str)
        .ok_or_else(|| CliError::new(format!("option `{flag}` requires a value")))
}

fn run_build_or_dev(
    args: &[String],
    development: bool,
    registry: &TargetRegistry,
) -> Result<Execution, CliError> {
    let common = parse_common(args, development)?;
    let target_name = common.target.unwrap_or_else(|| "vanilla".to_owned());
    let external_target: ExternalTarget;
    let target: &dyn Target = if let Some(target) = registry.target(&target_name) {
        target
    } else if let Some(program) =
        find_external_program(&target_name, registry.external_search_paths())
    {
        external_target = ExternalTarget::from_program(&target_name, program)?;
        &external_target
    } else {
        return Err(
            CliError::new(format!("unknown target `{target_name}`")).with_help(format!(
                "available targets: {}; install `sundae-target-{target_name}` on PATH for an external target",
                registry.names().join(", ")
            )),
        );
    };

    let manifest_path = match common.manifest_path {
        Some(path) => path,
        None => std::env::current_dir()
            .map_err(|error| CliError::new(format!("could not read current directory: {error}")))?
            .join("Cargo.toml"),
    };
    let manifest_path = std::fs::canonicalize(&manifest_path).map_err(|error| {
        CliError::new(format!(
            "could not open package manifest `{}`: {error}",
            manifest_path.display()
        ))
        .with_help("pass `--manifest-path <path/to/Cargo.toml>`")
    })?;
    let app_root = manifest_path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();
    let config_path = common
        .config_path
        .unwrap_or_else(|| app_root.join("sundae.toml"));
    let config_path = if config_path.is_relative() {
        std::env::current_dir()
            .map(|directory| directory.join(&config_path))
            .unwrap_or(config_path)
    } else {
        config_path
    };
    let config = if config_path.exists() {
        Config::from_path(&config_path)?
    } else {
        Config::parse("")?
    };

    let profile = if common.release {
        Profile::Release
    } else {
        Profile::Debug
    };
    let output_dir = match common.output_dir {
        Some(directory) if directory.is_relative() => app_root.join(directory),
        Some(directory) => directory,
        None => app_root.join("dist").join(&target_name),
    };
    let request = BuildRequest::new(
        &target_name,
        &app_root,
        &output_dir,
        &manifest_path,
        profile,
    );
    let request = match target.compile_target() {
        CompileTargetRequirement::Host => request,
        CompileTargetRequirement::Exact(triple) => request.with_compile_target(triple),
    };
    let options = validate_target(target, &request, config.target.get(&target_name))?;

    if development {
        let mut logger = CaptureLogger::new();
        let session = {
            let mut ctx = DevCtx::new(&request, &config, &options, &mut logger);
            target.dev(&mut ctx)?
        };
        let logs = logger.records().to_vec();
        Ok(Execution::Dev(DevReport {
            target: target_name,
            profile,
            session,
            logs,
        }))
    } else {
        let mut logger = CaptureLogger::new();
        let artifacts = {
            let mut ctx = BuildCtx::new(&request, &config, &options, &mut logger);
            target.build(&mut ctx)?
        };
        let logs = logger.records().to_vec();
        Ok(Execution::Build(BuildReport {
            target: target_name,
            profile,
            artifacts,
            logs,
        }))
    }
}

/// CLI help text.
pub fn help_text() -> String {
    format!(
        "sundae {}\n\nUsage:\n  sundae new <path> [--template vanilla|vanilla-web] [--name <package>] [--sundae-path <path>]\n  sundae build [--target <name>] [--release] [--manifest-path <Cargo.toml>] [--output-dir <dir>] [--config <sundae.toml>]\n  sundae dev [--target <name>] [--manifest-path <Cargo.toml>] [--output-dir <dir>] [--config <sundae.toml>]\n  sundae --help | --version\n",
        env!("CARGO_PKG_VERSION")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_help_version_and_unknown_commands() {
        assert!(matches!(execute(&[]).unwrap(), Execution::Help(_)));
        assert!(matches!(
            execute(&["--help".to_owned()]).unwrap(),
            Execution::Help(_)
        ));
        match execute(&["--version".to_owned()]).unwrap() {
            Execution::Version(text) => assert!(text.starts_with("sundae ")),
            _ => panic!("expected version"),
        }
        let error = execute(&["wat".to_owned()]).unwrap_err();
        assert!(error.message().contains("unknown command `wat`"));
        assert!(error.help_text().unwrap().contains("--help"));
    }

    #[test]
    fn rejects_unknown_target_and_bad_options() {
        let registry = TargetRegistry::builtin();
        let error = execute_with_registry(
            &[
                "build".to_owned(),
                "--target".to_owned(),
                "browser".to_owned(),
            ],
            &registry,
        )
        .unwrap_err();
        assert!(error.message().contains("unknown target `browser`"));
        assert!(error.help_text().unwrap().contains("vanilla, web"));

        let error = execute_with_registry(&["build".to_owned(), "--bogus".to_owned()], &registry)
            .unwrap_err();
        assert!(error.message().contains("unknown option `--bogus`"));

        let error = execute_with_registry(&["build".to_owned(), "--target".to_owned()], &registry)
            .unwrap_err();
        assert!(error.message().contains("requires a value"));
    }
}
