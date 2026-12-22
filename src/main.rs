//! rad-top: an API-only, read-only Radiance dashboard.
mod api;
mod app;
mod demo;
mod telemetry;
mod ui;

use clap::Parser;
use std::{path::PathBuf, process::ExitCode};

#[derive(Parser)]
#[command(version, about)]
struct Options {
    /// Radiance base URL (HTTPS required outside loopback).
    #[arg(long, env = "RAD_TOP_URL", default_value = "http://127.0.0.1:8000")]
    url: String,
    /// Private single-line bearer key file. Otherwise use RADIANCE_API_KEY.
    #[arg(long, env = "RAD_TOP_KEY_FILE")]
    key_file: Option<PathBuf>,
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
}

#[tokio::main(worker_threads = 2)]
async fn main() -> ExitCode {
    let options = Options::parse();
    match app::run(options).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("rad-top: {message}");
            ExitCode::FAILURE
        }
    }
}
