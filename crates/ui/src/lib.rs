//! The WebCraft editor window: the six areas of `docs/editor.md` §4 as named, keyboard-reachable
//! regions, the menus and shortcuts, files and undo. The panels' contents come in later briefs.
//!
//! This crate draws with egui and reads and changes the document through `webcraft-edit`. It
//! touches no file system, thread or dialog: those go through [`Files`], which the desktop app
//! implements. Every string a person sees goes through [`tr`].
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

mod app;
mod areas;
mod asked;
mod backend_area;
mod backend_inspector;
mod blocks;
mod canvas;
mod code;
mod colours;
mod columns;
mod commands;
mod control;
mod dialog;
mod discard;
mod drawing;
mod export_dialog;
mod files;
#[cfg(feature = "publish")]
mod files_area;
mod fits;
mod flow_edit;
mod handover;
mod i18n;
mod insert_search;
mod island;
mod layers;
mod layout_dialog;
mod listbox;
#[cfg(feature = "live-edit")]
mod live_edit;
mod measure;
mod media_pick;
mod narrow;
mod node_layout;
mod nodes;
mod notes;
mod outline;
mod pages;
mod pick;
mod picture;
mod preferences;
mod prefs;
mod problems;
mod properties;
#[cfg(feature = "publish")]
mod publish;
#[cfg(not(feature = "publish"))]
#[path = "publish_off.rs"]
mod publish;
mod rating;
mod regions;
mod samples;
mod services;
mod shared_part;
mod signin;
mod site;
mod tabs;
mod tags;
mod third_party;
mod tips;
mod tour;
mod tree;
mod widget_tools;
mod widgets;

pub use app::App;
pub use areas::{Area, AreaSizes};
pub use canvas::CanvasColours;
pub use control::{MAX_COMMANDS, TOOLS};
pub use craft_keymap::{CommandRef, Platform};
/// What the window's runtime is installed with ([`App::install`]).
pub use craft_ui::{InstallError, InstallSpec};
pub use export_dialog::ExportDialog;
pub use files::{Answer, Ask, Choice, FileInfo, Files, MAX_PICTURE_BYTES, MediaPick, NotesFolder, OpenedSite, SiteFiles};
pub use i18n::{AUTO as LANGUAGE_AUTO, languages, ltr, set_language, stop, tc, tf, tr};
pub use preferences::PrefsDialog;
pub use prefs::Prefs;
pub use regions::Region;
pub use site::blank_site;
pub use third_party::set_clock;
pub use tour::TourProgress;
pub use webcraft_export::targets::Target;
pub use webcraft_export::{ReviewOptions, Styles};
#[cfg(feature = "publish")]
pub use webcraft_publish::{Reply as PublishReply, Request as PublishRequest};
