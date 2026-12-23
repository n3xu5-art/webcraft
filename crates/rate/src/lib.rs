//! The rated catalogue (`docs/design.md` §15): entries, their test scripts, the rating run in headless
//! Chromium and the records it writes. `cargo xtask rate` runs it; `cargo xtask ci` re-checks what needs no browser.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

pub mod catalogue;
pub mod checks;
pub mod data;
pub mod driver;
pub mod fixture;
pub mod html;
pub mod observe;
pub mod record;
pub mod run;
pub mod script;
pub mod serve;
