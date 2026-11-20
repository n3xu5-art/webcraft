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
//! The WC-11b server will live here too.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

mod command;
mod file;
mod model;
mod parts;

pub use command::command_schema;
pub use file::file_schema;
