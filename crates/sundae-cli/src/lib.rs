//! Driver-agnostic Sundae bundle tool.
//!
//! This crate is both a library and the `sundae` binary. The library owns
//! argument parsing, driver registration ([`DriverRegistry`]), dispatch
//! ([`execute`]), and report printing; it never imports or names a concrete
//! driver and never runs applications, servers, or watchers. Callers register
//! the [`Driver`] implementations they link (the `sundae` bin registers the
//! built-in native and web drivers).
//!
//! Commands:
//! - `sundae bundle [--driver <name>] [--release] [--manifest-path <Cargo.toml>] [--output-dir <dir>]`
//! - `sundae drivers`
//! - `sundae --help` / `sundae --version`

#![forbid(unsafe_code)]

use std::fmt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use sundae_driver::{
    BundleArtifacts, BundleRequest, CompileTargetRequirement, Driver, DriverError, Logger, Profile,
    validate_compile_target,
};

/// A CLI diagnostic.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CliError {
    message: String,
    help: Option<String>,
}

impl CliError {
    /// Create an error with a concise message.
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

impl From<DriverError> for CliError {
    fn from(error: DriverError) -> Self {
        let mut cli = Self::new(error.message());
        if let Some(help) = error.help_text() {
            cli = cli.with_help(help);
        }
        cli
    }
}

/// A registry of drivers available to the CLI.
///
/// Built-in and third-party drivers are registered by the caller; the generic
/// library code never imports a concrete driver.
#[derive(Default)]
pub struct DriverRegistry {
    drivers: Vec<Box<dyn Driver>>,
}

impl DriverRegistry {
    /// Create an empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a driver implementation.
    pub fn register(&mut self, driver: Box<dyn Driver>) {
        self.drivers
            .retain(|existing| existing.name() != driver.name());
        self.drivers.push(driver);
    }

    /// Look up a driver by name.
    pub fn get(&self, name: &str) -> Option<&dyn Driver> {
        self.drivers
            .iter()
            .find(|driver| driver.name() == name)
            .map(Box::as_ref)
    }

    /// Registered driver names in registration order.
    pub fn names(&self) -> Vec<&'static str> {
        self.drivers.iter().map(|driver| driver.name()).collect()
    }

    /// Number of registered drivers.
    pub fn len(&self) -> usize {
        self.drivers.len()
    }

    /// Whether the registry is empty.
    pub fn is_empty(&self) -> bool {
        self.drivers.is_empty()
    }

    fn only(&self) -> Option<&dyn Driver> {
        if self.drivers.len() == 1 {
            self.drivers.first().map(Box::as_ref)
        } else {
            None
        }
    }
}

/// A successful bundle report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BundleReport {
    /// Selected driver name.
    pub driver: String,
    /// Requested profile.
    pub profile: Profile,
    /// Artifacts reported by the driver.
    pub artifacts: BundleArtifacts,
    /// Log messages emitted by the driver.
    pub logs: Vec<String>,
}

/// The result of executing one CLI invocation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Execution {
    /// Help text.
    Help(String),
    /// Version text.
    Version(String),
    /// Registered driver names.
    Drivers(Vec<&'static str>),
    /// A completed bundle.
    Bundle(BundleReport),
}

/// Execute CLI arguments against a caller-provided registry.
pub fn execute(args: &[String], registry: &DriverRegistry) -> Result<Execution, CliError> {
    let Some(command) = args.first() else {
        return Ok(Execution::Help(help_text()));
    };
    match command.as_str() {
        "--help" | "-h" | "help" => Ok(Execution::Help(help_text())),
        "--version" | "-V" | "version" => Ok(Execution::Version(format!(
            "sundae {}",
            env!("CARGO_PKG_VERSION")
        ))),
        "drivers" => {
            if args.len() > 1 {
                return Err(CliError::new("`sundae drivers` takes no arguments"));
            }
            Ok(Execution::Drivers(registry.names()))
        }
        "bundle" => run_bundle(&args[1..], registry),
        other => Err(CliError::new(format!("unknown command `{other}`"))
            .with_help("run `sundae --help` to see available commands")),
    }
}

/// Parse the process arguments, execute, print the report, and map failures to
/// an exit code.
pub fn run_and_print(registry: &DriverRegistry) -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match execute(&args, registry).and_then(print_execution) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn print_execution(execution: Execution) -> Result<(), CliError> {
    match execution {
        Execution::Help(text) | Execution::Version(text) => println!("{text}"),
        Execution::Drivers(names) => {
            if names.is_empty() {
                println!("No drivers registered");
            } else {
                for name in names {
                    println!("{name}");
                }
            }
        }
        Execution::Bundle(report) => {
            for line in &report.logs {
                println!("{line}");
            }
            println!("Bundled `{}` ({})", report.driver, report.profile);
            println!("  output: {}", report.artifacts.output_dir.display());
            for output in &report.artifacts.outputs {
                println!("  file: {}", output.display());
            }
        }
    }
    Ok(())
}

