//! What the editor asks of its surroundings: file pickers, files and messages. This crate touches
//! no file system, thread or dialog itself; the desktop app implements [`Files`] with native
//! dialogs and the file system, and tests implement it with a script.

use std::path::{Path, PathBuf};

use webcraft_export::into::Plan;
use webcraft_export::targets::{Report, Target};
use webcraft_export::{ReviewOptions, Styles};
use webcraft_model::Site;

use crate::tr;

/// The most a picture may be, in bytes, for [`Files::read_image`].
pub const MAX_PICTURE_BYTES: usize = 10 * 1024 * 1024;

/// What a file chosen for audio or a video is for (issue #196c2): the files it plays, a video's poster, or a track.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaPick {
    Audio,
    Video,
    Poster,
    Track,
}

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
    /// A file or folder was chosen (for `open`, `save_as`, `open_site_folder` and `export_folder`).
    Path(PathBuf),
    /// One or more files were chosen (for `open_notes`).
    Paths(Vec<PathBuf>),
    /// The answer to `confirm_discard`.
    Choice(Choice),
    /// The person closed the picker without choosing.
    Cancelled,
    /// The question could not be asked; the text says why. The editor tells it as an error.
    Failed(String),
}

/// The files of a folder opened as a site (`docs/design.md` §10), as text, ready for the importer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SiteFiles {
    /// Each `.html` file in the folder: its file name and its text.
    pub pages: Vec<(String, String)>,
    /// The text of `style.css` beside them; empty when there is none.
    pub css: String,
    /// What in the folder was not read, as sentences (a symbolic link, a subfolder, a file over a
    /// limit, no `style.css`).
    pub skipped: Vec<String>,
}

/// The files of a folder of a reader's notes: the ones to read, and what was left alone, as sentences.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NotesFolder {
    /// The `.json` files directly in the folder, by name, at most `webcraft_edit::notes::MAX_FOLDER_FILES`.
    pub files: Vec<PathBuf>,
    /// What in the folder was not read (another kind of file, a subfolder, a link, too many files).
    pub skipped: Vec<String>,
}

/// A folder opened as a site: what the importer made of it, what it left out, and the files it didn't read.
#[derive(Clone, Debug, PartialEq)]
pub struct OpenedSite {
    pub site: Site,
    pub report: webcraft_import::ImportReport,
    /// What in the folder was not read, as sentences.
    pub skipped: Vec<String>,
}

/// What the Files area knows of a file in the site's folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileInfo {
    pub size: u64,
    /// When it was last changed, as seconds since 1970, when the file system says.
    pub modified: Option<i64>,
}

