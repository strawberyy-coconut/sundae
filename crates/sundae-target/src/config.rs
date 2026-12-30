use std::fmt;

use serde::de::DeserializeOwned;
use toml::Value;

use crate::TargetError;

/// Opaque `[target.<name>]` configuration table forwarded to a target.
///
/// The CLI preserves the raw TOML table without interpreting target-specific
/// keys. Each target deserializes its own typed configuration with `serde`,
/// including defaults, unknown-key rejection, and additional validation.
#[derive(Clone, Debug, PartialEq)]
pub struct TargetOptions {
    target: String,
    table: toml::Table,
}

impl TargetOptions {
    /// Wrap the raw `[target.<name>]` value. Absent configuration is an empty
    /// table; a present non-table value is rejected.
    pub fn from_raw(target_name: &str, raw: Option<&Value>) -> Result<Self, ConfigError> {
        let table = match raw {
            None => toml::Table::new(),
            Some(Value::Table(table)) => table.clone(),
            Some(other) => {
                return Err(ConfigError::InvalidTable {
                    target: target_name.to_owned(),
                    found: toml_type_name(other).to_owned(),
                });
            }
        };
        Ok(Self {
            target: target_name.to_owned(),
            table,
        })
    }

    /// The target these options were read for.
    pub fn target(&self) -> &str {
        &self.target
    }

    /// The raw configuration table.
    pub fn table(&self) -> &toml::Table {
        &self.table
    }

    /// The raw configuration as a TOML value.
    pub fn raw(&self) -> Value {
        Value::Table(self.table.clone())
    }

    /// Deserialize the configuration table into a target-defined type.
    pub fn deserialize<T: DeserializeOwned>(&self) -> Result<T, TargetError> {
        self.raw().try_into::<T>().map_err(|error| {
            TargetError::new(format!(
                "invalid [target.{}] configuration: {error}",
                self.target
            ))
        })
    }
}

fn toml_type_name(value: &Value) -> &'static str {
    match value {
        Value::String(_) => "string",
        Value::Integer(_) => "integer",
        Value::Float(_) => "float",
        Value::Boolean(_) => "boolean",
        Value::Datetime(_) => "datetime",
        Value::Array(_) => "array",
        Value::Table(_) => "table",
    }
}

/// A target configuration shape error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConfigError {
    /// `[target.<name>]` was not a table.
    InvalidTable { target: String, found: String },
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidTable { target, found } => write!(
                f,
                "error[config]: [target.{target}] must be a table, found {found}"
            ),
        }
    }
}

impl std::error::Error for ConfigError {}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;

    #[derive(Debug, Deserialize)]
    #[serde(default, deny_unknown_fields)]
    struct WebConfig {
        dev_port: u16,
        title: String,
        features: Vec<String>,
    }

    impl Default for WebConfig {
        fn default() -> Self {
            Self {
                dev_port: 8080,
                title: "Sundae".to_owned(),
                features: Vec::new(),
            }
        }
    }

    #[test]
    fn absent_configuration_deserializes_with_target_defaults() {
        let options = TargetOptions::from_raw("web", None).unwrap();
        assert_eq!(options.target(), "web");
        assert!(options.table().is_empty());
        let config: WebConfig = options.deserialize().unwrap();
        assert_eq!(config.dev_port, 8080);
        assert_eq!(config.title, "Sundae");
        assert!(config.features.is_empty());
    }

    #[test]
    fn deserializes_nested_and_typed_values() {
        let raw: Value = toml::from_str(
            r#"
            dev_port = 9000
            title = "Notes"
            features = ["a", "b"]
            "#,
        )
        .unwrap();
        let options = TargetOptions::from_raw("web", Some(&raw)).unwrap();
        let config: WebConfig = options.deserialize().unwrap();
        assert_eq!(config.dev_port, 9000);
        assert_eq!(config.title, "Notes");
        assert_eq!(config.features, ["a", "b"]);
    }

    #[test]
    fn rejects_non_table_sections_and_explains_deserialize_errors() {
        let raw = Value::String("nope".to_owned());
        let error = TargetOptions::from_raw("web", Some(&raw)).unwrap_err();
        let text = error.to_string();
        assert!(text.contains("[target.web] must be a table"), "{text}");
        assert!(text.contains("found string"), "{text}");

        let unknown: Value = toml::from_str("title = \"x\"\nextra = 1\n").unwrap();
        let error = TargetOptions::from_raw("web", Some(&unknown))
            .unwrap()
            .deserialize::<WebConfig>()
            .unwrap_err();
        assert!(error.message().contains("unknown field `extra`"), "{error}");

        let wrong: Value = toml::from_str("title = 42\n").unwrap();
        let error = TargetOptions::from_raw("web", Some(&wrong))
            .unwrap()
            .deserialize::<WebConfig>()
            .unwrap_err();
        assert!(error.message().contains("invalid [target.web]"), "{error}");
        assert!(error.message().contains("invalid type"), "{error}");

        let out_of_range: Value = toml::from_str("dev_port = 70000\n").unwrap();
        let error = TargetOptions::from_raw("web", Some(&out_of_range))
            .unwrap()
            .deserialize::<WebConfig>()
            .unwrap_err();
        assert!(error.message().contains("invalid [target.web]"), "{error}");
        assert!(
            error.message().contains("70000") || error.message().contains("u16"),
            "{error}"
        );
    }
}
