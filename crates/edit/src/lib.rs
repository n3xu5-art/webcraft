//! The document WebCraft edits: the site, the open page, the selection, the commands that change
//! them, and undo and redo. No user interface, no file system, no clock. The app sends commands
//! and draws what it reads back.
//!
//! Every change to the site is a [`Command`] sent to [`Document::apply`]. A command is checked
//! first and then applied whole, or refused with an [`EditError`] that leaves the site as it was.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

mod apply;
mod backend;
mod command;
mod document;
mod error;
pub mod guide;
pub mod notes;
mod path;
mod roles;
mod sealing;

pub use apply::{next_drawn_rect, valid_language, valid_slug};
pub use command::{After, Command};
pub use document::{Document, HISTORY_LIMIT};
pub use error::EditError;
pub use sealing::agent_keeps_sealing;

/// Child indices from the page body down to an element (`[1, 0, 2]`). `[]` is the page body
/// itself. It is valid only as a parent (for [`Command::Add`] and [`Command::Move`]).
pub type ElementPath = Vec<usize>;
