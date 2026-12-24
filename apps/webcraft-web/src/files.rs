//! The browser's answer to [`webcraft_ui::Files`]: files that come from, and go to, the page.
//!
//! Nothing here touches the browser itself; what the page can do goes through [`Surface`], which `browser.rs`
//! implements and the tests script. A site is never a path on a disk in the browser, so a "path" here is the
//! file's name: the host's `open` (or the picker) stores the bytes under it and the editor reads them back by it.
//!
//! Two ways of running (`docs/gaps.md`, WC-18a2):
//! - **Hosted** (`?host=parent`, or `data-host="page"` on the canvas): the host opens files into the editor
//!   (`webcraft:open`) and stores what it saves (`webcraft:save`, with an `id`, answered by `webcraft:saved`).
//! - **Alone**: File, Open is the browser's file picker and Save is a download.
//!
//! Everything else the desktop does with a folder (open a site folder, export, review drafts, pictures, guides,
//! publishing, agents) keeps the trait's own "isn't available here" answers.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::Path;
use std::rc::Rc;

use webcraft_export::Styles;
use webcraft_export::targets::{Report, Target};
use webcraft_model::Site;
use webcraft_ui::{Answer, Ask, Choice, Files, SiteFiles, tr};

/// The most a site file may be, as on the desktop, so that a hostile or damaged file can't use all the memory: `files.site_bytes`
/// in `[limits]` (`usize::MAX` for no limit).
pub fn max_site_bytes() -> usize {
    webcraft_model::limits::most(webcraft_model::limits::current().files.site_bytes)
}

/// What the page can do for the editor.
pub trait Surface {
    /// Whether a host page runs the editor (it opens files and stores saves) or nobody does (picker and downloads).
    fn hosted(&self) -> bool;
    /// Hands a saved site on: to the host as `webcraft:save` with `id` (`save_as`: the person asked for Save As), or,
    /// alone, as a download (then `id` and `save_as` are not used).
    fn deliver(&self, name: &str, bytes: &[u8], id: &str, save_as: bool) -> Result<(), String>;
    /// Asks the browser for a `.webcraft` file. The answer comes later through [`State::picked`] or [`State::pick_cancelled`].
    fn pick(&self);
    /// Something the person may want to find in the browser's console (an error told in a message).
    fn note(&self, message: &str);
}

/// What the editor and the page share: the file the page handed over, the answers waiting, and the saves the host
/// has not confirmed.
#[derive(Default)]
pub struct State {
    /// The file the host or the picker handed over last, by name.
    file: Option<(String, Vec<u8>)>,
    /// A host's file the shell should open as File, Open would, by name.
    open_now: Option<String>,
    /// The Ask the picker is answering.
    picking: Option<Ask>,
    answers: VecDeque<(Ask, Answer)>,
    last_ask: u64,
    last_save: u64,
    /// The `id` of each save posted to the host and not yet `saved`.
    unconfirmed: Vec<String>,
    /// The next write is Save As (the person chose a name), not Save.
    save_as: bool,
    /// The question about unsaved changes the editor is asking in its own window, until the person chooses.
    discarding: Option<Ask>,
}

pub type Shared = Rc<RefCell<State>>;

impl State {
    fn ask(&mut self) -> Ask {
        self.last_ask = self.last_ask.wrapping_add(1).max(1);
        Ask(self.last_ask)
    }

    /// A file the host sent with `webcraft:open`, to be opened at the next frame (`take_open`).
    pub fn host_open(&mut self, name: &str, bytes: Vec<u8>) {
        self.file = Some((name.to_owned(), bytes));
        self.open_now = Some(name.to_owned());
    }

    /// The name of the host's file to open now, once.
    pub fn take_open(&mut self) -> Option<String> {
        self.open_now.take()
    }

    /// The person chose `name` in the browser's picker: it answers the Open that asked.
    pub fn picked(&mut self, name: &str, bytes: Vec<u8>) {
        self.file = Some((name.to_owned(), bytes));
        if let Some(ask) = self.picking.take() {
            self.answers.push_back((ask, Answer::Path(name.into())));
        }
    }

    /// The person closed the picker, or the file couldn't be taken (`why`).
    pub fn pick_cancelled(&mut self, why: Option<String>) {
        if let Some(ask) = self.picking.take() {
            self.answers.push_back((ask, why.map_or(Answer::Cancelled, Answer::Failed)));
        }
    }

