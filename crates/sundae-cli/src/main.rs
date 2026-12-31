use std::process::ExitCode;

fn main() -> ExitCode {
    let mut registry = sundae_cli::TargetRegistry::new();
    registry.register(Box::new(sundae_vanilla_target::NativeTarget::new()));
    registry.register(Box::new(sundae_web_target::WebTarget::new()));
    sundae_cli::run_and_print(&registry)
}
