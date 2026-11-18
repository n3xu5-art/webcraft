//! The `webcraft` command line. `webcraft export <SITE.webcraft> <OUT_DIR>` reads a site file and
//! writes its HTML and CSS files into `OUT_DIR`.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use webcraft_export::{check, write_to};
use webcraft_model::file::from_json;

#[derive(Parser)]
#[command(name = "webcraft", version, about = "Command line tools for WebCraft sites")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Write a site as HTML and CSS files
    Export {
        /// The .webcraft file to read
        site: PathBuf,
        /// The folder to write into; it is created if it does not exist
        out_dir: PathBuf,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::Export { site, out_dir } => export(&site, &out_dir),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("webcraft: {message}");
            ExitCode::from(1)
        }
    }
}

/// Reads the site, writes its files, prints the path of each one written, then warns about each
/// problem `check` finds (on stderr).
fn export(site: &Path, out_dir: &Path) -> Result<(), String> {
    let text = std::fs::read_to_string(site).map_err(|e| format!("{}: {e}", site.display()))?;
    let site = from_json(&text).map_err(|e| e.to_string())?;
    let files = write_to(&site, out_dir).map_err(|e| e.to_string())?;
    let mut stdout = std::io::stdout().lock();
    for file in &files {
        writeln!(stdout, "{}", file.path).map_err(|e| format!("could not print the list of files: {e}"))?;
    }
    stdout.flush().map_err(|e| format!("could not print the list of files: {e}"))?;
    // Warnings never change the exit code, so a failed write to stderr is ignored too.
    let mut stderr = std::io::stderr().lock();
    for problem in check(&site) {
        let _ = writeln!(stderr, "warning: {problem}");
    }
    Ok(())
}
