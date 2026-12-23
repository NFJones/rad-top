//! rad-top: an API-only, read-only Radiance dashboard.
mod api;
mod app;
mod credentials;
mod demo;
mod telemetry;
mod ui;

use clap::Parser;
use std::{path::PathBuf, process::ExitCode};

#[derive(Parser)]
#[command(version, about)]
struct Options {
    /// Radiance base URL (HTTPS required outside loopback).
    #[arg(long, env = "RAD_TOP_URL", default_value = credentials::LOCAL_URL)]
    url: String,
    /// Override RADIANCE_API_KEY and the saved local key with a private key file.
    #[arg(long, env = "RAD_TOP_KEY_FILE")]
    key_file: Option<PathBuf>,
    /// Prompt privately to save or replace this user's local Radiance key and exit.
    #[arg(long, conflicts_with_all = ["demo", "once", "key_file", "forget_key"])]
    save_key: bool,
    /// Remove this user's saved local key and exit (does not revoke the key).
    #[arg(long, conflicts_with_all = ["demo", "once", "key_file"])]
    forget_key: bool,
    /// Cycle synthetic workloads without accessing credentials or the network.
    #[arg(long)]
    demo: bool,
    /// Draw one plain-text snapshot and exit.
    #[arg(long)]
    once: bool,
    /// Use only ASCII for the interface.
    #[arg(long)]
    ascii: bool,
    /// Disable color (also honors NO_COLOR).
    #[arg(long)]
    no_color: bool,
    /// Use terminal colors or a paired dark/light palette.
    #[arg(long, value_enum, default_value_t)]
    theme: ui::Theme,
}

#[tokio::main(worker_threads = 2)]
async fn main() -> ExitCode {
    let options = Options::parse();
    let result = if options.save_key || options.forget_key {
        credentials::manage(&options.url, options.save_key)
    } else {
        app::run(options).await
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("rad-top: {message}");
            ExitCode::FAILURE
        }
    }
}
