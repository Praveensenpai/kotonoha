mod ai;
mod anki;
mod bundle;
mod commands;
mod config;
mod db;
mod dict;
mod doctor;
mod domain;
mod format;
mod gui;
mod media;
mod miner;
mod nlp;
mod preparation;
mod providers;
mod queue;
mod reports;
mod session;
mod srt;

pub mod ui_types {
    slint::include_modules!();
}

use anyhow::Result;

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if matches!(
        args.first().map(String::as_str),
        Some("--doctor" | "doctor")
    ) {
        std::process::exit(doctor::run(&args[1..]).await?);
    }

    let _ = crate::queue::ensure_mpv_companion_script_installed();

    let Some(mode) = commands::handle_cli_args(&args).await? else {
        return Ok(());
    };

    let handle = tokio::runtime::Handle::current();
    gui::run_gui(mode, handle)
}
