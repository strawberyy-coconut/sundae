use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread::{self, JoinHandle};
use std::time::Duration;

#[cfg(not(target_arch = "wasm32"))]
use command_group::CommandGroup;
use globset::{GlobBuilder, GlobMatcher};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use walkdir::WalkDir;

use crate::config::{Config, ConfigError, Hook};
use crate::plan::{HookPlan, PlanError, plan_for_target};

/// Environment variable carrying the selected target name.
pub const ENV_TARGET: &str = "SUNDAE_TARGET";
/// Environment variable carrying the selected profile.
pub const ENV_PROFILE: &str = "SUNDAE_PROFILE";
/// Environment variable carrying the output directory path.
pub const ENV_OUT_DIR: &str = "SUNDAE_OUT_DIR";
/// Environment variable carrying the package manifest path.
pub const ENV_MANIFEST_PATH: &str = "SUNDAE_MANIFEST_PATH";

const STDERR_TAIL_LINES: usize = 20;

/// Paths and environment values supplied to hook commands.
#[derive(Clone, Debug)]
pub struct HookContext {
    /// Application directory; hooks run with this as their working directory.
    pub app_root: PathBuf,
    /// Selected delivery target name.
    pub target: String,
    /// Build profile, such as `debug` or `release`.
    pub profile: String,
    /// Output directory exposed to hooks through `SUNDAE_OUT_DIR`.
    pub output_dir: PathBuf,
    /// Package manifest path exposed through `SUNDAE_MANIFEST_PATH`.
    pub manifest_path: PathBuf,
    /// Directory for stamps, manifests, and dependency metadata.
    pub state_dir: PathBuf,
}

impl HookContext {
    /// Create a context with the default state directory under `target/sundae-build`.
    pub fn new(
        app_root: impl Into<PathBuf>,
        target: impl Into<String>,
        profile: impl Into<String>,
        output_dir: impl Into<PathBuf>,
        manifest_path: impl Into<PathBuf>,
    ) -> Self {
        let app_root = app_root.into();
        Self {
            state_dir: app_root.join("target").join("sundae-build"),
            app_root,
            target: target.into(),
            profile: profile.into(),
            output_dir: output_dir.into(),
            manifest_path: manifest_path.into(),
        }
    }

    /// Override the state directory used for stamps and manifests.
    pub fn with_state_dir(mut self, state_dir: impl Into<PathBuf>) -> Self {
        self.state_dir = state_dir.into();
        self
    }

    fn apply_environment(&self, command: &mut Command) {
        command
            .current_dir(&self.app_root)
            .env(ENV_TARGET, &self.target)
            .env(ENV_PROFILE, &self.profile)
            .env(ENV_OUT_DIR, &self.output_dir)
            .env(ENV_MANIFEST_PATH, &self.manifest_path);
    }
}

/// Successful output of one hook run.
#[derive(Clone, Debug)]
pub struct HookOutcome {
    /// Hook name.
    pub name: String,
    /// Resolved declared output paths.
    pub outputs: Vec<PathBuf>,
    /// Captured stdout text.
    pub stdout: String,
    /// Captured stderr text.
    pub stderr: String,
    /// Whether the hook was skipped because its stamp was current.
    pub skipped: bool,
}

/// The result of running a hook plan.
#[derive(Clone, Debug, Default)]
pub struct HookRunReport {
    /// Outcomes in execution order.
    pub outcomes: Vec<HookOutcome>,
}

impl HookRunReport {
    /// Names of hooks that were skipped as unchanged.
    pub fn skipped(&self) -> Vec<&str> {
        self.outcomes
            .iter()
            .filter(|outcome| outcome.skipped)
            .map(|outcome| outcome.name.as_str())
            .collect()
    }

    /// Names of hooks that actually executed.
    pub fn executed(&self) -> Vec<&str> {
        self.outcomes
            .iter()
            .filter(|outcome| !outcome.skipped)
            .map(|outcome| outcome.name.as_str())
            .collect()
    }
}

