use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use sundae_build::{
    BuildError, Config, DevHook, Hook, HookContext, HookError, HookManifest, InputSnapshot,
    copy_manifest_assets, hash_hex, hook_manifest_path, hook_needs_run, plan_for_target,
    plan_hooks, prepare_pre_compile, restart_backoff, run_hooks, run_hooks_incremental,
};

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
        let path =
            std::env::temp_dir().join(format!("sundae-build-test-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn write(&self, relative: &str, content: &str) {
        let path = self.0.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, content).unwrap();
    }

    fn read(&self, relative: &str) -> String {
        fs::read_to_string(self.0.join(relative)).unwrap()
    }

    fn exists(&self, relative: &str) -> bool {
        self.0.join(relative).exists()
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn context(root: &Path, target: &str) -> HookContext {
    HookContext::new(
        root,
        target,
        "release",
        root.join("dist"),
        root.join("Cargo.toml"),
    )
    .with_state_dir(root.join("state"))
}

#[test]
fn runs_hooks_in_dag_order_with_environment_and_output_parents() {
    let dir = TempDir::new();
    dir.write("src/input.txt", "seed");
    let config = Config::parse(
        r#"
[[hooks]]
name = "consumer"
watch = ["generated/a.txt"]
outputs = ["generated/b.txt"]
build = ["sh", "-c", "cat generated/a.txt > generated/b.txt"]

[[hooks]]
name = "producer"
watch = ["src/*.txt"]
outputs = ["generated/a.txt", "generated/env.txt"]
build = ["sh", "-c", "printf A > generated/a.txt; printf '%s|%s|%s|%s|%s' \"$SUNDAE_TARGET\" \"$SUNDAE_PROFILE\" \"$SUNDAE_OUT_DIR\" \"$SUNDAE_MANIFEST_PATH\" \"$(pwd -P)\" > generated/env.txt"]

[[hooks]]
name = "independent"
outputs = ["other.txt"]
build = ["sh", "-c", "printf I > other.txt"]
"#,
    )
    .unwrap();
    let plan = plan_for_target(&config, "web").unwrap();
    let context = context(dir.path(), "web");
    let report = run_hooks(&plan, &context).unwrap();

    assert_eq!(report.executed(), ["producer", "consumer", "independent"]);
    assert!(report.skipped().is_empty());
    assert_eq!(dir.read("generated/b.txt"), "A");
    assert_eq!(dir.read("other.txt"), "I");

    let canonical_root = fs::canonicalize(dir.path()).unwrap();
    let expected_env = format!(
        "web|release|{}|{}|{}",
        dir.path().join("dist").display(),
        dir.path().join("Cargo.toml").display(),
        canonical_root.display()
    );
    assert_eq!(dir.read("generated/env.txt"), expected_env);

    let manifest: HookManifest =
        serde_json::from_str(&fs::read_to_string(hook_manifest_path(&context)).unwrap()).unwrap();
    assert_eq!(manifest.target, "web");
    assert_eq!(manifest.profile, "release");
    assert_eq!(
        manifest
            .hooks
            .iter()
            .map(|entry| entry.name.as_str())
            .collect::<Vec<_>>(),
        ["producer", "consumer", "independent"]
    );

    let producer = &plan.hooks()[0];
    assert!(!hook_needs_run(producer, &context).unwrap());
    let snapshot = InputSnapshot::capture(producer, &context).unwrap();
    assert!(snapshot.files.contains_key("src/input.txt"));
    assert!(
        snapshot
            .files
            .keys()
            .all(|path| !path.starts_with("generated/"))
    );
}

#[test]
fn failed_hook_reports_context_and_leaves_no_current_stamp_or_manifest() {
    let dir = TempDir::new();
    let config = Config::parse(
        r#"
[[hooks]]
name = "flaky"
outputs = ["out.txt"]
build = ["sh", "-c", "if [ -f fail ]; then echo first >&2; echo boom >&2; exit 7; fi; printf ok > out.txt"]
"#,
    )
    .unwrap();
    let plan = plan_for_target(&config, "native").unwrap();
    let context = context(dir.path(), "native");

    run_hooks(&plan, &context).unwrap();
    assert!(hook_manifest_path(&context).exists());
    assert!(!hook_needs_run(&plan.hooks()[0], &context).unwrap());

    dir.write("fail", "1");
    let error = run_hooks(&plan, &context).unwrap_err();
    match &error {
        HookError::Failed {
            hook,
            command,
            cwd,
            status,
            stderr_tail,
        } => {
            assert_eq!(hook, "flaky");
            assert_eq!(status, "7");
            assert_eq!(cwd, dir.path());
            assert!(command.contains("sh -c"), "{command}");
            assert_eq!(stderr_tail, &["first", "boom"]);
        }
        other => panic!("expected hook failure, got {other:?}"),
    }
    let text = error.to_string();
    assert!(text.contains("hook `flaky` failed"), "{text}");
    assert!(text.contains("boom"), "{text}");
    assert!(text.contains("first"), "{text}");

    assert!(!hook_manifest_path(&context).exists());
    assert!(hook_needs_run(&plan.hooks()[0], &context).unwrap());
    assert!(dir.exists("out.txt"));
    // A failed hook stops later hooks from running.
    assert!(run_hooks(&plan, &context).is_err());
}

#[test]
fn spawn_and_output_diagnostics_are_specific() {
    let dir = TempDir::new();
    let missing_output_config = Config::parse(
        r#"
[[hooks]]
name = "missing-output"
outputs = ["expected.txt"]
build = ["sh", "-c", "true"]
"#,
    )
    .unwrap();
    let context = context(dir.path(), "native");

    let spawn = run_hooks(
        &plan_for_target(
            &Config::parse(
                r#"
[[hooks]]
name = "missing-command"
build = ["definitely-not-a-sundae-command-xyz"]
"#,
            )
            .unwrap(),
            "native",
        )
        .unwrap(),
        &context,
    )
    .unwrap_err();
    match &spawn {
        HookError::Spawn {
            hook,
            program,
            missing,
            ..
        } => {
            assert_eq!(hook, "missing-command");
            assert_eq!(program, "definitely-not-a-sundae-command-xyz");
            assert!(*missing);
        }
        other => panic!("expected spawn failure, got {other:?}"),
    }
    let text = spawn.to_string();
    assert!(text.contains("hook `missing-command`"), "{text}");
    assert!(text.contains("not found on PATH"), "{text}");
    assert!(text.contains(&dir.path().display().to_string()), "{text}");

    let missing_output = run_hooks(
        &plan_for_target(&missing_output_config, "native").unwrap(),
        &context,
    )
    .unwrap_err();
    match &missing_output {
        HookError::MissingOutput { hook, output, path } => {
            assert_eq!(hook, "missing-output");
            assert_eq!(output, "expected.txt");
            assert_eq!(path, &dir.path().join("expected.txt"));
        }
        other => panic!("expected missing output, got {other:?}"),
    }
    assert!(!hook_manifest_path(&context).exists());
}

#[test]
fn shell_hooks_and_incremental_stamps_ignore_self_triggered_outputs() {
    let dir = TempDir::new();
    dir.write("gen/keep.txt", "keep");
    let config = Config::parse(
        r#"
[[hooks]]
name = "shell"
outputs = ["shell.txt"]
build = ["printf from-shell > shell.txt"]
shell = true

[[hooks]]
name = "watcher"
watch = ["gen/**"]
outputs = ["gen/out.txt"]
build = ["sh", "-c", "cat gen/keep.txt > gen/out.txt"]
"#,
    )
    .unwrap();
    let plan = plan_hooks(&config.hooks).unwrap();
    let context = context(dir.path(), "native");

    let first = run_hooks_incremental(&plan, &context).unwrap();
    assert_eq!(first.executed(), ["shell", "watcher"]);
    assert_eq!(dir.read("shell.txt"), "from-shell");
    assert_eq!(dir.read("gen/out.txt"), "keep");

    let second = run_hooks_incremental(&plan, &context).unwrap();
    assert!(second.executed().is_empty());
    assert_eq!(second.skipped(), ["shell", "watcher"]);

    // Changing only the hook's own output does not retrigger it.
    dir.write("gen/out.txt", "changed by someone else");
    let third = run_hooks_incremental(&plan, &context).unwrap();
    assert!(third.executed().is_empty());

    // Changing a watched input does retrigger it, and the output is replaced.
    dir.write("gen/keep.txt", "updated");
    let fourth = run_hooks_incremental(&plan, &context).unwrap();
    assert_eq!(fourth.executed(), ["watcher"]);
    assert_eq!(fourth.skipped(), ["shell"]);
    assert_eq!(dir.read("gen/out.txt"), "updated");

    // Deleting a declared output also forces a rerun.
    fs::remove_file(dir.path().join("gen/out.txt")).unwrap();
    let fifth = run_hooks_incremental(&plan, &context).unwrap();
    assert_eq!(fifth.executed(), ["watcher"]);
}

#[test]
fn precompile_runs_changed_hooks_and_reports_cargo_dependencies() {
    let dir = TempDir::new();
    dir.write("src/a.txt", "one");
    dir.write(
        "sundae.toml",
        r#"
[[hooks]]
name = "gen"
watch = ["src/*.txt"]
outputs = ["generated/out.txt"]
build = ["sh", "-c", "cat src/a.txt > generated/out.txt"]
"#,
    );
    let config_path = dir.path().join("sundae.toml");
    let manifest_path = dir.path().join("Cargo.toml");
    let output_dir = dir.path().join("dist");

    let first =
        prepare_pre_compile(&config_path, "native", "debug", &output_dir, &manifest_path).unwrap();
    assert_eq!(first.hook_report.executed(), ["gen"]);
    assert_eq!(dir.read("generated/out.txt"), "one");
    assert!(first.rerun_if_changed.contains(&config_path));
    assert!(
        first
            .rerun_if_changed
            .contains(&dir.path().join("src/a.txt"))
    );
    assert!(first.stamp_path.exists());

    let second =
        prepare_pre_compile(&config_path, "native", "debug", &output_dir, &manifest_path).unwrap();
    assert!(second.hook_report.executed().is_empty());
    assert_eq!(second.hook_report.skipped(), ["gen"]);

    dir.write("src/a.txt", "two");
    let third =
        prepare_pre_compile(&config_path, "native", "debug", &output_dir, &manifest_path).unwrap();
    assert_eq!(third.hook_report.executed(), ["gen"]);
    assert_eq!(dir.read("generated/out.txt"), "two");
}

#[test]
fn precompile_generates_asset_manifest_after_hooks_and_tracks_assets() {
    let dir = TempDir::new();
    dir.write(
        "sundae.toml",
        r#"
[app]
assets = "assets"

[[hooks]]
name = "icons"
outputs = ["assets/generated/icon.txt"]
build = ["sh", "-c", "printf generated > assets/generated/icon.txt"]
"#,
    );
    dir.write("assets/static.txt", "one");
    let config_path = dir.path().join("sundae.toml");
    let manifest_path = dir.path().join("Cargo.toml");
    let output_dir = dir.path().join("dist");

    let first =
        prepare_pre_compile(&config_path, "web", "release", &output_dir, &manifest_path).unwrap();
    assert_eq!(first.hook_report.executed(), ["icons"]);
    let assets = first.asset_manifest.as_ref().unwrap();
    assert_eq!(
        assets
            .manifest
            .entries()
            .iter()
            .map(|entry| entry.logical.as_str())
            .collect::<Vec<_>>(),
        ["/assets/generated/icon.txt", "/assets/static.txt"]
    );
    assert_eq!(
        assets
            .manifest
            .find("/assets/generated/icon.txt")
            .unwrap()
            .hash,
        hash_hex(b"generated")
    );
    assert_eq!(
        assets.manifest.find("/assets/static.txt").unwrap().hash,
        hash_hex(b"one")
    );
    assert!(assets.manifest_path.exists());
    let written: serde_json::Value =
        serde_json::from_slice(&fs::read(&assets.manifest_path).unwrap()).unwrap();
    assert_eq!(written["entries"].as_array().unwrap().len(), 2);
    assert!(
        first
            .rerun_if_changed
            .contains(&dir.path().join("assets/static.txt"))
    );
    assert!(
        first
            .rerun_if_changed
            .contains(&dir.path().join("assets/generated/icon.txt"))
    );

    // Hook and manifest are incremental, but a changed asset updates the hash.
    let second =
        prepare_pre_compile(&config_path, "web", "release", &output_dir, &manifest_path).unwrap();
    assert_eq!(second.hook_report.skipped(), ["icons"]);
    assert_eq!(
        second
            .asset_manifest
            .as_ref()
            .unwrap()
            .manifest
            .find("/assets/static.txt")
            .unwrap()
            .hash,
        hash_hex(b"one")
    );

    dir.write("assets/static.txt", "two");
    let third =
        prepare_pre_compile(&config_path, "web", "release", &output_dir, &manifest_path).unwrap();
    assert_eq!(third.hook_report.skipped(), ["icons"]);
    let manifest = &third.asset_manifest.as_ref().unwrap().manifest;
    assert_eq!(
        manifest.find("/assets/static.txt").unwrap().hash,
        hash_hex(b"two")
    );

    let copied = copy_manifest_assets(dir.path(), manifest, &output_dir).unwrap();
    assert_eq!(copied.len(), 2);
    let static_entry = manifest.find("/assets/static.txt").unwrap();
    assert_eq!(
        fs::read(output_dir.join(&static_entry.emitted)).unwrap(),
        b"two"
    );
}

#[test]
fn build_errors_wrap_config_and_plan_errors() {
    let dir = TempDir::new();
    dir.write(
        "sundae.toml",
        r#"
[[hooks]]
name = "a"
watch = ["b.txt"]
outputs = ["a.txt"]
build = ["true"]

[[hooks]]
name = "b"
watch = ["a.txt"]
outputs = ["b.txt"]
build = ["true"]
"#,
    );
    let error = prepare_pre_compile(
        &dir.path().join("sundae.toml"),
        "native",
        "debug",
        &dir.path().join("dist"),
        &dir.path().join("Cargo.toml"),
    )
    .unwrap_err();
    assert!(matches!(error, BuildError::Plan(_)));
    assert!(error.to_string().contains("cycle: a -> b -> a"));
}

#[cfg(unix)]
fn process_alive(pid: u32) -> bool {
    use nix::sys::signal::kill;
    use nix::unistd::Pid;
    if kill(Pid::from_raw(pid as i32), None).is_err() {
        return false;
    }
    if let Ok(stat) = fs::read_to_string(format!("/proc/{pid}/stat"))
        && let Some((_, rest)) = stat.rsplit_once(')')
    {
        // A zombie has exited; the container's init may not reap it promptly.
        return !rest.trim_start().starts_with('Z');
    }
    true
}

#[cfg(unix)]
#[test]
fn build_hook_cleans_up_background_children_in_its_process_group() {
    let dir = TempDir::new();
    let config = Config::parse(
        r#"
[[hooks]]
name = "background"
outputs = ["child.pid"]
build = ["sh", "-c", "sleep 60 & echo $! > child.pid"]
"#,
    )
    .unwrap();
    let plan = plan_for_target(&config, "native").unwrap();
    let context = context(dir.path(), "native");
    run_hooks(&plan, &context).unwrap();
    let child_pid: u32 = dir.read("child.pid").trim().parse().unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    while std::time::Instant::now() < deadline && process_alive(child_pid) {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        !process_alive(child_pid),
        "background build hook child survived"
    );
}

#[cfg(unix)]
#[test]
fn dev_hook_waits_for_outputs_and_cleans_up_its_process_group() {
    let dir = TempDir::new();
    let hook = Hook {
        name: "watcher".to_owned(),
        targets: None,
        watch: Vec::new(),
        outputs: vec!["ready.done".to_owned(), "child.pid".to_owned()],
        build: vec!["true".to_owned()],
        dev: Some(vec![
            "sh".to_owned(),
            "-c".to_owned(),
            "echo boot; sleep 60 & echo $! > child.pid; echo ready > ready.done; wait".to_owned(),
        ]),
        shell: false,
    };
    let context = context(dir.path(), "web");
    let mut process = DevHook::spawn(&hook, &context).unwrap();
    process.wait_until_ready(Duration::from_secs(5)).unwrap();
    assert_eq!(dir.read("ready.done"), "ready\n");

    let child_pid: u32 = dir.read("child.pid").trim().parse().unwrap();
    assert!(process_alive(child_pid));
    assert!(process.is_running());
    let log = process.log_lines();
    assert!(
        log.iter().any(|line| line.starts_with("[watcher] boot")),
        "{log:?}"
    );

    process.terminate().unwrap();
    for _ in 0..100 {
        if !process_alive(child_pid) {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!process_alive(child_pid), "background child survived");
}

#[test]
fn dev_hook_reports_missing_command_exit_timeout_and_missing_dev_command() {
    let dir = TempDir::new();
    let context = context(dir.path(), "web");

    let no_dev = Hook {
        name: "no-dev".to_owned(),
        targets: None,
        watch: Vec::new(),
        outputs: Vec::new(),
        build: vec!["true".to_owned()],
        dev: None,
        shell: false,
    };
    assert!(matches!(
        DevHook::spawn(&no_dev, &context),
        Err(HookError::MissingDevCommand { .. })
    ));

    let exiting = Hook {
        name: "exiting".to_owned(),
        targets: None,
        watch: Vec::new(),
        outputs: vec!["never.txt".to_owned()],
        build: vec!["true".to_owned()],
        dev: Some(vec!["sh".to_owned(), "-c".to_owned(), "exit 4".to_owned()]),
        shell: false,
    };
    let mut process = DevHook::spawn(&exiting, &context).unwrap();
    let error = process
        .wait_until_ready(Duration::from_secs(2))
        .unwrap_err();
    assert!(matches!(error, HookError::DevExited { status, .. } if status == "4"));
    process.terminate().unwrap();

    let slow = Hook {
        name: "slow".to_owned(),
        targets: None,
        watch: Vec::new(),
        outputs: vec!["never.txt".to_owned()],
        build: vec!["true".to_owned()],
        dev: Some(vec!["sh".to_owned(), "-c".to_owned(), "sleep 5".to_owned()]),
        shell: false,
    };
    let mut process = DevHook::spawn(&slow, &context).unwrap();
    let error = process
        .wait_until_ready(Duration::from_millis(60))
        .unwrap_err();
    match error {
        HookError::ReadinessTimeout {
            hook,
            outputs,
            timeout,
        } => {
            assert_eq!(hook, "slow");
            assert_eq!(outputs, ["never.txt"]);
            assert_eq!(timeout, Duration::from_millis(60));
        }
        other => panic!("expected readiness timeout, got {other:?}"),
    }
    process.terminate().unwrap();

    assert_eq!(restart_backoff(0), Duration::from_millis(100));
    assert_eq!(restart_backoff(1), Duration::from_millis(200));
    assert_eq!(restart_backoff(20), Duration::from_millis(5_000));
}