    /// The host stored the save with this `id` (`webcraft:saved`).
    pub fn saved(&mut self, id: &str) {
        self.unconfirmed.retain(|u| u != id);
    }

    /// Whether the host has been handed a save it hasn't stored yet. The editor marks a site saved as soon as the write
    /// is accepted; the host's idea of unsaved changes lasts until `saved` (`dirty`).
    pub fn awaiting_host(&self) -> bool {
        !self.unconfirmed.is_empty()
    }
}

/// The editor's files in the browser.
pub struct WebFiles {
    state: Shared,
    surface: Rc<dyn Surface>,
}

impl WebFiles {
    pub fn new(state: Shared, surface: Rc<dyn Surface>) -> Self {
        WebFiles { state, surface }
    }

    fn unavailable(&self, sentence: &str) -> Ask {
        let mut state = self.state.borrow_mut();
        let ask = state.ask();
        state.answers.push_back((ask, Answer::Failed(sentence.to_owned())));
        ask
    }
}

impl Files for WebFiles {
    fn open(&mut self) -> Ask {
        if self.surface.hosted() {
            // The host has the files; the messages have no way to ask it for one.
            return self.unavailable(tr("the page that hosts WebCraft opens the files"));
        }
        let ask = {
            let mut state = self.state.borrow_mut();
            let ask = state.ask();
            // A second Open while the picker is up replaces the first.
            state.picking = Some(ask);
            ask
        };
        self.surface.pick();
        ask
    }

    fn save_as(&mut self, suggested: &str) -> Ask {
        // A browser has no save dialog of its own to ask: the host names the file it stores, and a download goes to
        // the downloads folder under this name.
        let mut state = self.state.borrow_mut();
        let ask = state.ask();
        state.save_as = true;
        state.answers.push_back((ask, Answer::Path(suggested.into())));
        ask
    }

    fn open_site_folder(&mut self) -> Ask {
        self.unavailable(tr("Opening a folder isn't available here."))
    }

    fn export_folder(&mut self) -> Ask {
        self.unavailable(tr("Exporting into a folder isn't available here."))
    }

    fn confirm_discard(&mut self, _name: &str) -> Ask {
        // A browser has no message box to ask with: the editor draws the question in its own window
        // (`discard_in_window`) and the person's choice comes back through `answer_discard`. Nothing is saved or
        // dropped before then.
        let mut state = self.state.borrow_mut();
        let ask = state.ask();
        state.discarding = Some(ask);
        ask
    }

    fn discard_in_window(&self) -> bool {
        true
    }

    fn answer_discard(&mut self, ask: Ask, choice: Choice) {
        let mut state = self.state.borrow_mut();
        if state.discarding == Some(ask) {
            state.discarding = None;
            state.answers.push_back((ask, Answer::Choice(choice)));
        }
    }

    fn read(&mut self, path: &Path) -> Result<String, String> {
        let name = path.to_string_lossy();
        let state = self.state.borrow();
        match &state.file {
            Some((have, bytes)) if *have == name => {
                if bytes.len() > max_site_bytes() {
                    return Err(tr("the file is too big to be a site").to_owned());
                }
                String::from_utf8(bytes.clone()).map_err(|_| tr("the file isn't text, so it isn't a site").to_owned())
            }
            _ => Err(tr("the page didn't hand over that file").to_owned()),
        }
    }

    fn read_site_folder(&mut self, _dir: &Path) -> Result<SiteFiles, String> {
        Err(tr("Opening a folder isn't available here.").to_owned())
    }

    fn write(&mut self, path: &Path, text: &str) -> Result<(), String> {
        let name = craft_web_host::file_name(path.file_name().and_then(|n| n.to_str()), "site.webcraft");
        let hosted = self.surface.hosted();
        let (id, save_as) = {
            let mut state = self.state.borrow_mut();
            state.last_save += 1;
            let id = format!("save-{}", state.last_save);
            let save_as = std::mem::take(&mut state.save_as);
            if hosted {
                // Before posting: a page host can answer while the message is still being dispatched.
                state.unconfirmed.push(id.clone());
            }
            (id, save_as)
        };
        // No borrow is held here: the host may answer (`saved`) before `deliver` returns.
        let sent = self.surface.deliver(&name, text.as_bytes(), &id, save_as);
        if sent.is_err() {
            self.state.borrow_mut().saved(&id);
        }
        sent
    }

