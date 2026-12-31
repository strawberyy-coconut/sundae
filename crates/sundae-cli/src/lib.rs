//! Target-agnostic Sundae bundle tool.
//!
//! This crate is both a library and the `sundae` binary. The library owns
//! argument parsing, target registration ([`TargetRegistry`]), dispatch
//! ([`execute`]), and report printing; it never imports or names a concrete
//! target and never runs applications, servers, or watchers. Callers register
//! the [`Target`] implementations they link (the `sundae` bin registers the
//! built-in native and web targets).
//!
//! Commands:
//! - `sundae bundle [--target <name>] [--release] [--manifest-path <Cargo.toml>] [--output-dir <dir>]`
//! - `sundae targets`
//! - `sundae --help` / `sundae --version`

#![forbid(unsafe_code)]

use std::fmt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use sundae_target::{
    BundleArtifacts, BundleRequest, CompileTargetRequirement, Logger, Profile, Target, TargetError,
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

impl From<TargetError> for CliError {
    fn from(error: TargetError) -> Self {
        let mut cli = Self::new(error.message());
        if let Some(help) = error.help_text() {
            cli = cli.with_help(help);
        }
        cli
    }
}

/// A registry of targets available to the CLI.
///
/// Built-in and third-party targets are registered by the caller; the generic
/// library code never imports a concrete target.
#[derive(Default)]
pub struct TargetRegistry {
    targets: Vec<Box<dyn Target>>,
}

impl TargetRegistry {
    /// Create an empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a target implementation.
    pub fn register(&mut self, target: Box<dyn Target>) {
        self.targets
            .retain(|existing| existing.name() != target.name());
        self.targets.push(target);
    }

    /// Look up a target by name.
    pub fn get(&self, name: &str) -> Option<&dyn Target> {
        self.targets
            .iter()
            .find(|target| target.name() == name)
            .map(Box::as_ref)
    }

    /// Registered target names in registration order.
    pub fn names(&self) -> Vec<&'static str> {
        self.targets.iter().map(|target| target.name()).collect()
    }

    /// Number of registered targets.
    pub fn len(&self) -> usize {
        self.targets.len()
    }

    /// Whether the registry is empty.
    pub fn is_empty(&self) -> bool {
        self.targets.is_empty()
    }

    fn only(&self) -> Option<&dyn Target> {
        if self.targets.len() == 1 {
            self.targets.first().map(Box::as_ref)
        } else {
            None
        }
    }
}

/// A successful bundle report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BundleReport {
    /// Selected target name.
    pub target: String,
    /// Requested profile.
    pub profile: Profile,
    /// Artifacts reported by the target.
    pub artifacts: BundleArtifacts,
    /// Log messages emitted by the target.
    pub logs: Vec<String>,
}

/// The result of executing one CLI invocation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Execution {
    /// Help text.
    Help(String),
    /// Version text.
    Version(String),
    /// Registered target names.
    Targets(Vec<&'static str>),
    /// A completed bundle.
    Bundle(BundleReport),
}

/// Execute CLI arguments against a caller-provided registry.
pub fn execute(args: &[String], registry: &TargetRegistry) -> Result<Execution, CliError> {
    let Some(command) = args.first() else {
        return Ok(Execution::Help(help_text()));
    };
    match command.as_str() {
        "--help" | "-h" | "help" => Ok(Execution::Help(help_text())),
        "--version" | "-V" | "version" => Ok(Execution::Version(format!(
            "sundae {}",
            env!("CARGO_PKG_VERSION")
        ))),
        "targets" => {
            if args.len() > 1 {
                return Err(CliError::new("`sundae targets` takes no arguments"));
            }
            Ok(Execution::Targets(registry.names()))
        }
        "bundle" => run_bundle(&args[1..], registry),
        other => Err(CliError::new(format!("unknown command `{other}`"))
            .with_help("run `sundae --help` to see available commands")),
    }
}

/// Parse the process arguments, execute, print the report, and map failures to
/// an exit code.
pub fn run_and_print(registry: &TargetRegistry) -> ExitCode {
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
        Execution::Targets(names) => {
            if names.is_empty() {
                println!("No targets registered");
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
            println!("Bundled `{}` ({})", report.target, report.profile);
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
    target: Option<String>,
    profile: Profile,
    manifest_path: PathBuf,
    output_dir: Option<PathBuf>,
}

fn run_bundle(args: &[String], registry: &TargetRegistry) -> Result<Execution, CliError> {
    let options = parse_bundle_args(args)?;
    let target = match &options.target {
        Some(name) => registry.get(name).ok_or_else(|| {
            CliError::new(format!("unknown target `{name}`")).with_help(format!(
                "registered targets: {}",
                if registry.is_empty() {
                    "(none)".to_owned()
                } else {
                    registry.names().join(", ")
                }
            ))
        })?,
        None => registry.only().ok_or_else(|| {
            CliError::new("multiple targets are registered; select one with --target <name>")
                .with_help(format!(
                    "registered targets: {}",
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
        None => app_root.join("dist").join(target.name()),
    };
    let request = BundleRequest::new(
        target.name(),
        &app_root,
        &output_dir,
        &manifest_path,
        options.profile,
    );
    let request = match target.compile_target() {
        CompileTargetRequirement::Host => request,
        CompileTargetRequirement::Exact(triple) => request.with_compile_target(triple),
    };
    validate_compile_target(target, &request)?;
    target.validate(&request)?;

    let mut logger = CliLogger::default();
    let artifacts = target.bundle(&request, &mut logger)?;
    Ok(Execution::Bundle(BundleReport {
        target: target.name().to_owned(),
        profile: options.profile,
        artifacts,
        logs: logger.records,
    }))
}

fn parse_bundle_args(args: &[String]) -> Result<BundleOptions, CliError> {
    let mut options = BundleOptions {
        target: None,
        profile: Profile::Debug,
        manifest_path: PathBuf::from("Cargo.toml"),
        output_dir: None,
    };
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--target" => {
                let value = flag_value(args, &mut index, "--target")?;
                options.target = Some(value);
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
    "sundae - target-agnostic bundle tool\n\nUsage:\n  sundae bundle [--target <name>] [--release] [--manifest-path <Cargo.toml>] [--output-dir <dir>]\n  sundae targets\n  sundae --help | --version\n".to_owned()
}
