//! Process-backed adapter for external `sundae-target-<name>` executables.

use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

use sundae_core::AssetStrategy;
use sundae_target::external::{
    EXTERNAL_PROTOCOL_VERSION, ExternalAssetStrategies, ExternalBuildRequest, ExternalCapability,
    ExternalCompileTarget, ExternalError, ExternalRequest, ExternalResponse, read_message,
    toml_to_json, write_message,
};
use sundae_target::{
    Artifacts, BuildCtx, Capability, CompileTargetRequirement, DevCtx, DevSession, Profile, Target,
    TargetError, TargetOptions,
};

const HANDSHAKE_TIMEOUT: Duration = Duration::from_millis(500);

/// A discovered external target process adapter implementing [`Target`].
pub struct ExternalTarget {
    name: &'static str,
    program: PathBuf,
    capabilities: &'static [Capability],
    compile_target: CompileTargetRequirement,
    strategies: ExternalAssetStrategies,
}

impl ExternalTarget {
    /// Find and handshake with an external target executable.
    pub fn discover(name: &str, search_paths: &[PathBuf]) -> Result<Self, TargetError> {
        let program = find_external_program(name, search_paths).ok_or_else(|| {
            TargetError::new(format!(
                "could not find external target executable `{}`",
                executable_name(name)
            ))
            .with_help("install a `sundae-target-<name>` executable on PATH")
        })?;
        Self::from_program(name, program)
    }

    /// Handshake with a specific external target executable.
    pub fn from_program(name: &str, program: impl Into<PathBuf>) -> Result<Self, TargetError> {
        let program = program.into();
        let mut session = ProtocolSession::start(&program)?;
        let declaration = handshake(&mut session, name, &mut |_| {})?;
        session.finish();
        let capabilities: Vec<Capability> = declaration
            .capabilities
            .iter()
            .map(|capability| capability.to_capability())
            .collect();
        let capabilities: &'static [Capability] = Box::leak(capabilities.into_boxed_slice());
        let compile_target = match declaration.compile_target {
            ExternalCompileTarget::Host => CompileTargetRequirement::Host,
            ExternalCompileTarget::Exact { triple } => {
                let triple: &'static str = Box::leak(triple.into_boxed_str());
                CompileTargetRequirement::Exact(triple)
            }
        };
        Ok(Self {
            name: Box::leak(name.to_owned().into_boxed_str()),
            program,
            capabilities,
            compile_target,
            strategies: declaration.asset_strategy,
        })
    }

    fn config_payload(&self, options: &TargetOptions) -> serde_json::Value {
        toml_to_json(&options.raw())
    }
}

impl Target for ExternalTarget {
    fn name(&self) -> &'static str {
        self.name
    }

    fn asset_strategy(&self, profile: Profile) -> AssetStrategy {
        match profile {
            Profile::Debug => self.strategies.debug.to_strategy(),
            Profile::Release => self.strategies.release.to_strategy(),
        }
    }

    fn compile_target(&self) -> CompileTargetRequirement {
        self.compile_target
    }

    fn capabilities(&self) -> &'static [Capability] {
        self.capabilities
    }

    fn build(&self, ctx: &mut BuildCtx<'_>) -> Result<Artifacts, TargetError> {
        let mut session = ProtocolSession::start(&self.program)?;
        let _ = handshake(&mut session, self.name, &mut |log| {
            ctx.logger.log(log.level, &log.message);
        })?;
        session.send(&ExternalRequest::Build {
            request: ExternalBuildRequest::from_request(ctx.request),
            config: self.config_payload(ctx.options),
        })?;
        loop {
            match session.read_response()? {
                ExternalResponse::Log { level, message } => {
                    ctx.logger.log(level.to_level(), &message);
                }
                ExternalResponse::Artifacts { artifacts } => {
                    session.finish();
                    return artifacts
                        .into_artifacts()
                        .map_err(|error| TargetError::new(error.to_string()));
                }
                ExternalResponse::Error { error } => {
                    session.finish();
                    return Err(structured_error(self.name, error));
                }
                other => {
                    session.finish();
                    return Err(TargetError::new(format!(
                        "external target `{}` sent unexpected {} response to build",
                        self.name,
                        response_kind(&other)
                    )));
                }
            }
        }
    }

    fn dev(&self, ctx: &mut DevCtx<'_>) -> Result<DevSession, TargetError> {
        let mut session = ProtocolSession::start(&self.program)?;
        let _ = handshake(&mut session, self.name, &mut |log| {
            ctx.logger.log(log.level, &log.message);
        })?;
        session.send(&ExternalRequest::Dev {
            request: ExternalBuildRequest::from_request(ctx.request),
            config: self.config_payload(ctx.options),
        })?;
        loop {
            match session.read_response()? {
                ExternalResponse::Log { level, message } => {
                    ctx.logger.log(level.to_level(), &message);
                }
                ExternalResponse::Dev { url, runnable } => {
                    let mut dev = DevSession::new();
                    if let Some(url) = url {
                        dev = dev.with_url(url);
                    }
                    if let Some(runnable) = runnable {
                        dev = dev.with_runnable(runnable.into_command());
                    }
                    dev = dev.with_cleanup(move || {
                        session.finish();
                    });
                    return Ok(dev);
                }
                ExternalResponse::Error { error } => {
                    session.finish();
                    return Err(structured_error(self.name, error));
                }
                other => {
                    session.finish();
                    return Err(TargetError::new(format!(
                        "external target `{}` sent unexpected {} response to dev",
                        self.name,
                        response_kind(&other)
                    )));
                }
            }
        }
    }
}