/// A failure parsing, planning, or running hooks.
#[derive(Debug)]
pub enum HookError {
    /// A command could not be spawned.
    Spawn {
        hook: String,
        command: String,
        cwd: PathBuf,
        program: String,
        missing: bool,
        message: String,
    },
    /// A hook command exited unsuccessfully.
    Failed {
        hook: String,
        command: String,
        cwd: PathBuf,
        status: String,
        stderr_tail: Vec<String>,
    },
    /// A successful hook did not create a declared output.
    MissingOutput {
        hook: String,
        output: String,
        path: PathBuf,
    },
    /// A dev process was requested for a hook without a `dev` command.
    MissingDevCommand { hook: String },
    /// A dev hook process exited before becoming ready.
    DevExited { hook: String, status: String },
    /// A dev hook did not produce its declared outputs before the timeout.
    ReadinessTimeout {
        hook: String,
        outputs: Vec<String>,
        timeout: Duration,
    },
    /// A filesystem operation for a hook failed.
    Io {
        hook: String,
        operation: String,
        path: PathBuf,
        message: String,
    },
    /// A watch pattern could not be compiled.
    InvalidPattern {
        hook: String,
        pattern: String,
        message: String,
    },
}

impl fmt::Display for HookError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Spawn {
                hook,
                command,
                cwd,
                program,
                missing,
                message,
            } => {
                write!(
                    f,
                    "hook `{hook}` could not start `{command}` in `{}`",
                    cwd.display()
                )?;
                if *missing {
                    write!(f, ": command `{program}` was not found on PATH")
                } else {
                    write!(f, ": {message}")
                }
            }
            Self::Failed {
                hook,
                command,
                cwd,
                status,
                stderr_tail,
            } => {
                write!(
                    f,
                    "hook `{hook}` failed in `{}` with status {status}\n  command: {command}\n  last stderr lines:",
                    cwd.display()
                )?;
                if stderr_tail.is_empty() {
                    write!(f, "\n    (no stderr output)")
                } else {
                    for line in stderr_tail {
                        write!(f, "\n    {line}")?;
                    }
                    Ok(())
                }
            }
            Self::MissingOutput { hook, output, path } => write!(
                f,
                "hook `{hook}` succeeded but declared output `{output}` was not created at `{}`",
                path.display()
            ),
            Self::MissingDevCommand { hook } => {
                write!(
                    f,
                    "hook `{hook}` does not declare a long-running `dev` command"
                )
            }
            Self::DevExited { hook, status } => write!(
                f,
                "hook `{hook}` dev process exited before becoming ready (status {status})"
            ),
            Self::ReadinessTimeout {
                hook,
                outputs,
                timeout,
            } => write!(
                f,
                "hook `{hook}` outputs did not appear or change within {timeout:?}: {}",
                outputs.join(", ")
            ),
            Self::Io {
                hook,
                operation,
                path,
                message,
            } => write!(
                f,
                "hook `{hook}` failed to {operation} `{}`: {message}",
                path.display()
            ),
            Self::InvalidPattern {
                hook,
                pattern,
                message,
            } => write!(
                f,
                "hook `{hook}` has invalid watch pattern `{pattern}`: {message}"
            ),
        }
    }
}

impl std::error::Error for HookError {}

/// A failure preparing hooks for a build.
#[derive(Debug)]
pub enum BuildError {
    /// Invalid configuration.
    Config(ConfigError),
    /// Invalid hook ordering.
    Plan(PlanError),
    /// Hook execution failed.
    Hook(Box<HookError>),
    /// A build metadata file could not be read or written.
    Io {
        operation: String,
        path: PathBuf,
        message: String,
    },
}

impl fmt::Display for BuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Config(error) => error.fmt(f),
            Self::Plan(error) => error.fmt(f),
            Self::Hook(error) => error.fmt(f),
            Self::Io {
                operation,
                path,
                message,
            } => write!(f, "failed to {operation} `{}`: {message}", path.display()),
        }
    }
}

impl std::error::Error for BuildError {}

impl From<ConfigError> for BuildError {
    fn from(error: ConfigError) -> Self {
        Self::Config(error)
    }
}

impl From<PlanError> for BuildError {
    fn from(error: PlanError) -> Self {
        Self::Plan(error)
    }
}

impl From<HookError> for BuildError {
    fn from(error: HookError) -> Self {
        Self::Hook(Box::new(error))
    }
}

/// The generated hook output manifest.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HookManifest {
    /// Target the hooks were resolved for.
    pub target: String,
    /// Build profile the hooks were resolved for.
    pub profile: String,
    /// Successful hooks and their declared outputs.
    pub hooks: Vec<HookManifestEntry>,
}