    fn write_site(&mut self, _dir: &Path, _site: &Site, _target: Target, _styles: Styles) -> Result<(usize, Report), String> {
        Err(tr("Exporting a site isn't available here.").to_owned())
    }

    fn tell(&mut self, message: &str) {
        // The status line shows it; the console keeps it for whoever is looking for the cause.
        self.surface.note(message);
    }

    fn answers(&mut self) -> Vec<(Ask, Answer)> {
        self.state.borrow_mut().answers.drain(..).collect()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use webcraft_edit::Document;
    use webcraft_ui::App;

    use super::*;

    /// A save as the page saw it: name, bytes, id, Save As.
    type Saved = (String, Vec<u8>, String, bool);

    #[derive(Default)]
    struct Page {
        hosted: bool,
        picks: Cell<u32>,
        saves: RefCell<Vec<Saved>>,
        told: RefCell<Vec<String>>,
        /// A page host that dispatches `saved` while `save` is still being posted.
        answer_at_once: RefCell<Option<Shared>>,
        refuse: Cell<bool>,
    }

    impl Surface for Page {
        fn hosted(&self) -> bool {
            self.hosted
        }
        fn deliver(&self, name: &str, bytes: &[u8], id: &str, save_as: bool) -> Result<(), String> {
            if self.refuse.get() {
                return Err("the page refused".to_owned());
            }
            self.saves.borrow_mut().push((name.to_owned(), bytes.to_vec(), id.to_owned(), save_as));
            if let Some(state) = &*self.answer_at_once.borrow() {
                state.borrow_mut().saved(id);
            }
            Ok(())
        }
        fn pick(&self) {
            self.picks.set(self.picks.get() + 1);
        }
        fn note(&self, message: &str) {
            self.told.borrow_mut().push(message.to_owned());
        }
    }

    fn files(hosted: bool) -> (WebFiles, Shared, Rc<Page>) {
        let page = Rc::new(Page { hosted, ..Page::default() });
        let state = Shared::default();
        (WebFiles::new(state.clone(), page.clone()), state, page)
    }

    fn site_text(name: &str) -> String {
        let mut site = webcraft_ui::blank_site();
        site.name = name.into();
        Document::new(site).to_json().unwrap_or_default()
    }

    #[test]
    fn a_file_the_host_opens_is_read_back_as_a_site() {
        let (files, state, _) = files(true);
        let mut app = App::new(Box::new(files));
        state.borrow_mut().host_open("shop.webcraft", site_text("Shop").into_bytes());
        assert_eq!(state.borrow_mut().take_open().as_deref(), Some("shop.webcraft"));
        assert_eq!(state.borrow_mut().take_open(), None, "once");
        app.open_file(Path::new("shop.webcraft"));
        assert_eq!(app.document().site().name, "Shop");
        assert!(!app.is_edited());
    }

    #[test]
    fn a_file_that_isnt_text_or_isnt_there_says_why() {
        let (mut files, state, _) = files(true);
        assert!(files.read(Path::new("none.webcraft")).is_err());
        state.borrow_mut().host_open("bad.webcraft", vec![0xff, 0xfe, 0x00]);
        let why = files.read(Path::new("bad.webcraft")).err().unwrap_or_default();
        assert!(why.contains("isn't text"), "{why}");
    }

    #[test]
    fn a_hosted_save_carries_an_id_and_stays_unconfirmed_until_saved() {
        let (mut files, state, page) = files(true);
        assert!(files.write(Path::new("shop.webcraft"), "{}").is_ok());
        let saves = page.saves.borrow();
        assert_eq!(saves.len(), 1);
        assert_eq!((saves[0].0.as_str(), saves[0].1.as_slice(), saves[0].3), ("shop.webcraft", b"{}".as_slice(), false));
        let id = saves[0].2.clone();
        assert!(state.borrow().awaiting_host(), "dirty until the host says saved");
        state.borrow_mut().saved("another");
        assert!(state.borrow().awaiting_host(), "another save's id changes nothing");
        state.borrow_mut().saved(&id);
        assert!(!state.borrow().awaiting_host());
    }

    #[test]
    fn a_host_that_answers_while_the_save_is_posted_leaves_nothing_unconfirmed() {
        let (mut files, state, page) = files(true);
        *page.answer_at_once.borrow_mut() = Some(state.clone());
        assert!(files.write(Path::new("a.webcraft"), "{}").is_ok());
        assert!(!state.borrow().awaiting_host());
    }

    #[test]
    fn a_save_the_page_refuses_is_an_error_and_not_awaited() {
        let (mut files, state, page) = files(true);
        page.refuse.set(true);
        assert_eq!(files.write(Path::new("a.webcraft"), "{}"), Err("the page refused".to_owned()));
        assert!(!state.borrow().awaiting_host());
    }

    #[test]
    fn save_as_is_marked_once_and_names_the_suggestion() {
        let (mut files, _, page) = files(true);
        let ask = files.save_as("Shop.webcraft");
        assert_eq!(files.answers(), vec![(ask, Answer::Path("Shop.webcraft".into()))]);
        assert!(files.write(Path::new("Shop.webcraft"), "{}").is_ok());
        assert!(files.write(Path::new("Shop.webcraft"), "{}").is_ok());
        let saves = page.saves.borrow();
        assert_eq!((saves[0].3, saves[1].3), (true, false));
        assert_ne!(saves[0].2, saves[1].2, "each save has its own id");
    }

    #[test]
    fn names_are_cleaned_before_they_go_to_the_host() {
        let (mut files, _, page) = files(true);
        assert!(files.write(Path::new("../../etc/shop.webcraft"), "{}").is_ok());
        assert_eq!(page.saves.borrow()[0].0, "shop.webcraft");
    }

    #[test]
    fn alone_open_asks_the_picker_and_answers_with_the_file() {
        let (mut files, state, page) = files(false);
        let ask = files.open();
        assert_eq!(page.picks.get(), 1);
        assert!(files.answers().is_empty(), "nothing until the person chooses");
        state.borrow_mut().picked("mine.webcraft", site_text("Mine").into_bytes());
        assert_eq!(files.answers(), vec![(ask, Answer::Path("mine.webcraft".into()))]);
        assert!(files.read(Path::new("mine.webcraft")).is_ok());
        // Closing the picker answers a later Open as cancelled.
        let ask = files.open();
        state.borrow_mut().pick_cancelled(None);
        assert_eq!(files.answers(), vec![(ask, Answer::Cancelled)]);
    }

    #[test]
    fn alone_a_save_is_a_download_and_not_awaited() {
        let (mut files, state, page) = files(false);
        assert!(files.write(Path::new("mine.webcraft"), "{}").is_ok());
        assert_eq!(page.saves.borrow().len(), 1);
        assert!(!state.borrow().awaiting_host());
    }

    #[test]
    fn hosted_open_says_the_host_opens_files() {
        let (mut files, _, page) = files(true);
        let ask = files.open();
        assert_eq!(page.picks.get(), 0);
        let answers = files.answers();
        assert!(matches!(&answers[..], [(a, Answer::Failed(why))] if *a == ask && why.contains("hosts WebCraft")), "{answers:?}");
    }

    #[test]
    fn what_the_browser_cannot_do_is_said_in_the_trait_sentences() {
        let (mut files, _, _) = files(false);
        let (folder, export) = (files.open_site_folder(), files.export_folder());
        let answers = files.answers();
        assert!(
            matches!(&answers[..], [(a, Answer::Failed(x)), (b, Answer::Failed(y))]
                if *a == folder && *b == export && x.ends_with("isn't available here.") && y.ends_with("isn't available here.")),
            "{answers:?}"
        );
        assert!(files.read_site_folder(Path::new("x")).is_err());
        assert!(files.write_image(Path::new("x"), "a", "png", b"").err().unwrap_or_default().ends_with("isn't available here."));
        assert!(files.read_image(Path::new("x")).err().unwrap_or_default().ends_with("isn't available here."));
        assert!(files.choose_image().is_none() && files.open_notes(false).is_none() && files.host_folder().is_none());
    }

    #[test]
    fn unsaved_changes_are_asked_about_in_the_window_and_nothing_is_decided_for_the_person() {
        let (mut files, _, page) = files(true);
        assert!(files.discard_in_window());
        let ask = files.confirm_discard("Shop");
        assert!(files.answers().is_empty(), "no answer until the person chooses");
        assert!(page.saves.borrow().is_empty() && page.picks.get() == 0, "nothing saved or dropped by asking");
        // A choice for another question is not this one's.
        files.answer_discard(Ask(ask.0 + 1), Choice::DontSave);
        assert!(files.answers().is_empty());
        files.answer_discard(ask, Choice::Cancel);
        assert_eq!(files.answers(), vec![(ask, Answer::Choice(Choice::Cancel))]);
        files.answer_discard(ask, Choice::Save);
        assert!(files.answers().is_empty(), "a question is answered once");
    }

    /// The editor as the eframe app it is, hosting the Craft runtime headless, which fires its shortcuts.
    fn editor(app: App) -> egui_kittest::Harness<'static, App> {
        egui_kittest::Harness::builder().with_size(egui::vec2(1100.0, 720.0)).with_max_steps(8).build_eframe(|cc| {
            if let Err(e) = App::install(&cc.egui_ctx, craft_ui::testing::install_spec()) {
                panic!("the UI runtime should install: {e}");
            }
            app
        })
    }

