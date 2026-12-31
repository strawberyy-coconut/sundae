use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use sundae_cli::{BundleReport, CliError, Execution, TargetRegistry, execute};
use sundae_target::{
    BundleArtifacts, BundleRequest, CompileTargetRequirement, Logger, Profile, Target, TargetError,
};

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

fn temp_dir() -> PathBuf {
    let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
    let path = std::env::temp_dir().join(format!("sundae-cli-test-{}-{id}", std::process::id()));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path
}

struct StubTarget {
    name: &'static str,
    requirement: CompileTargetRequirement,
}

impl StubTarget {
    fn new(name: &'static str) -> Self {
        Self {
            name,
            requirement: CompileTargetRequirement::Host,
        }
    }
}

impl Target for StubTarget {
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
    ) -> Result<BundleArtifacts, TargetError> {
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

fn registry() -> TargetRegistry {
    let mut registry = TargetRegistry::new();
    registry.register(Box::new(StubTarget::new("alpha")));
    registry
}

#[test]
fn bundle_uses_the_only_registered_target() {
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
        target,
        profile,
        artifacts,
        logs,
    }) = execution
    else {
        panic!("expected bundle report");
    };
    assert_eq!(target, "alpha");
    assert_eq!(profile, Profile::Release);
    assert!(artifacts.output_dir.ends_with("out"));
    assert!(output.join("artifact.txt").is_file());
    assert_eq!(logs.len(), 1);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn multiple_targets_require_an_explicit_selection() {
    let dir = temp_dir();
    let manifest = dir.join("Cargo.toml");
    fs::write(
        &manifest,
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    let mut registrations = TargetRegistry::new();
    registrations.register(Box::new(StubTarget::new("alpha")));
    registrations.register(Box::new(StubTarget::new("beta")));
    let error = execute(
        &args(&["bundle", "--manifest-path", manifest.to_str().unwrap()]),
        &registrations,
    )
    .unwrap_err();
    assert!(error.message().contains("multiple targets"), "{error}");
    assert!(error.help_text().unwrap().contains("alpha, beta"));

    let execution = execute(
        &args(&[
            "bundle",
            "--target",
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
    assert_eq!(report.target, "beta");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn targets_help_and_errors() {
    let Execution::Targets(names) = execute(&args(&["targets"]), &registry()).unwrap() else {
        panic!("expected targets");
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
        execute(&args(&["bundle", "--target", "missing"]), &registry()).unwrap_err();
    assert!(error.message().contains("unknown target `missing`"));
    assert!(execute(&args(&["new", "x"]), &registry()).is_err());
    assert!(execute(&args(&["bundle", "--bogus"]), &registry()).is_err());
}