/// File actions that don't block: a request is made now and answered on a later frame, as
/// `craft-dialogs` does.
pub trait Files {
    /// Asks which `.webcraft` file to open. Answered with [`Answer::Path`] or [`Answer::Cancelled`].
    fn open(&mut self) -> Ask;
    /// Asks where to save, suggesting the file name `suggested`.
    fn save_as(&mut self, suggested: &str) -> Ask;
    /// Asks for the folder of a site to open (`.html` files and a `style.css`). Answered with
    /// [`Answer::Path`] or [`Answer::Cancelled`].
    fn open_site_folder(&mut self) -> Ask;
    /// Asks for the folder to export the site into.
    fn export_folder(&mut self) -> Ask;
    /// Asks whether to save, discard or keep the unsaved changes to `name`. Answered with
    /// [`Answer::Choice`].
    fn confirm_discard(&mut self, name: &str) -> Ask;
    /// Whether `confirm_discard` is asked in the editor's own window, because there is no dialog of the platform's to
    /// ask with (the web build). The editor then draws the question itself and gives the person's choice back through
    /// [`Files::answer_discard`]; the answer comes out of `answers` as usual. The default is no: the platform asks.
    fn discard_in_window(&self) -> bool {
        false
    }
    /// The person's choice in the editor's own question, for the [`Ask`] `confirm_discard` made.
    fn answer_discard(&mut self, _ask: Ask, _choice: Choice) {}
    /// The text of a file, or why it can't be read.
    fn read(&mut self, path: &Path) -> Result<String, String>;
    /// The `.html` files directly in `dir` and its `style.css`, or why they can't be read. A folder
    /// with no `.html` file is an error.
    fn read_site_folder(&mut self, dir: &Path) -> Result<SiteFiles, String>;
    /// Opens the folder `dir` as a site: a React, Preact or Solid project (a `package.json` that names one) is
    /// read from its source, any other folder as `.html` files and a stylesheet. The default reads the HTML
    /// folder with [`Files::read_site_folder`]; the desktop reads either through `webcraft_import::open_folder`.
    fn open_site(&mut self, dir: &Path) -> Result<OpenedSite, String> {
        let files = self.read_site_folder(dir)?;
        let (site, report) = webcraft_import::import(&files.pages, &files.css);
        Ok(OpenedSite { site, report, skipped: files.skipped })
    }
    /// Writes a file, or says why it can't.
    fn write(&mut self, path: &Path, text: &str) -> Result<(), String>;
    /// Writes a file where there is none, with the folder it goes in, and leaves one that is there as it is; whether it was written.
    fn write_new(&mut self, path: &Path, text: &str) -> Result<bool, String> {
        if self.read(path).is_ok() {
            return Ok(false);
        }
        self.write(path, text).map(|()| true)
    }
    /// Writes the site as `target` (plain HTML and CSS files, or a project for a template system) into
    /// `dir`; the number of files written, and the export's report of what stayed behind (code kept
    /// in the site file, declarations with no utility class).
    fn write_site(&mut self, dir: &Path, site: &Site, target: Target, styles: Styles) -> Result<(usize, Report), String>;
    /// Writes the site as a review draft (`webcraft_export::write_review_to`) into `dir`; the number of files
    /// written. The default says it can't be done here.
    fn write_review(&mut self, _dir: &Path, _site: &Site, _options: &ReviewOptions) -> Result<usize, String> {
        Err(tr("Writing a review draft isn't available here.").to_owned())
    }
    /// Works out what writing the site as `target` into the existing project folder `dir` would do
    /// (`webcraft_export::into::plan_site`), writing nothing; with the export's report. The default says
    /// it can't be done here.
    fn plan_into(&mut self, _dir: &Path, _site: &Site, _target: Target, _styles: Styles) -> Result<(Plan, Report), String> {
        Err(tr("Writing into a project isn't available here.").to_owned())
    }
    /// Writes a plan `plan_into` made (`webcraft_export::into::apply`); the number of files written.
    fn write_into(&mut self, _plan: &Plan) -> Result<usize, String> {
        Err(tr("Writing into a project isn't available here.").to_owned())
    }
    /// Asks which `.json` files of a reader's notes to open (`folder` false, one or more answered with
    /// [`Answer::Paths`]), or which folder of them (`folder` true, answered with [`Answer::Path`]). `None` when
    /// the person can't be asked here. This is the person's own action in the window: no agent tool calls it.
    fn open_notes(&mut self, _folder: bool) -> Option<Ask> {
        None
    }
    /// The notes files directly in `dir`, or why they can't be listed. The default says it can't be done here.
    fn read_notes_folder(&mut self, _dir: &Path) -> Result<NotesFolder, String> {
        Err(tr("Opening a folder of notes isn't available here.").to_owned())
    }
    /// Saves a reader's picture or video into the site's folder `dir`, under `images/`, as `<stem>.<extension>`,
    /// and never over a file that is there: when the name is taken it tries `<stem>-2.<extension>`, `-3` and so on.
    /// The answer is the name the file got, relative to `dir` (`images/hero-1a2b3c4d.png`). `stem` is a-z, 0-9 and
    /// `-` and `extension` is one of `png jpg gif webp avif mp4 webm`; the implementation checks that again. The
    /// default says it can't be done here.
    fn write_image(&mut self, _dir: &Path, _stem: &str, _extension: &str, _bytes: &[u8]) -> Result<String, String> {
        Err(tr("Saving a picture isn't available here.").to_owned())
    }
    /// Asks the person which picture to use (`replace_picture`, and the Replace picture button): one image file, answered
    /// with [`Answer::Path`] or [`Answer::Cancelled`]. `None` when the person can't be asked here. Only a person's choice
    /// in this dialog names a file: no agent tool does.
    fn choose_image(&mut self) -> Option<Ask> {
        None
    }
    /// Reads the picture the person chose at `path`: its extension (`png jpg gif webp avif`, from what the file is, not
    /// only its name) and its bytes, at most [`MAX_PICTURE_BYTES`]. The default says it can't be done here.
    fn read_image(&mut self, _path: &Path) -> Result<(String, Vec<u8>), String> {
        Err(tr("Reading a picture isn't available here.").to_owned())
    }
    /// Asks the person which OPML outline to add to the page (Insert › Outline from OPML…, #203f): one file, answered with
    /// [`Answer::Path`] or [`Answer::Cancelled`]. `None` when the person can't be asked here.
    fn choose_outline(&mut self) -> Option<Ask> {
        None
    }
    /// Reads the outline the person chose at `path`, at most `[limits.import] outline_bytes` and one byte more, so the reader can say
    /// it is too big. The default says it can't be done here.
    fn read_outline(&mut self, _path: &Path) -> Result<Vec<u8>, String> {
        Err(tr("Reading an outline isn't available here.").to_owned())
    }
    /// Asks where to save the selected list as an OPML outline (File › Export List as OPML…, #203f), suggesting `suggested`; the
    /// editor then writes it with [`Files::write`]. `None` when the person can't be asked here.
    fn save_outline(&mut self, _suggested: &str) -> Option<Ask> {
        None
    }
    /// Asks the person which translation file to show the editor in (Preferences, Try a translation file…, #17b2): one `.tsv`, answered
    /// with [`Answer::Path`] or [`Answer::Cancelled`] and then read with [`Files::read`]. `None` when the person can't be asked here.
    fn choose_translation(&mut self) -> Option<Ask> {
        None
    }
    /// Asks the person which file to use for audio or a video (`pick` says which, and so which files the picker shows): one file,
    /// answered with [`Answer::Path`] or [`Answer::Cancelled`]. `None` when the person can't be asked here. Only a person's choice in
    /// this dialog names a file: no agent tool does.
    fn choose_media(&mut self, _pick: MediaPick) -> Option<Ask> {
        None
    }
    /// Copies the file the person chose at `from` into the site's folder `dir`, under `media/`, as `<stem>.<extension>`, never over a
    /// file that is there (`<stem>-2.<extension>` and so on), and answers its path relative to `dir` (`media/talk.mp4`). What the file
    /// is comes from its first bytes, not its name ([`webcraft_model::sniff_media`]; a poster must be a picture); a track must be
    /// WebVTT, or SRT, which is converted ([`webcraft_model::srt_to_vtt`]) and saved as `.vtt`. `stem` is a-z, 0-9 and `-`. The
    /// default says it can't be done here.
    fn copy_media(&mut self, _dir: &Path, _from: &Path, _stem: &str, _pick: MediaPick) -> Result<String, String> {
        Err(tr("Adding a file to the site isn't available here.").to_owned())
    }
    /// Writes the site guide (`docs/design.md` §14.6) as `SITE-GUIDE.md` in the folder of `site_file`, and answers the path
    /// it wrote. It writes that one name and no other, and replaces a file already called that only when it is WebCraft's own
    /// (`webcraft_edit::guide::may_replace`). The default says it can't be done here.
    fn write_guide(&mut self, _site_file: &Path, _text: &str) -> Result<PathBuf, String> {
        Err(tr("Writing the guide isn't available here.").to_owned())
    }
    /// The pictures and other files under `images/` and `media/` in the site's folder `dir` (relative paths with `/`, at most 2,000,
    /// links left out), or why they can't be listed. A folder with no `images/` has none. The default says it can't be done here.
    fn site_images(&mut self, _dir: &Path) -> Result<Vec<(String, FileInfo)>, String> {
        Err(tr("Listing the site's folder isn't available here.").to_owned())
    }
    /// What is at `rel` (a relative path with `/`) in the site's folder, or `None` when nothing is. A link counts as a file that
    /// is there, so it is never written over. The default says it can't be done here.
    fn site_file_info(&mut self, _dir: &Path, _rel: &str) -> Result<Option<FileInfo>, String> {
        Err(tr("Reading the site's folder isn't available here.").to_owned())
    }
    /// Reads a file under `images/` or `media/` in the site's folder, at most 25 MB, never through a link. The default says it can't be done here.
    fn site_file_read(&mut self, _dir: &Path, _rel: &str) -> Result<Vec<u8>, String> {
        Err(tr("Reading the site's folder isn't available here.").to_owned())
    }
    /// Reads a local file the site's pages refer to (`images/hero.png`, `fonts/Barlow-400.woff2`, `files/menu.pdf`) from the site's
    /// folder `dir`, to publish it with the site. Same rules as the Files area: `rel` is a plain relative path (no `..`), nothing
    /// is read through a link or a link on the way, and a file over 25 MB is refused. The default says it can't be done here.
    fn site_asset_read(&mut self, _dir: &Path, _rel: &str) -> Result<Vec<u8>, webcraft_export::FileFault> {
        Err(webcraft_export::FileFault::Unreadable(tr("reading the site's folder isn't available here").to_owned()))
    }
    /// Writes `bytes` at `rel` in the site's folder, making the folders above it, never through a link. A file that is there is
    /// replaced only when `replace` is true (the person was asked); with `replace` false it is left as it is and this fails.
    /// The default says it can't be done here.
    fn site_file_write(&mut self, _dir: &Path, _rel: &str, _bytes: &[u8], _replace: bool) -> Result<(), String> {
        Err(tr("Writing into the site's folder isn't available here.").to_owned())
    }
    /// Asks which folder to publish into (the folder host, WC-16d). Answered with [`Answer::Path`] or [`Answer::Cancelled`].
    /// `None` when the person can't be asked here.
    fn host_folder(&mut self) -> Option<Ask> {
        None
    }
    /// Starts publishing work (`webcraft_publish`) off the frame: the request runs on a thread, or inline in a test, against
    /// the keychain, and its [`PublishReply`](webcraft_publish::Reply) comes back through [`Files::publish_answers`].
    /// `None` when publishing can't be done here. Which requests are made, and when, is the window's business: the
    /// Publish area asks for going live and putting back only after its confirmation.
    #[cfg(feature = "publish")]
    fn publish(&mut self, _request: webcraft_publish::Request) -> Option<Ask> {
        None
    }
    /// The publishing answers that came in since the last call, each with the [`Ask`] it answers.
    #[cfg(feature = "publish")]
    fn publish_answers(&mut self) -> Vec<(Ask, webcraft_publish::Reply)> {
        Vec::new()
    }
    /// Opens a web address in the person's browser: the page where an owner makes a version live on n3xu5 (WC-16g). `false` when
    /// that can't be done here, and the window says so. Only the window calls it, after the person's own confirmation; no agent
    /// tool does, and the address is the host's own page, built by `webcraft_publish`. View > Edit in browser (WC-20c) opens the
    /// editor's own page on `127.0.0.1` the same way, when the person chooses it.
    fn open_link(&mut self, _url: &str) -> bool {
        false
    }
    /// Tells the person something in a message of its own (an error, or what an export did).
    fn tell(&mut self, message: &str);
    /// The answers that came in since the last call, each with the [`Ask`] it answers.
    fn answers(&mut self) -> Vec<(Ask, Answer)>;
}
