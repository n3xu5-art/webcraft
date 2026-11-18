//! The desktop's answer to [`webcraft_ui::Files`]: native dialogs that never block the frame
//! (`craft-dialogs`) and the file system.

use std::cell::RefCell;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use craft_dialogs::{Answer as Reply, Dialogs, FileDialog, Message, MessageButtons, MessageLevel, MessageResult};
use webcraft_model::Site;
use webcraft_ui::{Answer, Ask, Choice, Files, tr};

/// The dialog queue, which the app also drives once per frame (`show_pending`).
pub type Shared = Rc<RefCell<Dialogs<Ask>>>;

/// The answer to messages that only tell something: nothing waits for them.
const TOLD: Ask = Ask(0);

/// The most a site file may be, so that a hostile or damaged file can't use all the memory.
const MAX_SITE_BYTES: u64 = 64 * 1024 * 1024;

pub struct Desktop {
    dialogs: Shared,
    last: u64,
}

impl Desktop {
    pub fn new(dialogs: Shared) -> Self {
        Self { dialogs, last: 0 }
    }

    fn next(&mut self) -> Ask {
        self.last = self.last.wrapping_add(1).max(1);
        Ask(self.last)
    }

    fn site_dialog(dialog: FileDialog) -> FileDialog {
        dialog.filter(tr("WebCraft sites"), &["webcraft"])
    }
}

impl Files for Desktop {
    fn open(&mut self) -> Ask {
        let ask = self.next();
        self.dialogs.borrow_mut().ask(Self::site_dialog(FileDialog::open().title(tr("Open a site"))), ask);
        ask
    }

    fn save_as(&mut self, suggested: &str) -> Ask {
        let ask = self.next();
        self.dialogs.borrow_mut().ask(Self::site_dialog(FileDialog::save().title(tr("Save the site")).file_name(suggested)), ask);
        ask
    }

    fn export_folder(&mut self) -> Ask {
        let ask = self.next();
        self.dialogs.borrow_mut().ask(FileDialog::folder().title(tr("Export the site into a folder")), ask);
        ask
    }

    fn confirm_discard(&mut self, name: &str) -> Ask {
        let ask = self.next();
        let message = Message {
            level: MessageLevel::Warning,
            title: tr("Unsaved changes").to_owned(),
            description: format!("{} “{name}”?", tr("Do you want to save the changes to")),
            buttons: MessageButtons::YesNoCancelCustom(tr("Save").to_owned(), tr("Don't save").to_owned(), tr("Cancel").to_owned()),
        };
        self.dialogs.borrow_mut().ask_message(message, ask);
        ask
    }

    fn read(&mut self, path: &Path) -> Result<String, String> {
        let file = fs::File::open(path).map_err(|e| e.to_string())?;
        let mut text = String::new();
        file.take(MAX_SITE_BYTES.saturating_add(1)).read_to_string(&mut text).map_err(|e| e.to_string())?;
        if u64::try_from(text.len()).map_or(true, |n| n > MAX_SITE_BYTES) {
            return Err(tr("the file is too big to be a site").to_owned());
        }
        Ok(text)
    }

    /// Writes beside the file and renames over it, so that a crash or a full disk never leaves half
    /// a site where a whole one was.
    fn write(&mut self, path: &Path, text: &str) -> Result<(), String> {
        let mut temporary = path.as_os_str().to_owned();
        temporary.push(".part");
        let temporary = PathBuf::from(temporary);
        let written = fs::write(&temporary, text).and_then(|()| fs::rename(&temporary, path));
        if written.is_err() {
            // Nothing more can be done about a leftover temporary file than trying to remove it.
            let _ = fs::remove_file(&temporary);
        }
        written.map_err(|e| e.to_string())
    }

    fn write_site(&mut self, dir: &Path, site: &Site) -> Result<usize, String> {
        webcraft_export::write_to(site, dir).map(|files| files.len()).map_err(|e| e.to_string())
    }

    fn tell(&mut self, message: &str) {
        let message =
            Message { level: MessageLevel::Info, title: tr("WebCraft").to_owned(), description: message.to_owned(), buttons: MessageButtons::Ok };
        self.dialogs.borrow_mut().ask_message(message, TOLD);
    }

