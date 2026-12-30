//! Versioned JSON-lines protocol for external target processes.
//!
//! A target executable named `sundae-target-<name>` speaks one JSON object per
//! line over stdin/stdout. All messages carry a `type` field and the handshake
//! negotiates [`EXTERNAL_PROTOCOL_VERSION`]. Stdout is reserved for protocol
//! frames; human diagnostics are carried as `log` frames or written to stderr.

use std::collections::BTreeMap;
use std::fmt;
use std::io::{BufRead, Write};
use std::path::PathBuf;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sundae_build::AssetManifest;
use sundae_core::AssetStrategy;

use crate::{
    Artifacts, BuildRequest, Capability, CompileTargetRequirement, LogLevel, LogRecord, Profile,
    RunCommand,
};

/// Version of the external target JSON-lines protocol implemented here.
pub const EXTERNAL_PROTOCOL_VERSION: u32 = 2;

/// A protocol framing or decoding failure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProtocolError {
    message: String,
}

impl ProtocolError {
    /// Create a protocol error.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }

    /// The error message.
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ProtocolError {}

/// Write one compact JSON protocol frame followed by a newline.
pub fn write_message<W: Write, T: Serialize>(
    writer: &mut W,
    message: &T,
) -> Result<(), ProtocolError> {
    let encoded = serde_json::to_string(message).map_err(|error| {
        ProtocolError::new(format!("could not encode protocol message: {error}"))
    })?;
    writer
        .write_all(encoded.as_bytes())
        .and_then(|()| writer.write_all(b"\n"))
        .and_then(|()| writer.flush())
        .map_err(|error| ProtocolError::new(format!("could not write protocol message: {error}")))
}

/// Read one JSON protocol frame. Returns `Ok(None)` on clean end-of-file.
pub fn read_message<R: BufRead, T: DeserializeOwned>(
    reader: &mut R,
) -> Result<Option<T>, ProtocolError> {
    let mut line = String::new();
    let read = reader
        .read_line(&mut line)
        .map_err(|error| ProtocolError::new(format!("could not read protocol message: {error}")))?;
    if read == 0 {
        return Ok(None);
    }
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return Err(ProtocolError::new("received an empty protocol frame"));
    }
    serde_json::from_str(trimmed)
        .map(Some)
        .map_err(|error| ProtocolError::new(format!("could not decode protocol message: {error}")))
}

/// Client-to-target requests.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ExternalRequest {
    /// Negotiate the protocol version and request declaration.
    Handshake {
        /// Highest protocol version the client speaks.
        protocol: u32,
        /// Client identification for diagnostics.
        client: String,
    },
    /// Request a one-shot build.
    Build {
        /// Resolved build request fields.
        request: ExternalBuildRequest,
        /// Raw `[target.<name>]` configuration table as a JSON object.
        config: serde_json::Value,
    },
    /// Request a development session.
    Dev {
        /// Resolved build request fields.
        request: ExternalBuildRequest,
        /// Raw `[target.<name>]` configuration table as a JSON object.
        config: serde_json::Value,
    },
    /// Ask a live development session to stop and the process to exit.
    Stop,
}

/// Target-to-client responses and events.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ExternalResponse {
    /// Handshake response with the complete target declaration.
    Handshake {
        /// Negotiated protocol version.
        protocol: u32,
        /// Target name matching `sundae-target-<name>`.
        target: String,
        /// Required compilation target.
        compile_target: ExternalCompileTarget,
        /// Asset strategy for debug and release profiles.
        asset_strategy: ExternalAssetStrategies,
        /// Coarse capabilities advertised by the target.
        capabilities: Vec<ExternalCapability>,
    },
    /// One streamed log record.
    Log {
        /// Severity.
        level: ExternalLogLevel,
        /// Human-readable message.
        message: String,
    },
    /// Successful build response.
    Artifacts {
        /// Produced artifacts.
        artifacts: ExternalArtifacts,
    },
    /// Successful development-session response.
    Dev {
        /// URL clients should open, if any.
        #[serde(default)]
        url: Option<String>,
        /// Local runnable command, if any.
        #[serde(default)]
        runnable: Option<ExternalRunCommand>,
    },
    /// Structured failure for any request.
    Error {
        /// Structured error payload.
        error: ExternalError,
    },
}

