//! Launcher for the custom-driver validation app.
//!
//! This binary wires the app model in this crate to the custom driver crate in
//! `examples/ledger/driver`. The driver owns the iced loop, typed configuration,
//! and the persisted history file; nothing here imports `sundae` directly.

use std::path::PathBuf;

use ledger::routes;

fn main() -> ledger_driver::iced::Result {
    // Kept beside the crate so relaunching from any working directory restores
    // the same history stack.
    let history_file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("ledger-history.txt");
    ledger_driver::run_app::<routes::App>(
        ledger_driver::Config::new("Ledger")
            .with_history_file(history_file)
            .with_window_size(960.0, 720.0)
            .with_font(include_bytes!("../assets/LedgerSans.ttf"))
            .with_default_font(ledger_driver::iced::Font::with_name("Cantarell")),
    )
}
