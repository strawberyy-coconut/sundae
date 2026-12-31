/// Sink for driver build diagnostics.
pub trait Logger {
    /// Informational progress.
    fn info(&mut self, message: &str);
    /// Warning that does not fail the bundle.
    fn warn(&mut self, message: &str);
    /// Error diagnostic.
    fn error(&mut self, message: &str);
}

/// A logger that records messages for reports and tests.
#[derive(Clone, Debug, Default)]
pub struct CaptureLogger {
    records: Vec<String>,
}

impl CaptureLogger {
    /// Create an empty capture logger.
    pub fn new() -> Self {
        Self::default()
    }

    /// Recorded messages in emission order.
    pub fn records(&self) -> &[String] {
        &self.records
    }
}

impl Logger for CaptureLogger {
    fn info(&mut self, message: &str) {
        self.records.push(message.to_owned());
    }

    fn warn(&mut self, message: &str) {
        self.records.push(message.to_owned());
    }

    fn error(&mut self, message: &str) {
        self.records.push(message.to_owned());
    }
}
