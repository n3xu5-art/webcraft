//! `cargo xtask ci`: the gate. Formatting, lints with warnings as errors, then every test.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::process::{Command, ExitCode};

fn run(args: &[&str]) -> bool {
    eprintln!("xtask: cargo {}", args.join(" "));
    matches!(Command::new(env!("CARGO")).args(args).status(), Ok(s) if s.success())
}

fn main() -> ExitCode {
    let task = std::env::args().nth(1).unwrap_or_default();
    if task != "ci" {
        eprintln!("usage: cargo xtask ci");
        return ExitCode::from(2);
    }
    let steps: [&[&str]; 3] = [
        &["fmt", "--all", "--check"],
        &["clippy", "--workspace", "--all-targets", "--locked", "--", "-D", "warnings"],
        &["test", "--workspace", "--locked"],
    ];
    for step in steps {
        if !run(step) {
            eprintln!("xtask: FAIL");
            return ExitCode::FAILURE;
        }
    }
    eprintln!("xtask: PASS");
    ExitCode::SUCCESS
}
