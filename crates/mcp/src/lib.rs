//! What an agent or a script is told about WebCraft's data: the JSON Schema (draft 2020-12) of one
//! edit command and of a `.webcraft` file. They are written by hand, from the types of
//! `webcraft-edit` and `webcraft-model`, with `craft-mcp-server`'s helpers (`object`, `string`) where
//! they fit and `serde_json::json!` in the same style where they can't say it (`$defs`, `$ref`,
//! `oneOf`, `anyOf`, `const`, `enum`, numbers and arrays): one way to write a schema, no derive crate.
//! The two are published in `docs/schema/`; a test fails when those files differ from what this builds.
//!
//! A schema says what a program should write. Reading is looser by design (a field this release does
//! not know is ignored, so newer files still open) and nothing is trusted because it matches: every
//! command is still judged by `Document::apply`, and every file by `webcraft_model::file::from_json`.
//!
//! The MCP server is here too (WC-11b): [`tool_list`] is what an agent is offered, [`WebTools`] serves it
//! over stdio, and [`Config`] says how the CLI finds the open window (`live`). A tool call goes to the
//! person's open WebCraft window over craft-control's loopback channel and is answered by
//! `webcraft_ui::App::control`; there is no second way to edit a site.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

mod catalogue;
mod command;
mod file;
mod live;
mod model;
mod notes;
mod parts;
mod settings;
mod site_check;
mod tools;
mod window;

pub use catalogue::{CATALOGUE_HOST_PATTERN, CATALOGUE_ID_PATTERN, CATALOGUE_STEP_PATTERN, catalogue_entry_schema, catalogue_script_schema};
pub use command::command_schema;
pub use file::file_schema;
pub use live::{Config, HEADLESS, NOT_ALLOWED, WebTools, channel, serve};
pub use notes::review_notes_schema;
pub use settings::{APP_ID, AgentPrefs, LimitPrefs, install_app_limits, read_agent_settings, read_app_limits, settings_dir, webcraft_agent_defaults};
pub use site_check::site_check_schema;
pub use tools::{MAX_COMMANDS, TOOL_NAMES, effect, tool_list};
pub use window::{WindowProtocol, handle, hub};