/// Build/dev request payload with paths and profile serialized as strings.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalBuildRequest {
    /// Selected target name.
    pub target: String,
    /// `debug` or `release`.
    pub profile: String,
    /// Application root directory.
    pub app_root: PathBuf,
    /// Target output directory.
    pub output_dir: PathBuf,
    /// Package manifest path.
    pub manifest_path: PathBuf,
    /// Explicit compilation target triple, if any.
    pub compile_target: Option<String>,
    /// Host compilation triple.
    pub host_triple: String,
}

impl ExternalBuildRequest {
    /// Convert an in-process [`BuildRequest`] into its wire form.
    pub fn from_request(request: &BuildRequest) -> Self {
        Self {
            target: request.target.clone(),
            profile: request.profile.as_str().to_owned(),
            app_root: request.app_root.clone(),
            output_dir: request.output_dir.clone(),
            manifest_path: request.manifest_path.clone(),
            compile_target: request.compile_target.clone(),
            host_triple: request.host_triple.clone(),
        }
    }

    /// Convert the wire request back into a [`BuildRequest`] for validation.
    pub fn to_request(&self) -> Result<BuildRequest, ProtocolError> {
        let profile = Profile::from_name(&self.profile).ok_or_else(|| {
            ProtocolError::new(format!("unknown build profile `{}`", self.profile))
        })?;
        let mut request = BuildRequest::new(
            self.target.clone(),
            self.app_root.clone(),
            self.output_dir.clone(),
            self.manifest_path.clone(),
            profile,
        )
        .with_host_triple(self.host_triple.clone());
        request.compile_target = self.compile_target.clone();
        Ok(request)
    }
}

/// Compile-target requirement declaration.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ExternalCompileTarget {
    /// Host compilation target.
    Host,
    /// Exact compilation triple.
    Exact {
        /// Required Cargo target triple.
        triple: String,
    },
}

impl ExternalCompileTarget {
    /// Convert from the in-process requirement.
    pub fn from_requirement(requirement: CompileTargetRequirement) -> Self {
        match requirement {
            CompileTargetRequirement::Host => Self::Host,
            CompileTargetRequirement::Exact(triple) => Self::Exact {
                triple: triple.to_owned(),
            },
        }
    }
}

/// Asset delivery strategy declaration.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ExternalAssetStrategy {
    /// Embed asset bytes.
    Embed,
    /// Serve content-addressed assets below a base URL.
    HashedUrl {
        /// Public URL/path base.
        base: String,
    },
    /// Inline assets into generated text.
    Inline,
}

impl ExternalAssetStrategy {
    /// Convert from the core asset strategy.
    pub fn from_strategy(strategy: &AssetStrategy) -> Self {
        match strategy {
            AssetStrategy::Embed => Self::Embed,
            AssetStrategy::HashedUrl { base } => Self::HashedUrl { base: base.clone() },
            AssetStrategy::Inline => Self::Inline,
        }
    }

    /// Convert into the core asset strategy.
    pub fn to_strategy(&self) -> AssetStrategy {
        match self {
            Self::Embed => AssetStrategy::Embed,
            Self::HashedUrl { base } => AssetStrategy::HashedUrl { base: base.clone() },
            Self::Inline => AssetStrategy::Inline,
        }
    }
}

/// Profile-specific asset strategies declared during handshake.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalAssetStrategies {
    /// Strategy used for debug builds.
    pub debug: ExternalAssetStrategy,
    /// Strategy used for release builds.
    pub release: ExternalAssetStrategy,
}

/// Coarse capability declaration.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExternalCapability {
    /// Clipboard access.
    Clipboard,
    /// File dialogs.
    FileDialog,
    /// File drag/drop.
    FileDrop,
    /// Embedded assets.
    EmbeddedAssets,
    /// Hashed URL assets.
    HashedUrlAssets,
    /// Inline assets.
    InlineAssets,
    /// Storage access.
    Storage,
    /// HTTP access.
    Http,
}

impl ExternalCapability {
    /// Convert from an in-process capability.
    pub fn from_capability(capability: Capability) -> Self {
        match capability {
            Capability::Clipboard => Self::Clipboard,
            Capability::FileDialog => Self::FileDialog,
            Capability::FileDrop => Self::FileDrop,
            Capability::EmbeddedAssets => Self::EmbeddedAssets,
            Capability::HashedUrlAssets => Self::HashedUrlAssets,
            Capability::InlineAssets => Self::InlineAssets,
            Capability::Storage => Self::Storage,
            Capability::Http => Self::Http,
        }
    }

