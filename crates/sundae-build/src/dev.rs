use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, UNIX_EPOCH};

use walkdir::WalkDir;

use crate::config::Hook;
use crate::run::{HookContext, HookError, ManagedChild, ensure_output_parents, spawn_hook_command};

/// A running long-running development hook process.
///
/// The process is started in its own process group on Unix and its own Job
/// Object on Windows, output readers prefix captured lines with the hook name,
/// readiness waits for declared outputs to appear or change since spawn, and
/// [`DevHook::terminate`] kills the entire process tree.
pub struct DevHook {
    name: String,
    child: ManagedChild,
    pid: u32,
    outputs: Vec<(String, PathBuf, Option<OutputFingerprint>)>,
    log: Arc<Mutex<Vec<String>>>,
    readers: Vec<JoinHandle<()>>,
}

impl DevHook {
    /// Start a hook's long-running `dev` command.
    pub fn spawn(hook: &Hook, context: &HookContext) -> Result<Self, HookError> {
        if hook.dev_command().is_none() {
            return Err(HookError::MissingDevCommand {
                hook: hook.name.clone(),
            });
        }
        ensure_output_parents(hook, context)?;
        let outputs = hook
            .outputs
            .iter()
            .map(|output| {
                let resolved = context.app_root.join(output);
                let baseline = fingerprint_output(&resolved);
                (output.clone(), resolved, baseline)
            })
            .collect();

        let mut child = spawn_hook_command(hook, context, true)?;
        let pid = child.id();
        let log = Arc::new(Mutex::new(Vec::new()));
        let prefix = format!("[{}] ", hook.name);
        let mut readers = Vec::new();
        let (stdout, stderr) = {
            let inner = child.inner();
            (inner.stdout.take(), inner.stderr.take())
        };
        if let Some(stdout) = stdout {
            readers.push(spawn_prefixed_reader(
                stdout,
                prefix.clone(),
                Arc::clone(&log),
            ));
        }
        if let Some(stderr) = stderr {
            readers.push(spawn_prefixed_reader(stderr, prefix, Arc::clone(&log)));
        }

        Ok(Self {
            name: hook.name.clone(),
            child,
            pid,
            outputs,
            log,
            readers,
        })
    }

    /// The OS process id of the dev command.
    pub fn pid(&self) -> u32 {
        self.pid
    }

    /// Whether the main dev process is still running.
    pub fn is_running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    /// Captured prefixed output lines.
    pub fn log_lines(&self) -> Vec<String> {
        self.log.lock().expect("dev log lock poisoned").clone()
    }

    /// Wait until the process is alive and every declared output has appeared
    /// or changed since the process was spawned.
    pub fn wait_until_ready(&mut self, timeout: Duration) -> Result<(), HookError> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Ok(Some(status)) = self.child.try_wait() {
                return Err(HookError::DevExited {
                    hook: self.name.clone(),
                    status: status
                        .code()
                        .map(|code| code.to_string())
                        .unwrap_or_else(|| "terminated by signal".to_owned()),
                });
            }

            let ready = self.outputs.iter().all(|(_, path, baseline)| {
                let current = fingerprint_output(path);
                current.is_some() && current != *baseline
            });
            if ready {
                return Ok(());
            }

            if Instant::now() >= deadline {
                return Err(HookError::ReadinessTimeout {
                    hook: self.name.clone(),
                    outputs: self
                        .outputs
                        .iter()
                        .map(|(output, _, _)| output.clone())
                        .collect(),
                    timeout,
                });
            }
            thread::sleep(Duration::from_millis(10));
        }
    }

    /// Terminate the process group/job, reap the main child, and join output readers.
    pub fn terminate(&mut self) -> Result<(), HookError> {
        let _ = self.child.kill();
        let _ = self.child.wait();
        for reader in self.readers.drain(..) {
            let _ = reader.join();
        }
        Ok(())
    }
}

impl Drop for DevHook {
    fn drop(&mut self) {
        let _ = self.terminate();
    }
}

/// Exponential restart delay for a crashed dev hook.
///
/// Attempts start at 100 ms and double up to a 5 second cap.
pub fn restart_backoff(attempt: u32) -> Duration {
    let factor = 1u64.checked_shl(attempt.min(6)).unwrap_or(64);
    Duration::from_millis((100 * factor).min(5_000))
}

fn spawn_prefixed_reader<R: Read + Send + 'static>(
    reader: R,
    prefix: String,
    log: Arc<Mutex<Vec<String>>>,
) -> JoinHandle<()> {
    thread::spawn(move || {
        let buffered = BufReader::new(reader);
        for line in buffered.lines() {
            match line {
                Ok(line) => {
                    if let Ok(mut log) = log.lock() {
                        log.push(format!("{prefix}{line}"));
                    }
                }
                Err(_) => break,
            }
        }
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct OutputFingerprint {
    entries: u64,
    bytes: u64,
    latest_nanos: u128,
}

fn fingerprint_output(path: &Path) -> Option<OutputFingerprint> {
    let metadata = fs::metadata(path).ok()?;
    if metadata.is_file() {
        return Some(OutputFingerprint {
            entries: 1,
            bytes: metadata.len(),
            latest_nanos: modified_nanos(&metadata),
        });
    }
    if !metadata.is_dir() {
        return None;
    }

    let mut fingerprint = OutputFingerprint {
        entries: 0,
        bytes: 0,
        latest_nanos: modified_nanos(&metadata),
    };
    for entry in WalkDir::new(path).into_iter().filter_map(Result::ok) {
        if entry.file_type().is_file()
            && let Ok(metadata) = entry.metadata()
        {
            fingerprint.entries += 1;
            fingerprint.bytes += metadata.len();
            fingerprint.latest_nanos = fingerprint.latest_nanos.max(modified_nanos(&metadata));
        }
    }
    Some(fingerprint)
}

fn modified_nanos(metadata: &fs::Metadata) -> u128 {
    metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_nanos())
        .unwrap_or(0)
}
