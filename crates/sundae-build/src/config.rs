use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::fs;
use std::path::Path;

use globset::GlobBuilder;
use serde::Deserialize;

/// The parsed and validated hook configuration from `sundae.toml`.
#[derive(Clone, Debug)]
pub struct Config {
    /// The `[app]` section.
    pub app: AppConfig,
    /// Hooks in declaration order with normalized watch/output paths.
    pub hooks: Vec<Hook>,
    /// Target-specific configuration tables, forwarded opaquely to the selected target.
    pub target: BTreeMap<String, toml::Value>,
}

/// The `[app]` section of `sundae.toml`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AppConfig {
    /// The route table source path, when declared.
    pub routes: Option<String>,
    /// The assets root path, when declared.
    pub assets: Option<String>,
}

/// One validated build hook.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hook {
    /// Unique hook name used in diagnostics and output prefixes.
    pub name: String,
    /// Target names this hook applies to; `None` means every target.
    pub targets: Option<Vec<String>>,
    /// Normalized watch patterns that form the hook's input set.
    pub watch: Vec<String>,
    /// Normalized relative output paths the hook promises to create.
    pub outputs: Vec<String>,
    /// One-shot build command argv.
    pub build: Vec<String>,
    /// Optional long-running development command argv.
    pub dev: Option<Vec<String>>,
    /// Whether commands are executed through a shell.
    pub shell: bool,
}

impl Hook {
    /// Whether this hook applies to the named target.
    pub fn applies_to(&self, target: &str) -> bool {
        match &self.targets {
            None => true,
            Some(targets) => targets.iter().any(|configured| configured == target),
        }
    }

    /// The one-shot build command argv.
    pub fn build_command(&self) -> &[String] {
        &self.build
    }

    /// The optional long-running development command argv.
    pub fn dev_command(&self) -> Option<&[String]> {
        self.dev.as_deref()
    }
}

impl Config {
    /// Parse and validate a `sundae.toml` source string.
    pub fn parse(source: &str) -> Result<Self, ConfigError> {
        let raw: RawConfig =
            toml::from_str(source).map_err(|error| ConfigError::Parse(error.to_string()))?;

        let mut hooks = Vec::with_capacity(raw.hooks.len());
        let mut names: HashMap<String, ()> = HashMap::new();
        let mut output_owners: HashMap<String, String> = HashMap::new();

        for raw_hook in raw.hooks {
            let name = raw_hook.name.trim().to_owned();
            if name.is_empty() {
                return Err(ConfigError::Invalid(
                    "hook name must not be empty".to_owned(),
                ));
            }
            if names.insert(name.clone(), ()).is_some() {
                return Err(ConfigError::Invalid(format!(
                    "hook name `{name}` is declared more than once"
                )));
            }

            validate_command(&name, "build", &raw_hook.build)?;
            if let Some(dev) = &raw_hook.dev {
                validate_command(&name, "dev", dev)?;
            }
            if let Some(targets) = &raw_hook.targets
                && targets.iter().any(|target| target.trim().is_empty())
            {
                return Err(ConfigError::Invalid(format!(
                    "hook `{name}` contains an empty target name"
                )));
            }

            let mut watch = Vec::with_capacity(raw_hook.watch.len());
            for pattern in &raw_hook.watch {
                let normalized = normalize_declared_path(pattern, true).map_err(|message| {
                    ConfigError::Invalid(format!(
                        "hook `{name}` watch pattern `{pattern}` is invalid: {message}"
                    ))
                })?;
                GlobBuilder::new(&normalized)
                    .literal_separator(true)
                    .build()
                    .map_err(|error| {
                        ConfigError::Invalid(format!(
                            "hook `{name}` watch pattern `{pattern}` is invalid: {error}"
                        ))
                    })?;
                watch.push(normalized);
            }

            let mut outputs = Vec::with_capacity(raw_hook.outputs.len());
            for output in &raw_hook.outputs {
                let normalized = normalize_declared_path(output, false).map_err(|message| {
                    ConfigError::Invalid(format!(
                        "hook `{name}` output `{output}` is invalid: {message}"
                    ))
                })?;
                if let Some(previous) = output_owners.insert(normalized.clone(), name.clone()) {
                    let owner = if previous == name {
                        format!("hook `{name}` declares output `{normalized}` more than once")
                    } else {
                        format!(
                            "hook `{name}` declares output `{normalized}` already declared by hook `{previous}`"
                        )
                    };
                    return Err(ConfigError::Invalid(owner));
                }
                outputs.push(normalized);
            }

            hooks.push(Hook {
                name,
                targets: raw_hook.targets,
                watch,
                outputs,
                build: raw_hook.build,
                dev: raw_hook.dev,
                shell: raw_hook.shell,
            });
        }

        Ok(Self {
            app: AppConfig {
                routes: raw.app.routes,
                assets: raw.app.assets,
            },
            hooks,
            target: raw.target,
        })
    }

    /// Read and validate a `sundae.toml` file.
    pub fn from_path(path: &Path) -> Result<Self, ConfigError> {
        let source = fs::read_to_string(path).map_err(|error| {
            ConfigError::Parse(format!("could not read `{}`: {error}", path.display()))
        })?;
        Self::parse(&source)
    }

    /// Hooks applicable to `target`, in declaration order.
    pub fn hooks_for_target<'a>(&'a self, target: &str) -> Vec<&'a Hook> {
        self.hooks
            .iter()
            .filter(|hook| hook.applies_to(target))
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    /// The TOML document could not be parsed or read.
    Parse(String),
    /// A hook declaration failed validation.
    Invalid(String),
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Parse(message) => write!(f, "failed to parse sundae.toml: {message}"),
            Self::Invalid(message) => write!(f, "invalid sundae.toml: {message}"),
        }
    }
}