/// One hook entry in [`HookManifest`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HookManifestEntry {
    /// Hook name.
    pub name: String,
    /// Declared output paths relative to the application root.
    pub outputs: Vec<String>,
}

/// Capture the current watched input files and their content hashes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InputSnapshot {
    /// Relative path to SHA-256 content hash.
    pub files: BTreeMap<String, String>,
}

impl InputSnapshot {
    /// Capture the watched input set for a hook.
    pub fn capture(hook: &Hook, context: &HookContext) -> Result<Self, HookError> {
        Ok(Self {
            files: collect_inputs(hook, context)?,
        })
    }

    /// Paths added, removed, or changed compared with `previous`.
    pub fn changed_paths(&self, previous: &Self) -> Vec<String> {
        let mut changed = BTreeSet::new();
        for (path, digest) in &self.files {
            if previous.files.get(path) != Some(digest) {
                changed.insert(path.clone());
            }
        }
        for path in previous.files.keys() {
            if !self.files.contains_key(path) {
                changed.insert(path.clone());
            }
        }
        changed.into_iter().collect()
    }

    /// Whether any watched input differs from `previous`.
    pub fn is_changed_since(&self, previous: &Self) -> bool {
        self.files != previous.files
    }
}

/// Run every hook in `plan` unconditionally and write the output manifest.
///
/// A hook's stamp is removed before it runs and written only after success and
/// output verification. The manifest is removed at the start and written only
/// after every hook succeeds, so a failed hook never leaves a current manifest.
pub fn run_hooks(plan: &HookPlan, context: &HookContext) -> Result<HookRunReport, HookError> {
    clear_manifest(context)?;
    let mut outcomes = Vec::with_capacity(plan.len());
    for hook in plan.hooks() {
        outcomes.push(run_single_hook(hook, context)?);
    }
    write_manifest(plan.hooks(), context)?;
    Ok(HookRunReport { outcomes })
}

/// Run only hooks whose inputs, outputs, or stamps require execution.
///
/// Hooks are evaluated in dependency order, so a consumer observes the outputs
/// produced by an earlier producer in the same run.
pub fn run_hooks_incremental(
    plan: &HookPlan,
    context: &HookContext,
) -> Result<HookRunReport, HookError> {
    clear_manifest(context)?;
    let mut outcomes = Vec::with_capacity(plan.len());
    for hook in plan.hooks() {
        if hook_needs_run(hook, context)? {
            outcomes.push(run_single_hook(hook, context)?);
        } else {
            outcomes.push(HookOutcome {
                name: hook.name.clone(),
                outputs: hook
                    .outputs
                    .iter()
                    .map(|output| context.app_root.join(output))
                    .collect(),
                stdout: String::new(),
                stderr: String::new(),
                skipped: true,
            });
        }
    }
    write_manifest(plan.hooks(), context)?;
    Ok(HookRunReport { outcomes })
}

/// Whether a hook needs to run according to its stamp and current outputs.
pub fn hook_needs_run(hook: &Hook, context: &HookContext) -> Result<bool, HookError> {
    let Some(stamp) = read_stamp(hook, context) else {
        return Ok(true);
    };
    if stamp.hook != hook.name
        || stamp.target != context.target
        || stamp.profile != context.profile
        || stamp.outputs != hook.outputs
    {
        return Ok(true);
    }
    for output in &hook.outputs {
        if fs::metadata(context.app_root.join(output)).is_err() {
            return Ok(true);
        }
    }
    let current = InputSnapshot::capture(hook, context)?;
    Ok(current.files != stamp.inputs)
}

/// Path of the generated hook manifest for a context.
pub fn hook_manifest_path(context: &HookContext) -> PathBuf {
    context.state_dir.join("hooks-manifest.json")
}

fn clear_manifest(context: &HookContext) -> Result<(), HookError> {
    let path = hook_manifest_path(context);
    match fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(HookError::Io {
            hook: "<manifest>".to_owned(),
            operation: "remove stale hook manifest".to_owned(),
            path,
            message: error.to_string(),
        }),
    }
}

