use std::process::ExitCode;

use sundae_cli::{CliError, DevReport, Execution, execute};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match execute(&args).and_then(print_execution) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn print_execution(execution: Execution) -> Result<(), CliError> {
    match execution {
        Execution::Help(text) | Execution::Version(text) => println!("{text}"),
        Execution::New(report) => {
            println!(
                "Created `{}` project `{}` at {}",
                report.template.as_str(),
                report.package_name,
                report.root.display()
            );
            for file in &report.files {
                println!("  {}", file.display());
            }
        }
        Execution::Build(report) => {
            for log in &report.logs {
                println!("{}", log.message);
            }
            println!("Built `{}` ({})", report.target, report.profile);
            if let Some(directory) = &report.artifacts.served_directory {
                println!("  served: {}", directory.display());
            }
            if let Some(runnable) = &report.artifacts.runnable {
                println!("  runnable: {}", runnable.program.display());
            }
            for output in &report.artifacts.outputs {
                println!("  output: {}", output.display());
            }
        }
        Execution::Dev(report) => run_dev(report)?,
    }
    Ok(())
}

fn run_dev(report: DevReport) -> Result<(), CliError> {
    for log in &report.logs {
        println!("{}", log.message);
    }
    let DevReport { session, .. } = report;
    if let Some(url) = session.url() {
        println!("dev server: {url}");
    }
    if let Some(runnable) = session.runnable().cloned() {
        println!("running: {}", runnable.program.display());
        let status = runnable.to_command().status().map_err(|error| {
            CliError::new(format!(
                "could not run `{}`: {error}",
                runnable.program.display()
            ))
        })?;
        session.stop();
        if !status.success() {
            return Err(CliError::new(format!(
                "dev process exited with status {status}"
            )));
        }
        Ok(())
    } else {
        println!("Press Ctrl+C to stop");
        // The target owns the running server/process and cleans it up on exit;
        // keep the session alive until the user terminates the CLI.
        loop {
            std::thread::sleep(std::time::Duration::from_secs(3600));
        }
    }
}