#[derive(Default)]
struct CliLogger {
    records: Vec<String>,
}

impl Logger for CliLogger {
    fn info(&mut self, message: &str) {
        self.records.push(message.to_owned());
    }

    fn warn(&mut self, message: &str) {
        self.records.push(format!("warning: {message}"));
    }

    fn error(&mut self, message: &str) {
        self.records.push(format!("error: {message}"));
    }
}

struct BundleOptions {
    driver: Option<String>,
    profile: Profile,
    manifest_path: PathBuf,
    output_dir: Option<PathBuf>,
}

fn run_bundle(args: &[String], registry: &DriverRegistry) -> Result<Execution, CliError> {
    let options = parse_bundle_args(args)?;
    let driver = match &options.driver {
        Some(name) => registry.get(name).ok_or_else(|| {
            CliError::new(format!("unknown driver `{name}`")).with_help(format!(
                "registered drivers: {}",
                if registry.is_empty() {
                    "(none)".to_owned()
                } else {
                    registry.names().join(", ")
                }
            ))
        })?,
        None => registry.only().ok_or_else(|| {
            CliError::new("multiple drivers are registered; select one with --driver <name>")
                .with_help(format!(
                    "registered drivers: {}",
                    registry.names().join(", ")
                ))
        })?,
    };

    let manifest_path = absolutize(&options.manifest_path)?;
    if !manifest_path.is_file() {
        return Err(CliError::new(format!(
            "could not find package manifest `{}`",
            manifest_path.display()
        ))
        .with_help("pass --manifest-path <path/to/Cargo.toml>"));
    }
    let app_root = manifest_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let output_dir = match options.output_dir {
        Some(directory) => absolutize(&directory)?,
        None => app_root.join("dist").join(driver.name()),
    };
    let request = BundleRequest::new(
        driver.name(),
        &app_root,
        &output_dir,
        &manifest_path,
        options.profile,
    );
    let request = match driver.compile_target() {
        CompileTargetRequirement::Host => request,
        CompileTargetRequirement::Exact(triple) => request.with_compile_target(triple),
    };
    validate_compile_target(driver, &request)?;
    driver.validate(&request)?;

    let mut logger = CliLogger::default();
    let artifacts = driver.bundle(&request, &mut logger)?;
    Ok(Execution::Bundle(BundleReport {
        driver: driver.name().to_owned(),
        profile: options.profile,
        artifacts,
        logs: logger.records,
    }))
}

fn parse_bundle_args(args: &[String]) -> Result<BundleOptions, CliError> {
    let mut options = BundleOptions {
        driver: None,
        profile: Profile::Debug,
        manifest_path: PathBuf::from("Cargo.toml"),
        output_dir: None,
    };
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--driver" => {
                let value = flag_value(args, &mut index, "--driver")?;
                options.driver = Some(value);
            }
            "--release" => options.profile = Profile::Release,
            "--manifest-path" => {
                let value = flag_value(args, &mut index, "--manifest-path")?;
                options.manifest_path = PathBuf::from(value);
            }
            "--output-dir" => {
                let value = flag_value(args, &mut index, "--output-dir")?;
                options.output_dir = Some(PathBuf::from(value));
            }
            other => {
                return Err(CliError::new(format!("unknown option `{other}`"))
                    .with_help("run `sundae --help` to see available options"));
            }
        }
        index += 1;
    }
    Ok(options)
}

fn flag_value(args: &[String], index: &mut usize, flag: &str) -> Result<String, CliError> {
    *index += 1;
    let value = args
        .get(*index)
        .ok_or_else(|| CliError::new(format!("`{flag}` requires a value")))?;
    if value.starts_with("--") {
        return Err(CliError::new(format!("`{flag}` requires a value")));
    }
    Ok(value.clone())
}

fn absolutize(path: &Path) -> Result<PathBuf, CliError> {
    if path.is_absolute() {
        Ok(path.to_path_buf())
    } else {
        std::env::current_dir()
            .map(|directory| directory.join(path))
            .map_err(|error| CliError::new(format!("could not read current directory: {error}")))
    }
}

/// CLI help text.
pub fn help_text() -> String {
    "sundae - bundle tool for Sundae apps\n\nUsage:\n  sundae bundle [--driver <name>] [--release] [--manifest-path <Cargo.toml>] [--output-dir <dir>]\n  sundae drivers\n  sundae --help | --version\n".to_owned()
}