fn write_manifest(hooks: &[Hook], context: &HookContext) -> Result<(), HookError> {
    let manifest = HookManifest {
        target: context.target.clone(),
        profile: context.profile.clone(),
        hooks: hooks
            .iter()
            .map(|hook| HookManifestEntry {
                name: hook.name.clone(),
                outputs: hook.outputs.clone(),
            })
            .collect(),
    };
    let path = hook_manifest_path(context);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| HookError::Io {
            hook: "<manifest>".to_owned(),
            operation: "create manifest directory".to_owned(),
            path: parent.to_path_buf(),
            message: error.to_string(),
        })?;
    }
    let json = serde_json::to_string_pretty(&manifest).map_err(|error| HookError::Io {
        hook: "<manifest>".to_owned(),
        operation: "encode hook manifest".to_owned(),
        path: path.clone(),
        message: error.to_string(),
    })?;
    fs::write(&path, json).map_err(|error| HookError::Io {
        hook: "<manifest>".to_owned(),
        operation: "write hook manifest".to_owned(),
        path,
        message: error.to_string(),
    })
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct HookStamp {
    hook: String,
    target: String,
    profile: String,
    outputs: Vec<String>,
    inputs: BTreeMap<String, String>,
}

fn stamp_path(hook: &Hook, context: &HookContext) -> PathBuf {
    let safe_name: String = hook
        .name
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '-' | '_') {
                character
            } else {
                '_'
            }
        })
        .collect();
    let suffix = &sha256_hex(hook.name.as_bytes())[..8];
    context
        .state_dir
        .join("stamps")
        .join(format!("{safe_name}-{suffix}.json"))
}

fn read_stamp(hook: &Hook, context: &HookContext) -> Option<HookStamp> {
    let source = fs::read_to_string(stamp_path(hook, context)).ok()?;
    serde_json::from_str(&source).ok()
}

fn write_stamp(
    hook: &Hook,
    context: &HookContext,
    inputs: BTreeMap<String, String>,
) -> Result<(), HookError> {
    let stamp = HookStamp {
        hook: hook.name.clone(),
        target: context.target.clone(),
        profile: context.profile.clone(),
        outputs: hook.outputs.clone(),
        inputs,
    };
    let path = stamp_path(hook, context);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| HookError::Io {
            hook: hook.name.clone(),
            operation: "create stamp directory".to_owned(),
            path: parent.to_path_buf(),
            message: error.to_string(),
        })?;
    }
    let json = serde_json::to_string_pretty(&stamp).map_err(|error| HookError::Io {
        hook: hook.name.clone(),
        operation: "encode hook stamp".to_owned(),
        path: path.clone(),
        message: error.to_string(),
    })?;
    fs::write(&path, json).map_err(|error| HookError::Io {
        hook: hook.name.clone(),
        operation: "write hook stamp".to_owned(),
        path,
        message: error.to_string(),
    })
}

pub(crate) struct ManagedChild {
    #[cfg(not(target_arch = "wasm32"))]
    child: command_group::GroupChild,
    #[cfg(target_arch = "wasm32")]
    child: std::process::Child,
}

impl ManagedChild {
    pub(crate) fn inner(&mut self) -> &mut std::process::Child {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.child.inner()
        }
        #[cfg(target_arch = "wasm32")]
        {
            &mut self.child
        }
    }

    pub(crate) fn id(&self) -> u32 {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.child.id()
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.child.id()
        }
    }

    pub(crate) fn kill(&mut self) -> std::io::Result<()> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.child.kill()
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.child.kill()
        }
    }

    pub(crate) fn wait(&mut self) -> std::io::Result<std::process::ExitStatus> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.child.wait()
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.child.wait()
        }
    }

    pub(crate) fn try_wait(&mut self) -> std::io::Result<Option<std::process::ExitStatus>> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.child.try_wait()
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.child.try_wait()
        }
    }
}

fn spawn_grouped(command: &mut Command) -> std::io::Result<ManagedChild> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        command.group_spawn().map(|child| ManagedChild { child })
    }
    #[cfg(target_arch = "wasm32")]
    {
        command.spawn().map(|child| ManagedChild { child })
    }
}