    fn answers(&mut self) -> Vec<(Ask, Answer)> {
        let answers = self.dialogs.borrow_mut().take_answers();
        answers.into_iter().filter(|(ask, _)| *ask != TOLD).map(|(ask, reply)| (ask, answer_of(reply))).collect()
    }
}

/// What a dialog's reply means to the editor.
fn answer_of(reply: Reply) -> Answer {
    match reply {
        Reply::Paths(paths) => paths.into_iter().next().map_or(Answer::Cancelled, Answer::Path),
        Reply::Message(result) => Answer::Choice(choice_of(&result)),
        Reply::Cancelled => Answer::Cancelled,
        Reply::Unavailable(why) => Answer::Failed(why),
    }
}

/// The button of the unsaved-changes question: Save, Don't save or Cancel (a closed box too).
fn choice_of(result: &MessageResult) -> Choice {
    match result {
        MessageResult::Yes => Choice::Save,
        MessageResult::No => Choice::DontSave,
        MessageResult::Custom(label) if label == tr("Save") => Choice::Save,
        MessageResult::Custom(label) if label == tr("Don't save") => Choice::DontSave,
        _ => Choice::Cancel,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_unsaved_changes_buttons_map_to_choices() {
        assert_eq!(choice_of(&MessageResult::Custom("Save".into())), Choice::Save);
        assert_eq!(choice_of(&MessageResult::Custom("Don't save".into())), Choice::DontSave);
        assert_eq!(choice_of(&MessageResult::Custom("Cancel".into())), Choice::Cancel);
        assert_eq!(choice_of(&MessageResult::Cancel), Choice::Cancel, "a closed box keeps the changes");
        assert_eq!(choice_of(&MessageResult::Ok), Choice::Cancel);
    }

    #[test]
    fn a_dialog_that_could_not_be_shown_is_an_error_not_a_cancel() {
        assert_eq!(answer_of(Reply::Unavailable("no portal".into())), Answer::Failed("no portal".into()));
        assert_eq!(answer_of(Reply::Cancelled), Answer::Cancelled);
        assert_eq!(answer_of(Reply::Paths(vec![])), Answer::Cancelled);
        assert_eq!(answer_of(Reply::Paths(vec![PathBuf::from("/a.webcraft")])), Answer::Path(PathBuf::from("/a.webcraft")));
    }

    /// A folder under `target/`, which git ignores, emptied first.
    fn scratch(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-scratch").join(name);
        let _ = fs::remove_dir_all(&dir);
        assert!(fs::create_dir_all(&dir).is_ok());
        dir
    }

    fn desktop() -> Desktop {
        Desktop::new(Rc::new(RefCell::new(Dialogs::new(std::sync::Arc::new(|| {})))))
    }

    #[test]
    fn writing_replaces_the_file_whole_and_leaves_no_temporary_file() {
        let dir = scratch("write");
        let path = dir.join("a.webcraft");
        let mut files = desktop();
        assert_eq!(files.write(&path, "one"), Ok(()));
        assert_eq!(files.write(&path, "two"), Ok(()));
        assert_eq!(files.read(&path), Ok("two".to_owned()));
        let names: Vec<_> = fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, ["a.webcraft"]);
    }

    #[test]
    fn a_missing_folder_or_file_is_an_error_sentence() {
        let dir = scratch("missing");
        let mut files = desktop();
        assert!(files.write(&dir.join("no-such-folder/a.webcraft"), "x").is_err());
        assert!(files.read(&dir.join("nothing.webcraft")).is_err());
        assert!(files.write_site(&dir.join("site"), &webcraft_ui::blank_site()).is_ok(), "an export creates its folder");
        assert!(dir.join("site/index.html").exists() && dir.join("site/style.css").exists());
    }

    #[test]
    fn a_file_over_the_limit_is_refused() {
        let dir = scratch("big");
        let path = dir.join("big.webcraft");
        let big = fs::File::create(&path).unwrap();
        big.set_len(MAX_SITE_BYTES + 1).unwrap();
        assert!(desktop().read(&path).is_err());
    }
}
