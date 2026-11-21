//! The `webcraft-cli` command line, for scripts, CI and agents: what the editor does, from a shell.
//!
//! - `export [--target html|eleventy|hugo|jekyll|astro|askama|react|solid|vue|svelte|web-components] [--styles plain|tailwind] <SITE.webcraft> <OUT_DIR>` writes a site as HTML and CSS files, or as a project for a template system or a component framework, with semantic classes and a stylesheet or with utility classes (Tailwind).
//! - `check <SITE.webcraft> [--json] [--strict]` lists the problems a designer should see.
//! - `apply <SITE.webcraft> <COMMANDS.json> [--out FILE] [--page SLUG]` applies edit commands, all or nothing.
//! - `import <FOLDER> <OUT.webcraft> [--json]` reads a folder of HTML files and a stylesheet into a site.
//! - `schema command|file` prints the JSON Schema of a command or of a site file.
//! - `mcp [--headless]` serves the MCP tools over stdio, to the open WebCraft window (see `webcraft-mcp`).
//!
//! Everything that comes from a file is hostile: sizes are limited, nothing is trusted because it
//! parsed (every command is judged by `webcraft_edit::Document::apply`), and nothing panics.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

mod folder;
mod run;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};
use webcraft_export::Styles;
use webcraft_export::targets::Target;

/// The `--target` value: one of the ids `Target` names.
fn parse_target(text: &str) -> Result<Target, String> {
    Target::parse(text).ok_or_else(|| {
        let ids: Vec<&str> = Target::ALL.iter().map(|t| t.id()).collect();
        format!("unknown target {text:?}; choose one of {}", ids.join(", "))
    })
}

/// The `--styles` value: one of the ids `Styles` names.
fn parse_styles(text: &str) -> Result<Styles, String> {
    Styles::parse(text).ok_or_else(|| {
        let ids: Vec<&str> = Styles::ALL.iter().map(|s| s.id()).collect();
        format!("unknown styles {text:?}; choose one of {}", ids.join(", "))
    })
}

#[derive(Parser)]
#[command(name = "webcraft-cli", version, about = "Command line tools for WebCraft sites")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum Which {
    /// The schema of one edit command (apply reads an array of them)
    Command,
    /// The schema of a .webcraft file
    File,
}

#[derive(Subcommand)]
enum Command {
    /// Write a site as HTML and CSS files, or as a project for a template system or a component framework
    Export {
        /// What to write: html (the default), eleventy, hugo, jekyll, astro, askama, react, solid, vue, svelte or web-components
        #[arg(long, default_value = "html", value_parser = parse_target)]
        target: Target,
        /// How classes are written: plain (semantic classes and a stylesheet, the default) or tailwind (utility classes and a Tailwind build)
        #[arg(long, default_value = "plain", value_parser = parse_styles)]
        styles: Styles,
        /// The .webcraft file to read
        site: PathBuf,
        /// The folder to write into; it is created if it does not exist
        out_dir: PathBuf,
    },
    /// List what a designer should look at in a site, one sentence a line
    Check {
        /// The .webcraft file to read
        site: PathBuf,
        /// Print a JSON array of {page, path, problem} instead
        #[arg(long)]
        json: bool,
        /// Exit 1 when there are any problems
        #[arg(long)]
        strict: bool,
    },
    /// Apply an array of edit commands to a site, in order, all or nothing
    Apply {
        /// The .webcraft file to read
        site: PathBuf,
        /// A JSON file holding an array of commands (see `schema command`)
        commands: PathBuf,
        /// Write here instead of over the site file
        #[arg(long)]
        out: Option<PathBuf>,
        /// The page element commands act on, by its slug (default: the first page)
        #[arg(long)]
        page: Option<String>,
    },
    /// Read a folder of .html files and a style.css into a new site file, and say what was not kept
    Import {
        /// The folder of the site
        folder: PathBuf,
        /// The .webcraft file to write; it must not exist
        out: PathBuf,
        /// Print the report as JSON
        #[arg(long)]
        json: bool,
    },
    /// Print a JSON Schema
    Schema {
        /// Which one
        which: Which,
    },
    /// Serve MCP over stdio: the tools of the site open in the WebCraft window, for an AI agent
    Mcp {
        /// Don't look for the window: answer every call with a sentence saying it is needed
        #[arg(long)]
        headless: bool,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::Export { target, styles, site, out_dir } => run::export(&site, &out_dir, target, styles),
        Command::Check { site, json, strict } => run::check(&site, json, strict),
        Command::Apply { site, commands, out, page } => run::apply(&site, &commands, out.as_deref(), page.as_deref()),
        Command::Import { folder, out, json } => run::import(&folder, &out, json),
        Command::Schema { which } => run::schema(which),
        Command::Mcp { headless } => run::mcp(headless),
    };
    match result {
        Ok(code) => code,
        Err(message) => {
            eprintln!("webcraft-cli: {message}");
            ExitCode::from(1)
        }
    }
}