fn run_single_hook(hook: &Hook, context: &HookContext) -> Result<HookOutcome, HookError> {
    // Remove the previous successful stamp first so a failed run can never
    // leave stale outputs looking current.
    match fs::remove_file(stamp_path(hook, context)) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(HookError::Io {
                hook: hook.name.clone(),
                operation: "remove stale stamp".to_owned(),
                path: stamp_path(hook, context),
                message: error.to_string(),
            });
        }
    }

    ensure_output_parents(hook, context)?;
    let mut child = spawn_hook_command(hook, context, false)?;
    let (stdout, stderr) = {
        let inner = child.inner();
        (
            inner.stdout.take().expect("stdout is piped"),
            inner.stderr.take().expect("stderr is piped"),
        )
    };
    let stdout_thread = spawn_reader(stdout);
    let stderr_thread = spawn_reader(stderr);

    let status = child.inner().wait().map_err(|error| HookError::Io {
        hook: hook.name.clone(),
        operation: "wait for command".to_owned(),
        path: context.app_root.clone(),
        message: error.to_string(),
    })?;
    // Terminate the entire hook process group/job object, including any
    // background children left behind by the command.
    let _ = child.kill();
    let _ = child.wait();
    let stdout_bytes = stdout_thread.join().unwrap_or_default();
    let stderr_bytes = stderr_thread.join().unwrap_or_default();
    let stdout = String::from_utf8_lossy(&stdout_bytes).into_owned();
    let stderr = String::from_utf8_lossy(&stderr_bytes).into_owned();

    if !status.success() {
        return Err(HookError::Failed {
            hook: hook.name.clone(),
            command: command_string(hook.build_command()),
            cwd: context.app_root.clone(),
            status: format_status(&status),
            stderr_tail: tail_lines(&stderr, STDERR_TAIL_LINES),
        });
    }

    let mut outputs = Vec::with_capacity(hook.outputs.len());
    for output in &hook.outputs {
        let resolved = context.app_root.join(output);
        if fs::metadata(&resolved).is_err() {
            return Err(HookError::MissingOutput {
                hook: hook.name.clone(),
                output: output.clone(),
                path: resolved,
            });
        }
        outputs.push(resolved);
    }

    let inputs = collect_inputs(hook, context)?;
    write_stamp(hook, context, inputs)?;

    Ok(HookOutcome {
        name: hook.name.clone(),
        outputs,
        stdout,
        stderr,
        skipped: false,
    })
}

pub(crate) fn ensure_output_parents(hook: &Hook, context: &HookContext) -> Result<(), HookError> {
    for output in &hook.outputs {
        let resolved = context.app_root.join(output);
        if let Some(parent) = resolved.parent() {
            fs::create_dir_all(parent).map_err(|error| HookError::Io {
                hook: hook.name.clone(),
                operation: "create output parent directory".to_owned(),
                path: parent.to_path_buf(),
                message: error.to_string(),
            })?;
        }
    }
    Ok(())
}

pub(crate) fn spawn_hook_command(
    hook: &Hook,
    context: &HookContext,
    development: bool,
) -> Result<ManagedChild, HookError> {
    let args = if development {
        hook.dev_command()
            .ok_or_else(|| HookError::MissingDevCommand {
                hook: hook.name.clone(),
            })?
    } else {
        hook.build_command()
    };
    let displayed = command_string(args);
    let mut command = os_command(args, hook.shell);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    context.apply_environment(&mut command);

    spawn_grouped(&mut command).map_err(|error| {
        let program = if hook.shell {
            shell_program().to_owned()
        } else {
            args.first().cloned().unwrap_or_default()
        };
        let missing = error.kind() == std::io::ErrorKind::NotFound;
        HookError::Spawn {
            hook: hook.name.clone(),
            command: displayed,
            cwd: context.app_root.clone(),
            program,
            missing,
            message: error.to_string(),
        }
    })
}

fn os_command(args: &[String], shell: bool) -> Command {
    if shell {
        let mut command = Command::new(shell_program());
        command.arg(shell_flag()).arg(args.join(" "));
        command
    } else {
        let mut command = Command::new(&args[0]);
        command.args(&args[1..]);
        command
    }
}

#[cfg(unix)]
fn shell_program() -> &'static str {
    "sh"
}

#[cfg(unix)]
fn shell_flag() -> &'static str {
    "-c"
}

#[cfg(windows)]
fn shell_program() -> &'static str {
    "cmd"
}

#[cfg(windows)]
fn shell_flag() -> &'static str {
    "/C"
}

#[cfg(not(any(unix, windows)))]
fn shell_program() -> &'static str {
    "sh"
}

#[cfg(not(any(unix, windows)))]
fn shell_flag() -> &'static str {
    "-c"
}

