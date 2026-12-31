use std::process::ExitCode;

fn main() -> ExitCode {
    let mut registry = sundae_cli::DriverRegistry::new();
    registry.register(Box::new(sundae_vanilla_driver::VanillaDriver::new()));
    registry.register(Box::new(sundae_web_driver::WebDriver::new()));
    sundae_cli::run_and_print(&registry)
}
