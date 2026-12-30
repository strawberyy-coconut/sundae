use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use command_group::{CommandGroup, GroupChild};
use sundae_build::prepare_pre_compile;
use sundae_target::{CargoCommand, Debouncer, DirectoryWatcher, Profile, RunCommand, TargetError};

/// Owned configuration needed to watch, rebuild, and restart a native app.
#[derive(Clone, Debug)]
pub struct SupervisorConfig {
    /// Application root directory.
    pub app_root: PathBuf,
    /// Target output directory.
    pub output_dir: PathBuf,
    /// Package manifest path.
    pub manifest_path: PathBuf,
    /// Built executable path.
    pub binary_path: PathBuf,
    /// Build profile.
    pub profile: Profile,
    /// Preconfigured Cargo build command for rebuilds.
    pub cargo: CargoCommand,
    /// Runnable command used to spawn the app process.
    pub runnable: RunCommand,
    /// Paths to watch for source changes.
    pub watch_paths: Vec<PathBuf>,
}

impl SupervisorConfig {
    /// Build a supervisor configuration with default watched paths.
    pub fn new(
        app_root: impl Into<PathBuf>,
        output_dir: impl Into<PathBuf>,
        manifest_path: impl Into<PathBuf>,
        binary_path: impl Into<PathBuf>,
        profile: Profile,
        cargo: CargoCommand,
        runnable: RunCommand,
    ) -> Self {
        let app_root = app_root.into();
        let mut watch_paths = Vec::new();
        for candidate in ["src", "assets", "Cargo.toml", "sundae.toml"] {
            let path = app_root.join(candidate);
            if path.exists() {
                watch_paths.push(path);
            }
        }
        Self {
            app_root,
            output_dir: output_dir.into(),
            manifest_path: manifest_path.into(),
            binary_path: binary_path.into(),
            profile,
            cargo,
            runnable,
            watch_paths,
        }
    }
}

/// A background native development supervisor.
///
/// It runs the built app, polls source paths for changes, reruns hooks and the
/// asset manifest, rebuilds with Cargo, and restarts the app on success. The
/// previous process stays alive while a rebuild is in progress or if the
/// rebuild fails.
pub struct NativeSupervisor {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    logs: Arc<Mutex<Vec<String>>>,
}

impl NativeSupervisor {
    /// Start the initial app process and watcher thread.
    pub fn start(config: SupervisorConfig) -> Result<Self, TargetError> {
        if !config.binary_path.is_file() {
            return Err(TargetError::new(format!(
                "could not start native dev supervisor: binary `{}` does not exist",
                config.binary_path.display()
            )));
        }
        if config.watch_paths.is_empty() {
            return Err(TargetError::new(
                "native dev supervisor has no paths to watch",
            ));
        }
        let child = spawn_app(&config.runnable)?;
        let stop = Arc::new(AtomicBool::new(false));
        let logs = Arc::new(Mutex::new(Vec::new()));
        let thread_stop = Arc::clone(&stop);
        let thread_logs = Arc::clone(&logs);
        let thread = thread::spawn(move || run_supervisor(config, child, thread_stop, thread_logs));
        Ok(Self {
            stop,
            thread: Some(thread),
            logs,
        })
    }

    /// Captured supervisor log lines.
    pub fn logs(&self) -> Vec<String> {
        self.logs
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /// Stop the watcher, terminate the app process, and join the thread.
    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for NativeSupervisor {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn push_log(logs: &Arc<Mutex<Vec<String>>>, message: impl Into<String>) {
    logs.lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .push(message.into());
}

fn run_supervisor(
    config: SupervisorConfig,
    mut child: GroupChild,
    stop: Arc<AtomicBool>,
    logs: Arc<Mutex<Vec<String>>>,
) {
    let mut watcher = DirectoryWatcher::new(config.watch_paths.clone());
    let _ = watcher.poll();
    let mut debouncer = Debouncer::new(Duration::from_millis(150));
    push_log(&logs, "native dev supervisor watching for changes");

    while !stop.load(Ordering::SeqCst) {
        thread::sleep(Duration::from_millis(40));
        match watcher.poll() {
            Ok(changed) if !changed.is_empty() => {
                let names: Vec<String> = changed
                    .iter()
                    .map(|path| {
                        path.strip_prefix(&config.app_root)
                            .unwrap_or(path)
                            .display()
                            .to_string()
                    })
                    .collect();
                push_log(&logs, format!("change detected: {}", names.join(", ")));
                debouncer.notify(Instant::now());
            }
            Ok(_) => {}
            Err(error) => push_log(&logs, format!("watch error: {error}")),
        }

        if debouncer.should_run(Instant::now()) {
            push_log(&logs, "rebuilding native app");
            match rebuild(&config) {
                Ok(()) => {
                    kill_child(&mut child);
                    match spawn_app(&config.runnable) {
                        Ok(new_child) => {
                            child = new_child;
                            push_log(&logs, "native app restarted");
                        }
                        Err(error) => {
                            push_log(&logs, format!("restart failed: {error}"));
                        }
                    }
                }
                Err(error) => {
                    push_log(&logs, format!("rebuild failed: {error}"));
                }
            }
            // Ignore filesystem changes caused by the rebuild itself.
            let _ = watcher.poll();
        }
    }

    kill_child(&mut child);
    push_log(&logs, "native dev supervisor stopped");
}

fn rebuild(config: &SupervisorConfig) -> Result<(), TargetError> {
    let config_path = config.app_root.join("sundae.toml");
    let mut cargo = config.cargo.clone();
    if config_path.is_file() {
        let report = prepare_pre_compile(
            &config_path,
            "vanilla",
            config.profile.as_str(),
            &config.output_dir,
            &config.manifest_path,
        )
        .map_err(|error| TargetError::new(error.to_string()))?;
        if let Some(assets) = report.asset_manifest {
            cargo = cargo.env(
                "SUNDAE_ASSET_MANIFEST",
                assets.manifest_path.display().to_string(),
            );
        }
    }
    let output = cargo.to_command().output().map_err(|error| {
        TargetError::new(format!(
            "could not run cargo build during dev rebuild: {error}"
        ))
    })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let tail: Vec<&str> = stderr.lines().rev().take(12).collect();
        let tail: Vec<&str> = tail.into_iter().rev().collect();
        return Err(TargetError::new(format!(
            "cargo build failed with status {}: {}",
            output.status,
            tail.join(" | ")
        )));
    }
    if !config.binary_path.is_file() {
        return Err(TargetError::new(format!(
            "rebuild succeeded but expected binary `{}` is missing",
            config.binary_path.display()
        )));
    }
    Ok(())
}

fn spawn_app(runnable: &RunCommand) -> Result<GroupChild, TargetError> {
    let mut command = runnable.to_command();
    command.stdin(Stdio::null());
    command.group_spawn().map_err(|error| {
        TargetError::new(format!(
            "could not start native app `{}`: {error}",
            runnable.program.display()
        ))
    })
}

fn kill_child(child: &mut GroupChild) {
    let _ = child.kill();
    let _ = child.wait();
}