fn command_string(args: &[String]) -> String {
    args.iter()
        .map(|argument| {
            if argument.is_empty() || argument.chars().any(char::is_whitespace) {
                format!("{argument:?}")
            } else {
                argument.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn format_status(status: &std::process::ExitStatus) -> String {
    match status.code() {
        Some(code) => code.to_string(),
        None => "terminated by signal".to_owned(),
    }
}

fn tail_lines(text: &str, limit: usize) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(limit)..]
        .iter()
        .map(|line| (*line).to_owned())
        .collect()
}

fn spawn_reader<R: Read + Send + 'static>(mut reader: R) -> JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut buffer = Vec::new();
        let _ = reader.read_to_end(&mut buffer);
        buffer
    })
}

fn collect_inputs(
    hook: &Hook,
    context: &HookContext,
) -> Result<BTreeMap<String, String>, HookError> {
    let mut matchers = Vec::with_capacity(hook.watch.len());
    for pattern in &hook.watch {
        let glob = GlobBuilder::new(pattern)
            .literal_separator(true)
            .build()
            .map_err(|error| HookError::InvalidPattern {
                hook: hook.name.clone(),
                pattern: pattern.clone(),
                message: error.to_string(),
            })?;
        matchers.push(glob.compile_matcher());
    }

    let mut inputs = BTreeMap::new();
    if matchers.is_empty() {
        return Ok(inputs);
    }

    let walker = WalkDir::new(&context.app_root)
        .into_iter()
        .filter_entry(|entry| {
            if !entry.file_type().is_dir() {
                return true;
            }
            !matches!(
                entry.file_name().to_str(),
                Some(".git" | "target" | "node_modules")
            )
        });

    for entry in walker {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                return Err(HookError::Io {
                    hook: hook.name.clone(),
                    operation: "walk watch inputs".to_owned(),
                    path: error
                        .path()
                        .map(Path::to_path_buf)
                        .unwrap_or_else(|| context.app_root.clone()),
                    message: error.to_string(),
                });
            }
        };
        if !entry.file_type().is_file() {
            continue;
        }
        let relative = entry
            .path()
            .strip_prefix(&context.app_root)
            .unwrap_or(entry.path())
            .to_string_lossy()
            .replace('\\', "/");
        if is_own_output(&relative, hook) || !matches_watch(&relative, &matchers) {
            continue;
        }
        let bytes = match fs::read(entry.path()) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(HookError::Io {
                    hook: hook.name.clone(),
                    operation: "read watched input".to_owned(),
                    path: entry.path().to_path_buf(),
                    message: error.to_string(),
                });
            }
        };
        inputs.insert(relative, sha256_hex(&bytes));
    }

    Ok(inputs)
}

fn is_own_output(relative: &str, hook: &Hook) -> bool {
    hook.outputs
        .iter()
        .any(|output| relative == output || relative.starts_with(&format!("{output}/")))
}

fn matches_watch(relative: &str, matchers: &[GlobMatcher]) -> bool {
    for matcher in matchers {
        if matcher.is_match(relative) {
            return true;
        }
        let mut end = 0;
        for (index, character) in relative.char_indices() {
            if character == '/' {
                end = index;
            }
            if end > 0 && matcher.is_match(&relative[..end]) {
                return true;
            }
        }
    }
    false
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut output = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(output, "{byte:02x}");
    }
    output
}

/// Result of the build-script pre-compile preparation stage.
#[derive(Debug)]
pub struct PreCompileReport {
    /// Hook outcomes from the incremental hook run.
    pub hook_report: HookRunReport,
    /// Paths Cargo should watch for changes.
    pub rerun_if_changed: Vec<PathBuf>,
    /// Path of the written pre-compile stamp.
    pub stamp_path: PathBuf,
    /// Generated release asset manifest, when `[app] assets` is configured.
    pub asset_manifest: Option<crate::asset_manifest::AssetManifestBuild>,
}