impl std::error::Error for ConfigError {}

fn validate_command(hook: &str, field: &str, command: &[String]) -> Result<(), ConfigError> {
    if command.is_empty() || command[0].trim().is_empty() {
        return Err(ConfigError::Invalid(format!(
            "hook `{hook}` must declare a non-empty `{field}` command"
        )));
    }
    Ok(())
}

/// Normalize a declared path relative to the application root.
pub(crate) fn normalize_declared_path(raw: &str, allow_glob: bool) -> Result<String, String> {
    if raw.trim().is_empty() {
        return Err("path must not be empty".to_owned());
    }
    if raw.contains('\0') {
        return Err("path must not contain NUL".to_owned());
    }
    let replaced = raw.replace('\\', "/");
    if replaced.starts_with('/') {
        return Err("path must be relative to the application root".to_owned());
    }
    let bytes = replaced.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Err("path must not contain a drive prefix".to_owned());
    }

    let mut parts = Vec::new();
    for part in replaced.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            return Err("path must not contain `..` segments".to_owned());
        }
        if !allow_glob && part.contains(['*', '?', '[', ']', '{', '}']) {
            return Err("output paths must not contain glob characters".to_owned());
        }
        parts.push(part);
    }
    if parts.is_empty() {
        return Err("path must not be empty".to_owned());
    }
    Ok(parts.join("/"))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawConfig {
    #[serde(default)]
    app: RawAppConfig,
    #[serde(default)]
    hooks: Vec<RawHook>,
    #[serde(default)]
    target: BTreeMap<String, toml::Value>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawAppConfig {
    #[serde(default)]
    routes: Option<String>,
    #[serde(default)]
    assets: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawHook {
    name: String,
    #[serde(default)]
    targets: Option<Vec<String>>,
    #[serde(default)]
    watch: Vec<String>,
    #[serde(default)]
    outputs: Vec<String>,
    build: Vec<String>,
    #[serde(default)]
    dev: Option<Vec<String>>,
    #[serde(default)]
    shell: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_source() -> &'static str {
        r#"
[app]
routes = "src/routes.rs"
assets = "assets"

[[hooks]]
name = "icons"
targets = ["native", "web"]
watch = ["icons/*.svg"]
outputs = ["assets/generated/icons"]
build = ["cargo", "run", "--", "icons"]
dev = ["cargo", "watch", "-w", "icons", "-x", "run"]
shell = false

[[hooks]]
name = "copy"
watch = ["./fixtures//*.txt"]
outputs = ["assets/copied.txt"]
build = ["sh", "-c", "cp fixtures/a.txt assets/copied.txt"]
shell = true
"#
    }

    #[test]
    fn parses_and_normalizes_hooks() {
        let config = Config::parse(valid_source()).unwrap();
        assert_eq!(config.app.routes.as_deref(), Some("src/routes.rs"));
        assert_eq!(config.hooks.len(), 2);
        assert_eq!(config.hooks[0].watch, ["icons/*.svg"]);
        assert_eq!(config.hooks[0].outputs, ["assets/generated/icons"]);
        assert_eq!(config.hooks[1].watch, ["fixtures/*.txt"]);
        assert!(config.hooks[0].applies_to("native"));
        assert!(config.hooks[0].applies_to("web"));
        assert!(!config.hooks[0].applies_to("other"));
        assert!(config.hooks[1].applies_to("anything"));
        assert!(config.hooks[1].shell);
        assert_eq!(config.hooks_for_target("web").len(), 2);
        assert_eq!(config.hooks_for_target("other").len(), 1);
    }

    #[test]
    fn rejects_duplicate_names_outputs_and_bad_paths() {
        let duplicate_name = r#"
[[hooks]]
name = "a"
build = ["true"]

[[hooks]]
name = "a"
build = ["true"]
"#;
        assert!(
            Config::parse(duplicate_name)
                .unwrap_err()
                .to_string()
                .contains("declared more than once")
        );

        let duplicate_output = r#"
[[hooks]]
name = "a"
outputs = ["assets/gen"]
build = ["true"]

[[hooks]]
name = "b"
outputs = ["./assets/gen"]
build = ["true"]
"#;
        assert!(
            Config::parse(duplicate_output)
                .unwrap_err()
                .to_string()
                .contains("already declared by hook `a`")
        );

        let absolute = r#"
[[hooks]]
name = "a"
outputs = ["/tmp/gen"]
build = ["true"]
"#;
        assert!(
            Config::parse(absolute)
                .unwrap_err()
                .to_string()
                .contains("relative to the application root")
        );

        let escaping = r#"
[[hooks]]
name = "a"
watch = ["../outside/*.txt"]
build = ["true"]
"#;
        assert!(
            Config::parse(escaping)
                .unwrap_err()
                .to_string()
                .contains("`..`")
        );

        let glob_output = r#"
[[hooks]]
name = "a"
outputs = ["assets/*.png"]
build = ["true"]
"#;
        assert!(
            Config::parse(glob_output)
                .unwrap_err()
                .to_string()
                .contains("glob characters")
        );
    }

    #[test]
    fn rejects_unknown_keys_and_empty_commands() {
        let unknown = r#"
[[hooks]]
name = "a"
build = ["true"]
extra = true
"#;
        assert!(Config::parse(unknown).is_err());

        let empty = r#"
[[hooks]]
name = "a"
build = []
"#;
        assert!(
            Config::parse(empty)
                .unwrap_err()
                .to_string()
                .contains("non-empty `build` command")
        );
    }
}
