use std::fmt;

/// A structured driver build, validation, or tooling failure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DriverError {
    message: String,
    help: Option<String>,
}

impl DriverError {
    /// Create an error with a concise message.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            help: None,
        }
    }

    /// Attach a help line to the diagnostic.
    pub fn with_help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }

    /// The primary diagnostic message.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// The optional help line.
    pub fn help_text(&self) -> Option<&str> {
        self.help.as_deref()
    }
}

impl fmt::Display for DriverError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)?;
        if let Some(help) = &self.help {
            write!(f, "\n  help: {help}")?;
        }
        Ok(())
    }
}

impl std::error::Error for DriverError {}