impl PreCompileReport {
    /// Print Cargo directives for this report.
    ///
    /// This emits `rerun-if-changed` paths and, when an asset manifest was
    /// generated, `rustc-env=SUNDAE_ASSET_MANIFEST` so `asset!` reads the same
    /// manifest that the target later copies.
    pub fn emit_cargo_directives(&self) {
        if let Some(assets) = &self.asset_manifest {
            println!(
                "cargo:rustc-env=SUNDAE_ASSET_MANIFEST={}",
                assets.manifest_path.display()
            );
        }
        for path in &self.rerun_if_changed {
            println!("cargo:rerun-if-changed={}", path.display());
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct PreCompileStamp {
    target: String,
    profile: String,
    config_hash: String,
    hooks: Vec<String>,
}

/// Run incrementally-current hooks and metadata preparation from `build.rs`.
///
/// Hooks whose inputs and outputs are already current are skipped. The
/// returned paths cover the config file, matched input files, and watch root
/// directories so Cargo re-runs the build script when inputs change.
pub fn prepare_pre_compile(
    config_path: &Path,
    target: &str,
    profile: &str,
    output_dir: &Path,
    manifest_path: &Path,
) -> Result<PreCompileReport, BuildError> {
    let app_root = config_path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();
    let config = Config::from_path(config_path)?;
    let plan = plan_for_target(&config, target)?;
    let context = HookContext::new(
        app_root.clone(),
        target,
        profile,
        output_dir.to_path_buf(),
        manifest_path.to_path_buf(),
    );
    let hook_report = run_hooks_incremental(&plan, &context)?;

    let manifest_path = context.state_dir.join("assets-manifest.json");
    let asset_manifest =
        crate::asset_manifest::build_configured_asset_manifest(&app_root, &config, &manifest_path)?;

    let mut rerun = BTreeSet::new();
    rerun.insert(config_path.to_path_buf());
    if let Some(assets) = &asset_manifest {
        for source in &assets.source_files {
            rerun.insert(source.clone());
        }
        if let Some(assets_root) = &config.app.assets
            && let Ok(relative) = crate::config::normalize_declared_path(assets_root, false)
        {
            let root = app_root.join(relative);
            if root.exists() {
                rerun.insert(root);
            }
        }
    }
    for hook in plan.hooks() {
        let snapshot = InputSnapshot::capture(hook, &context)?;
        for relative in snapshot.files.keys() {
            rerun.insert(app_root.join(relative));
        }
        for pattern in &hook.watch {
            if let Some(root) = watch_root(&app_root, pattern) {
                rerun.insert(root);
            }
        }
    }

    let config_bytes = fs::read(config_path).map_err(|error| BuildError::Io {
        operation: "read config".to_owned(),
        path: config_path.to_path_buf(),
        message: error.to_string(),
    })?;
    let stamp = PreCompileStamp {
        target: target.to_owned(),
        profile: profile.to_owned(),
        config_hash: sha256_hex(&config_bytes),
        hooks: plan.hooks().iter().map(|hook| hook.name.clone()).collect(),
    };
    let stamp_path = context.state_dir.join("precompile.json");
    if let Some(parent) = stamp_path.parent() {
        fs::create_dir_all(parent).map_err(|error| BuildError::Io {
            operation: "create precompile state directory".to_owned(),
            path: parent.to_path_buf(),
            message: error.to_string(),
        })?;
    }
    let json = serde_json::to_string_pretty(&stamp).map_err(|error| BuildError::Io {
        operation: "encode precompile stamp".to_owned(),
        path: stamp_path.clone(),
        message: error.to_string(),
    })?;
    fs::write(&stamp_path, json).map_err(|error| BuildError::Io {
        operation: "write precompile stamp".to_owned(),
        path: stamp_path.clone(),
        message: error.to_string(),
    })?;

    Ok(PreCompileReport {
        hook_report,
        rerun_if_changed: rerun.into_iter().collect(),
        stamp_path,
        asset_manifest,
    })
}

fn watch_root(app_root: &Path, pattern: &str) -> Option<PathBuf> {
    let prefix = match pattern.find(['*', '?', '[', '{']) {
        Some(index) => &pattern[..index],
        None => pattern,
    };
    let trimmed = prefix.trim_end_matches('/');
    let has_glob = pattern.find(['*', '?', '[', '{']).is_some();
    let candidate = if has_glob || trimmed.is_empty() {
        if trimmed.is_empty() {
            app_root.to_path_buf()
        } else {
            app_root.join(trimmed)
        }
    } else {
        // Exact watch path: prefer its parent directory so new siblings are seen
        // when the path is a file, but watch directories directly.
        let path = app_root.join(trimmed);
        if path.is_dir() {
            path
        } else {
            path.parent().map(Path::to_path_buf).unwrap_or(path)
        }
    };
    candidate.exists().then_some(candidate)
}