/// Find `sundae-target-<name>` in the supplied search paths, or PATH when empty.
pub fn find_external_program(name: &str, search_paths: &[PathBuf]) -> Option<PathBuf> {
    let file_name = executable_name(name);
    let directories: Vec<PathBuf> = if search_paths.is_empty() {
        std::env::var_os("PATH")
            .map(|path| std::env::split_paths(&path).collect())
            .unwrap_or_default()
    } else {
        search_paths.to_vec()
    };
    directories
        .into_iter()
        .map(|directory| directory.join(&file_name))
        .find(|candidate| candidate.is_file())
}

fn executable_name(name: &str) -> String {
    if cfg!(windows) {
        format!("sundae-target-{name}.exe")
    } else {
        format!("sundae-target-{name}")
    }
}

struct HandshakeDeclaration {
    asset_strategy: ExternalAssetStrategies,
    capabilities: Vec<ExternalCapability>,
    compile_target: ExternalCompileTarget,
}

fn handshake(
    session: &mut ProtocolSession,
    expected_name: &str,
    on_log: &mut dyn FnMut(sundae_target::LogRecord),
) -> Result<HandshakeDeclaration, TargetError> {
    session.send(&ExternalRequest::Handshake {
        protocol: EXTERNAL_PROTOCOL_VERSION,
        client: "sundae-cli".to_owned(),
    })?;
    loop {
        match session.read_response()? {
            ExternalResponse::Log { level, message } => {
                on_log(sundae_target::LogRecord {
                    level: level.to_level(),
                    message,
                });
            }
            ExternalResponse::Handshake {
                protocol,
                target,
                compile_target,
                asset_strategy,
                capabilities,
            } => {
                if protocol != EXTERNAL_PROTOCOL_VERSION {
                    return Err(TargetError::new(format!(
                        "external target `{expected_name}` negotiated unsupported protocol {protocol} (expected {EXTERNAL_PROTOCOL_VERSION})"
                    )));
                }
                if target != expected_name {
                    return Err(TargetError::new(format!(
                        "external executable `{}` declared target `{target}`, expected `{expected_name}`",
                        executable_name(expected_name)
                    )));
                }
                return Ok(HandshakeDeclaration {
                    asset_strategy,
                    capabilities,
                    compile_target,
                });
            }
            ExternalResponse::Error { error } => {
                session.finish();
                return Err(structured_error(expected_name, error));
            }
            other => {
                session.finish();
                return Err(TargetError::new(format!(
                    "external target `{expected_name}` sent unexpected {} response to handshake",
                    response_kind(&other)
                )));
            }
        }
    }
}

fn response_kind(response: &ExternalResponse) -> &'static str {
    match response {
        ExternalResponse::Handshake { .. } => "handshake",
        ExternalResponse::Log { .. } => "log",
        ExternalResponse::Artifacts { .. } => "artifacts",
        ExternalResponse::Dev { .. } => "dev",
        ExternalResponse::Error { .. } => "error",
    }
}

fn structured_error(target: &str, error: ExternalError) -> TargetError {
    let mut mapped = TargetError::new(format!(
        "external target `{target}` failed ({}): {}",
        error.code, error.message
    ));
    if let Some(help) = error.help {
        mapped = mapped.with_help(help);
    }
    mapped
}

struct ProtocolSession {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: BufReader<ChildStdout>,
}

impl ProtocolSession {
    fn start(program: &Path) -> Result<Self, TargetError> {
        let mut child = Command::new(program)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|error| {
                TargetError::new(format!(
                    "could not start external target `{}`: {error}",
                    program.display()
                ))
            })?;
        let stdin = child.stdin.take();
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| TargetError::new("external target stdout pipe was unavailable"))?;
        Ok(Self {
            child,
            stdin,
            stdout: BufReader::new(stdout),
        })
    }

    fn send(&mut self, request: &ExternalRequest) -> Result<(), TargetError> {
        let stdin = self
            .stdin
            .as_mut()
            .ok_or_else(|| TargetError::new("external target stdin is already closed"))?;
        write_message(stdin, request).map_err(|error| TargetError::new(error.to_string()))
    }

    fn read_response(&mut self) -> Result<ExternalResponse, TargetError> {
        read_message(&mut self.stdout)
            .map_err(|error| TargetError::new(format!("external target protocol error: {error}")))?
            .ok_or_else(|| {
                TargetError::new("external target process closed stdout before responding")
            })
    }

    fn finish(&mut self) {
        let _ = self.send(&ExternalRequest::Stop);
        self.stdin.take();
        self.wait_or_kill();
    }

    fn wait_or_kill(&mut self) {
        let deadline = Instant::now() + HANDSHAKE_TIMEOUT;
        loop {
            match self.child.try_wait() {
                Ok(Some(_)) => return,
                Err(_) => {
                    let _ = self.child.kill();
                    let _ = self.child.wait();
                    return;
                }
                Ok(None) => {
                    if Instant::now() >= deadline {
                        let _ = self.child.kill();
                        let _ = self.child.wait();
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
        }
    }
}

impl Drop for ProtocolSession {
    fn drop(&mut self) {
        if self.stdin.take().is_some() || self.child.try_wait().ok().flatten().is_none() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}
