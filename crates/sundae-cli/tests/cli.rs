use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use sundae_cli::{BundleReport, CliError, DriverRegistry, Execution, execute};
use sundae_driver::{
    BundleArtifacts, BundleRequest, CompileTargetRequirement, Driver, DriverError, Logger, Profile,
};

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

fn temp_dir() -> PathBuf {
    let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
    let path = std::env::temp_dir().join(format!("sundae-cli-test-{}-{id}", std::process::id()));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path
}

struct StubDriver {
    name: &'static str,
    requirement: CompileTargetRequirement,
}

impl StubDriver {
    fn new(name: &'static str) -> Self {
        Self {
            name,
            requirement: CompileTargetRequirement::Host,
        }
    }
}

impl Driver for StubDriver {
    fn name(&self) -> &'static str {
        self.name
    }

    fn compile_target(&self) -> CompileTargetRequirement {
        self.requirement
    }

    fn bundle(
        &self,
        request: &BundleRequest,
        log: &mut dyn Logger,
    ) -> Result<BundleArtifacts, DriverError> {
        log.info(&format!(
            "bundling {} into {}",
            self.name,
            request.output_dir.display()
        ));
        fs::create_dir_all(&request.output_dir).unwrap();
        fs::write(request.output_dir.join("artifact.txt"), "ok").unwrap();
        Ok(
            BundleArtifacts::new(self.name, request.profile, &request.output_dir)
                .with_output(request.output_dir.join("artifact.txt")),
        )
    }
}

fn args(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

fn registry() -> DriverRegistry {
    let mut registry = DriverRegistry::new();
    registry.register(Box::new(StubDriver::new("alpha")));
    registry
}

#[test]
fn bundle_uses_the_only_registered_driver() {
    let dir = temp_dir();
    let manifest = dir.join("Cargo.toml");
    fs::write(
        &manifest,
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    let output = dir.join("out");
    let execution = execute(
        &args(&[
            "bundle",
            "--manifest-path",
            manifest.to_str().unwrap(),
            "--output-dir",
            output.to_str().unwrap(),
            "--release",
        ]),
        &registry(),
    )
    .unwrap();
    let Execution::Bundle(BundleReport {
        driver,
        profile,
        artifacts,
        logs,
    }) = execution
    else {
        panic!("expected bundle report");
    };
    assert_eq!(driver, "alpha");
    assert_eq!(profile, Profile::Release);
    assert!(artifacts.output_dir.ends_with("out"));
    assert!(output.join("artifact.txt").is_file());
    assert_eq!(logs.len(), 1);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn multiple_drivers_require_an_explicit_selection() {
    let dir = temp_dir();
    let manifest = dir.join("Cargo.toml");
    fs::write(
        &manifest,
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    let mut registrations = DriverRegistry::new();
    registrations.register(Box::new(StubDriver::new("alpha")));
    registrations.register(Box::new(StubDriver::new("beta")));
    let error = execute(
        &args(&["bundle", "--manifest-path", manifest.to_str().unwrap()]),
        &registrations,
    )
    .unwrap_err();
    assert!(error.message().contains("multiple drivers"), "{error}");
    assert!(error.help_text().unwrap().contains("alpha, beta"));

    let execution = execute(
        &args(&[
            "bundle",
            "--driver",
            "beta",
            "--manifest-path",
            manifest.to_str().unwrap(),
        ]),
        &registrations,
    )
    .unwrap();
    let Execution::Bundle(report) = execution else {
        panic!("expected bundle");
    };
    assert_eq!(report.driver, "beta");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn drivers_help_and_errors() {
    let Execution::Drivers(names) = execute(&args(&["drivers"]), &registry()).unwrap() else {
        panic!("expected drivers");
    };
    assert_eq!(names, vec!["alpha"]);
    assert!(matches!(
        execute(&args(&["--help"]), &registry()).unwrap(),
        Execution::Help(_)
    ));
    assert!(matches!(
        execute(&args(&["--version"]), &registry()).unwrap(),
        Execution::Version(_)
    ));
    let error: CliError =
        execute(&args(&["bundle", "--driver", "missing"]), &registry()).unwrap_err();
    assert!(error.message().contains("unknown driver `missing`"));
    assert!(execute(&args(&["new", "x"]), &registry()).is_err());
    assert!(execute(&args(&["bundle", "--bogus"]), &registry()).is_err());
}