    /// Convert into an in-process capability.
    pub fn to_capability(self) -> Capability {
        match self {
            Self::Clipboard => Capability::Clipboard,
            Self::FileDialog => Capability::FileDialog,
            Self::FileDrop => Capability::FileDrop,
            Self::EmbeddedAssets => Capability::EmbeddedAssets,
            Self::HashedUrlAssets => Capability::HashedUrlAssets,
            Self::InlineAssets => Capability::InlineAssets,
            Self::Storage => Capability::Storage,
            Self::Http => Capability::Http,
        }
    }
}

/// Log severity in protocol frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExternalLogLevel {
    /// Informational message.
    Info,
    /// Warning message.
    Warn,
    /// Error message.
    Error,
}

impl ExternalLogLevel {
    /// Convert from internal log level.
    pub fn from_level(level: LogLevel) -> Self {
        match level {
            LogLevel::Info => Self::Info,
            LogLevel::Warn => Self::Warn,
            LogLevel::Error => Self::Error,
        }
    }

    /// Convert into internal log level.
    pub fn to_level(self) -> LogLevel {
        match self {
            Self::Info => LogLevel::Info,
            Self::Warn => LogLevel::Warn,
            Self::Error => LogLevel::Error,
        }
    }
}

/// Convert TOML values into JSON values for target configuration payloads.
pub fn toml_to_json(value: &toml::Value) -> serde_json::Value {
    match value {
        toml::Value::String(text) => serde_json::Value::String(text.clone()),
        toml::Value::Integer(number) => serde_json::Value::Number((*number).into()),
        toml::Value::Float(number) => serde_json::Number::from_f64(*number)
            .map(serde_json::Value::Number)
            .unwrap_or(serde_json::Value::Null),
        toml::Value::Boolean(flag) => serde_json::Value::Bool(*flag),
        toml::Value::Datetime(value) => serde_json::Value::String(value.to_string()),
        toml::Value::Array(values) => {
            serde_json::Value::Array(values.iter().map(toml_to_json).collect())
        }
        toml::Value::Table(table) => serde_json::Value::Object(
            table
                .iter()
                .map(|(key, value)| (key.clone(), toml_to_json(value)))
                .collect(),
        ),
    }
}

/// Runnable command description.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalRunCommand {
    /// Executable path or name.
    pub program: PathBuf,
    /// Program arguments.
    #[serde(default)]
    pub args: Vec<String>,
    /// Optional working directory.
    #[serde(default)]
    pub working_dir: Option<PathBuf>,
    /// Extra environment variables.
    #[serde(default)]
    pub env: BTreeMap<String, String>,
}

impl ExternalRunCommand {
    /// Convert an in-process runnable.
    pub fn from_command(command: &RunCommand) -> Self {
        Self {
            program: command.program.clone(),
            args: command.args.clone(),
            working_dir: command.working_dir.clone(),
            env: command.env.clone(),
        }
    }

    /// Convert into an in-process runnable.
    pub fn into_command(self) -> RunCommand {
        RunCommand {
            program: self.program,
            args: self.args,
            working_dir: self.working_dir,
            env: self.env,
        }
    }
}

/// Artifacts response payload.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalArtifacts {
    /// Target name.
    pub target: String,
    /// Build profile (`debug` or `release`).
    pub profile: String,
    /// Runnable command, if any.
    #[serde(default)]
    pub runnable: Option<ExternalRunCommand>,
    /// Served directory, if any.
    #[serde(default)]
    pub served_directory: Option<PathBuf>,
    /// Asset manifest, if any.
    #[serde(default)]
    pub assets: Option<AssetManifest>,
    /// Emitted output paths.
    #[serde(default)]
    pub outputs: Vec<PathBuf>,
    /// Extra metadata.
    #[serde(default)]
    pub metadata: BTreeMap<String, String>,
}

impl ExternalArtifacts {
    /// Convert in-process artifacts to wire form.
    pub fn from_artifacts(artifacts: &Artifacts) -> Self {
        Self {
            target: artifacts.target.clone(),
            profile: artifacts.profile.as_str().to_owned(),
            runnable: artifacts
                .runnable
                .as_ref()
                .map(ExternalRunCommand::from_command),
            served_directory: artifacts.served_directory.clone(),
            assets: artifacts.assets.clone(),
            outputs: artifacts.outputs.clone(),
            metadata: artifacts.metadata.clone(),
        }
    }

