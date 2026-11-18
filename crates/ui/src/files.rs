//! What the editor asks of its surroundings: file pickers, files and messages. This crate touches
//! no file system, thread or dialog itself; the desktop app implements [`Files`] with native
//! dialogs and the file system, and tests implement it with a script.

use std::path::{Path, PathBuf};

use webcraft_model::Site;

/// A request that has been made and not yet answered. The implementation of [`Files`] makes one
/// up for each request it accepts and gives the same value back with the answer, so the editor
/// can tell which question an answer belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Ask(pub u64);

/// What a person chose when asked whether to keep unsaved changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Save,
    DontSave,
    Cancel,
}

/// The answer to an [`Ask`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    /// A file or folder was chosen (for `open`, `save_as` and `export_folder`).
    Path(PathBuf),
    /// The answer to `confirm_discard`.
    Choice(Choice),
    /// The person closed the picker without choosing.
    Cancelled,
    /// The question could not be asked; the text says why. The editor tells it as an error.
    Failed(String),
}

/// File actions that don't block: a request is made now and answered on a later frame, as
/// `craft-dialogs` does.
pub trait Files {
    /// Asks which `.webcraft` file to open. Answered with [`Answer::Path`] or [`Answer::Cancelled`].
    fn open(&mut self) -> Ask;
    /// Asks where to save, suggesting the file name `suggested`.
    fn save_as(&mut self, suggested: &str) -> Ask;
    /// Asks for the folder to export the site into.
    fn export_folder(&mut self) -> Ask;
    /// Asks whether to save, discard or keep the unsaved changes to `name`. Answered with
    /// [`Answer::Choice`].
    fn confirm_discard(&mut self, name: &str) -> Ask;
    /// The text of a file, or why it can't be read.
    fn read(&mut self, path: &Path) -> Result<String, String>;
    /// Writes a file, or says why it can't.
    fn write(&mut self, path: &Path, text: &str) -> Result<(), String>;
    /// Writes the site as HTML and CSS files into `dir`; the number of files written.
    fn write_site(&mut self, dir: &Path, site: &Site) -> Result<usize, String>;
    /// Tells the person something in a message of its own (an error, or what an export did).
    fn tell(&mut self, message: &str);
    /// The answers that came in since the last call, each with the [`Ask`] it answers.
    fn answers(&mut self) -> Vec<(Ask, Answer)>;
}