    /// The editor, with unsaved changes, asked for New: the question is up, and what the page has seen so far.
    fn asked(hosted: bool) -> (egui_kittest::Harness<'static, App>, Shared, Rc<Page>) {
        let (files, state, page) = files(hosted);
        let mut app = App::new(Box::new(files));
        app.document_mut().apply(webcraft_edit::Command::SetName { path: vec![0], name: "Content".into(), group: None }).unwrap_or_default();
        let mut harness = editor(app);
        harness.run();
        harness.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::N);
        harness.run_steps(3);
        assert!(harness.state().dialog_open(), "the question is up");
        assert!(page.saves.borrow().is_empty(), "asking saves nothing");
        (harness, state, page)
    }

    fn body_name(harness: &egui_kittest::Harness<'_, App>) -> String {
        harness.state().document().site().pages[0].body[0].name.clone()
    }

    #[test]
    fn save_hands_the_site_on_and_then_goes_on() {
        // Hosted: the page is posted the site, then New runs.
        let (mut harness, _, page) = asked(true);
        harness.key_press(egui::Key::Enter);
        harness.run_steps(4);
        assert_eq!(page.saves.borrow().len(), 1, "posted once");
        assert!(page.saves.borrow()[0].1.windows(7).any(|w| w == b"Content"), "with the changes in it");
        assert_eq!(body_name(&harness), "", "then New ran");
        assert!(!harness.state().dialog_open());
        // Alone: the same call is the download.
        let (mut harness, _, page) = asked(false);
        harness.key_press(egui::Key::Enter);
        harness.run_steps(4);
        assert_eq!(page.saves.borrow().len(), 1, "downloaded once");
        assert_eq!(body_name(&harness), "");
    }

    #[test]
    fn dont_save_goes_on_without_saving() {
        let (mut harness, _, page) = asked(true);
        harness.key_press(egui::Key::Tab);
        harness.run();
        harness.key_press(egui::Key::Enter);
        harness.run_steps(4);
        assert!(page.saves.borrow().is_empty());
        assert_eq!(body_name(&harness), "");
        assert!(!harness.state().dialog_open());
    }

    #[test]
    fn cancel_does_nothing() {
        let (mut harness, _, page) = asked(true);
        harness.key_press(egui::Key::Escape);
        harness.run_steps(4);
        assert!(page.saves.borrow().is_empty());
        assert_eq!(body_name(&harness), "Content");
        assert!(harness.state().is_edited());
        assert!(!harness.state().dialog_open());
    }

    #[test]
    fn open_asks_too_and_the_picker_waits_for_the_answer() {
        let (files, _, page) = files(false);
        let mut app = App::new(Box::new(files));
        app.document_mut().apply(webcraft_edit::Command::SetName { path: vec![0], name: "Content".into(), group: None }).unwrap_or_default();
        let mut harness = editor(app);
        harness.run();
        harness.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::O);
        harness.run_steps(3);
        assert!(harness.state().dialog_open());
        assert_eq!((page.picks.get(), page.saves.borrow().len()), (0, 0), "nothing yet");
        harness.key_press(egui::Key::Tab);
        harness.run();
        harness.key_press(egui::Key::Enter);
        harness.run_steps(4);
        assert_eq!(page.picks.get(), 1, "Don't save, then the picker");
        assert!(page.saves.borrow().is_empty());
    }

    #[test]
    fn tell_reaches_the_console() {
        let (mut files, _, page) = files(true);
        files.tell("Couldn't save");
        assert_eq!(page.told.borrow().as_slice(), ["Couldn't save"]);
    }
}
