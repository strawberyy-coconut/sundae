use std::fmt;

/// The two build profiles supported by delivery targets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Profile {
    /// Unoptimized development build with debug assertions.
    Debug,
    /// Optimized release build without debug assertions.
    Release,
}

impl Profile {
    /// Parse a Cargo profile name.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "debug" | "dev" => Some(Self::Debug),
            "release" => Some(Self::Release),
            _ => None,
        }
    }

    /// The stable lowercase name used in diagnostics and manifests.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Debug => "debug",
            Self::Release => "release",
        }
    }

    /// The environment variable name used to pass the profile to hooks.
    pub const fn is_release(self) -> bool {
        matches!(self, Self::Release)
    }
}

impl fmt::Display for Profile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