    /// Convert wire artifacts back into the in-process value.
    pub fn into_artifacts(self) -> Result<Artifacts, ProtocolError> {
        let profile = Profile::from_name(&self.profile).ok_or_else(|| {
            ProtocolError::new(format!("unknown artifacts profile `{}`", self.profile))
        })?;
        let mut artifacts = Artifacts::new(self.target, profile);
        artifacts.runnable = self.runnable.map(ExternalRunCommand::into_command);
        artifacts.served_directory = self.served_directory;
        artifacts.assets = self.assets;
        artifacts.outputs = self.outputs;
        artifacts.metadata = self.metadata;
        Ok(artifacts)
    }
}

/// Structured protocol error payload.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalError {
    /// Stable machine-readable error code.
    pub code: String,
    /// Human-readable message.
    pub message: String,
    /// Optional remediation help.
    #[serde(default)]
    pub help: Option<String>,
}

/// Convert a protocol log frame to a captured log record.
pub fn log_record_from_level(level: ExternalLogLevel, message: String) -> LogRecord {
    LogRecord {
        level: level.to_level(),
        message,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_protocol_frames() {
        let request = ExternalRequest::Handshake {
            protocol: EXTERNAL_PROTOCOL_VERSION,
            client: "sundae test".to_owned(),
        };
        let mut buffer = Vec::new();
        write_message(&mut buffer, &request).unwrap();
        let decoded: ExternalRequest = read_message(&mut std::io::Cursor::new(buffer))
            .unwrap()
            .unwrap();
        assert!(matches!(
            decoded,
            ExternalRequest::Handshake { protocol: 2, .. }
        ));

        let response = ExternalResponse::Artifacts {
            artifacts: ExternalArtifacts {
                target: "fixture".to_owned(),
                profile: "debug".to_owned(),
                runnable: None,
                served_directory: None,
                assets: None,
                outputs: vec![PathBuf::from("/tmp/artifact")],
                metadata: BTreeMap::from([("key".to_owned(), "value".to_owned())]),
            },
        };
        let mut buffer = Vec::new();
        write_message(&mut buffer, &response).unwrap();
        let line = String::from_utf8(buffer).unwrap();
        assert!(line.contains("\"type\":\"artifacts\""));
        let decoded: ExternalResponse = read_message(&mut std::io::Cursor::new(line))
            .unwrap()
            .unwrap();
        match decoded {
            ExternalResponse::Artifacts { artifacts } => {
                assert_eq!(artifacts.target, "fixture");
                assert_eq!(artifacts.outputs, vec![PathBuf::from("/tmp/artifact")]);
            }
            other => panic!("unexpected response: {other:?}"),
        }
    }

    #[test]
    fn converts_capabilities_and_run_commands() {
        assert_eq!(
            ExternalCapability::from_capability(Capability::Http).to_capability(),
            Capability::Http
        );
        let command = RunCommand::new("tool").arg("--flag").env("A", "B");
        let round_trip = ExternalRunCommand::from_command(&command).into_command();
        assert_eq!(round_trip, command);
    }

    #[test]
    fn build_request_carries_arbitrary_nested_config() {
        let config = serde_json::json!({
            "dev_port": 8080,
            "server": { "host": "127.0.0.1", "tags": ["a", "b"] }
        });
        let request = ExternalRequest::Build {
            request: ExternalBuildRequest {
                target: "fixture".to_owned(),
                profile: "debug".to_owned(),
                app_root: PathBuf::from("/tmp/app"),
                output_dir: PathBuf::from("/tmp/app/dist/fixture"),
                manifest_path: PathBuf::from("/tmp/app/Cargo.toml"),
                compile_target: None,
                host_triple: "x86_64-unknown-linux-gnu".to_owned(),
            },
            config: config.clone(),
        };
        let mut buffer = Vec::new();
        write_message(&mut buffer, &request).unwrap();
        let decoded: ExternalRequest = read_message(&mut std::io::Cursor::new(buffer))
            .unwrap()
            .unwrap();
        match decoded {
            ExternalRequest::Build {
                config: decoded, ..
            } => assert_eq!(decoded, config),
            other => panic!("unexpected request: {other:?}"),
        }
    }
}
