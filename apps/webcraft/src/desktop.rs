//! The desktop's answer to [`webcraft_ui::Files`]: native dialogs that never block the frame
//! (`craft-dialogs`) and the file system.

use std::cell::RefCell;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use webcraft_model::limits;

use craft_dialogs::{Answer as Reply, Dialogs, FileDialog, Message, MessageButtons, MessageLevel, MessageResult};
use webcraft_model::Site;
use webcraft_publish::{Keychain, TokenStore};
use webcraft_ui::{
    Answer, Ask, Choice, FileInfo, Files, MAX_PICTURE_BYTES, MediaPick, NotesFolder, OpenedSite, PublishReply, PublishRequest, SiteFiles, tr,
};

/// The dialog queue, which the app also drives once per frame (`show_pending`).
pub type Shared = Rc<RefCell<Dialogs<Ask>>>;

/// The answer to messages that only tell something: nothing waits for them.
const TOLD: Ask = Ask(0);

fn already_there() -> String {
    tr("A file of that name is in the site's folder now, and you haven't been asked about replacing it. Refresh the list and choose Get again.")
        .to_owned()
}

/// What a file system entry tells the Files area.
fn info_of(meta: &fs::Metadata) -> FileInfo {
    let modified = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).and_then(|d| i64::try_from(d.as_secs()).ok());
    FileInfo { size: meta.len(), modified }
}

/// `rel` inside `dir`, when it is a plain relative path and none of the folders above it is a link; with `make` the folders that
/// aren't there are made.
fn site_path(dir: &Path, rel: &str, make: bool) -> Result<PathBuf, String> {
    webcraft_publish::store::path_ok(rel).map_err(|e| e.sentence().to_owned())?;
    let mut path = dir.to_owned();
    let parts: Vec<&str> = rel.split('/').collect();
    for part in parts.iter().take(parts.len().saturating_sub(1)) {
        path.push(part);
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => return Err(tr("A folder on the way is a link or a file, so nothing is written there.").to_owned()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && make => fs::create_dir(&path).map_err(|e| e.to_string())?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(path.join(parts.last().copied().unwrap_or(""))),
            Err(e) => return Err(e.to_string()),
        }
    }
    path.push(parts.last().copied().unwrap_or(""));
    Ok(path)
}

/// The most a site file may be, so that a hostile or damaged file can't use all the memory: `files.site_bytes` in `[limits]`
/// (`u64::MAX` for no limit). The most files and folders deep `images/` is read are `files.images` and `files.image_depth`.
fn max_site_bytes() -> u64 {
    limits::most_bytes(limits::current().files.site_bytes)
}

pub struct Desktop {
    dialogs: Shared,
    last: u64,
    /// Where a host's secrets are kept: the operating system's keychain in the app, memory in a test.
    store: Arc<dyn TokenStore + Send + Sync>,
    /// Publishing work runs on a thread of its own and sends its answer here.
    publish_tx: Sender<(Ask, PublishReply)>,
    publish_rx: Receiver<(Ask, PublishReply)>,
}

impl Desktop {
    /// The desktop with the operating system's keychain.
    pub fn new(dialogs: Shared) -> Self {
        // Every keychain call has a time limit: a locked keychain that shows no prompt must not hang the window.
        Self::with_store(dialogs, Arc::new(webcraft_publish::Timed::new(Keychain)))
    }

    /// The desktop with a keychain of its own choosing.
    pub fn with_store(dialogs: Shared, store: Arc<dyn TokenStore + Send + Sync>) -> Self {
        let (publish_tx, publish_rx) = mpsc::channel();
        Self { dialogs, last: 0, store, publish_tx, publish_rx }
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

    fn open_site_folder(&mut self) -> Ask {
        let ask = self.next();
        self.dialogs.borrow_mut().ask(FileDialog::folder().title(tr("Open a site folder")), ask);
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
        file.take(max_site_bytes().saturating_add(1)).read_to_string(&mut text).map_err(|e| e.to_string())?;
        if u64::try_from(text.len()).map_or(true, |n| n > max_site_bytes()) {
            return Err(tr("the file is too big to be a site").to_owned());
        }
        Ok(text)
    }

    fn read_site_folder(&mut self, dir: &Path) -> Result<SiteFiles, String> {
        // The one folder reader (`webcraft_import::read_folder`, shared with `webcraft-cli import`),
        // each file through `read`, with its size and UTF-8 checks; the reasons in the person's words.
        let files = webcraft_import::read_folder(dir, |path| self.read(path)).map_err(|e| folder_error(&e, dir))?;
        Ok(SiteFiles { pages: files.pages, css: files.css, skipped: sentences(&files.skipped) })
    }

    fn open_site(&mut self, dir: &Path) -> Result<OpenedSite, String> {
        // The one function a folder is opened with, shared with `webcraft-cli import`: a project from its
        // source, or HTML files and a stylesheet.
        let (site, report, skipped) = webcraft_import::open_folder(dir, |path| self.read(path)).map_err(|e| folder_error(&e, dir))?;
        Ok(OpenedSite { site, report, skipped: sentences(&skipped) })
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

    fn write_new(&mut self, path: &Path, text: &str) -> Result<bool, String> {
        if path.try_exists().map_err(|e| e.to_string())? {
            return Ok(false);
        }
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        }
        self.write(path, text).map(|()| true)
    }

    fn write_site(
        &mut self,
        dir: &Path,
        site: &Site,
        target: webcraft_export::targets::Target,
        styles: webcraft_export::Styles,
    ) -> Result<(usize, webcraft_export::targets::Report), String> {
        webcraft_export::write_styled_to(site, dir, target, styles).map(|(files, report)| (files.len(), report)).map_err(|e| e.to_string())
    }

    fn write_review(&mut self, dir: &Path, site: &Site, options: &webcraft_export::ReviewOptions) -> Result<usize, String> {
        webcraft_export::write_review_to(site, dir, options).map(|files| files.len()).map_err(|e| e.to_string())
    }

    fn plan_into(
        &mut self,
        dir: &Path,
        site: &Site,
        target: webcraft_export::targets::Target,
        styles: webcraft_export::Styles,
    ) -> Result<(webcraft_export::into::Plan, webcraft_export::targets::Report), String> {
        webcraft_export::into::plan_site(site, dir, target, styles).map_err(|e| e.to_string())
    }

    fn write_into(&mut self, plan: &webcraft_export::into::Plan) -> Result<usize, String> {
        webcraft_export::into::apply(plan).map(|written| written.files.len()).map_err(|e| e.to_string())
    }

    fn open_notes(&mut self, folder: bool) -> Option<Ask> {
        let ask = self.next();
        let dialog = if folder {
            FileDialog::folder().title(tr("Open a folder of notes"))
        } else {
            FileDialog::open_many().title(tr("Open notes")).filter(tr("A reader's notes"), &["json"])
        };
        self.dialogs.borrow_mut().ask(dialog, ask);
        Some(ask)
    }

    fn read_notes_folder(&mut self, dir: &Path) -> Result<NotesFolder, String> {
        let entries = fs::read_dir(dir).map_err(|e| e.to_string())?;
        let mut folder = NotesFolder::default();
        let mut names: Vec<(String, PathBuf, Option<fs::FileType>)> = Vec::new();
        for entry in entries.flatten() {
            names.push((entry.file_name().to_string_lossy().into_owned(), entry.path(), entry.file_type().ok()));
        }
        names.sort_by(|a, b| a.0.cmp(&b.0));
        for (name, path, kind) in names {
            let is_json = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("json"));
            match kind {
                Some(kind) if kind.is_file() && is_json => {
                    if folder.files.len() >= webcraft_edit::notes::MAX_FOLDER_FILES {
                        folder.skipped.push(format!("{name}: {}", tr("over the number of files read from one folder")));
                    } else {
                        folder.files.push(path);
                    }
                }
                Some(kind) if kind.is_file() => folder.skipped.push(format!("{name}: {}", tr("isn't a .json file"))),
                Some(kind) if kind.is_symlink() => folder.skipped.push(format!("{name}: {}", tr("is a link, which isn't followed"))),
                _ => folder.skipped.push(format!("{name}: {}", tr("isn't a file"))),
            }
        }
        if folder.files.is_empty() {
            return Err(tr("The folder has no .json files of notes in it.").to_owned());
        }
        Ok(folder)
    }

    /// Saves beside the site, in `images/`, under a name nothing has: `craft_atomic::write_new` creates a file
    /// exclusively, so a file that is there, or that appears meanwhile, is never written over.
    fn write_image(&mut self, dir: &Path, stem: &str, extension: &str, bytes: &[u8]) -> Result<String, String> {
        const EXTENSIONS: [&str; 7] = ["png", "jpg", "gif", "webp", "avif", "mp4", "webm"];
        let plain = !stem.is_empty()
            && stem.len() <= 128
            && stem.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            && EXTENSIONS.contains(&extension);
        if !plain {
            return Err(tr("That isn't a name WebCraft saves a picture under.").to_owned());
        }
        let images = dir.join("images");
        match fs::symlink_metadata(&images) {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => return Err(tr("“images” in the site's folder isn't a folder, so nothing is saved there.").to_owned()),
            Err(_) => fs::create_dir(&images).map_err(|e| e.to_string())?,
        }
        for n in 1..=1000u32 {
            let name = if n == 1 { format!("{stem}.{extension}") } else { format!("{stem}-{n}.{extension}") };
            match craft_atomic::write_new(&images.join(&name), bytes) {
                Ok(()) => return Ok(format!("images/{name}")),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e.to_string()),
            }
        }
        Err(tr("The folder already has too many files with that name.").to_owned())
    }

    fn choose_image(&mut self) -> Option<Ask> {
        let ask = self.next();
        let dialog = FileDialog::open().title(tr("Choose a picture")).filter(tr("Pictures"), &["png", "jpg", "jpeg", "gif", "webp", "avif"]);
        self.dialogs.borrow_mut().ask(dialog, ask);
        Some(ask)
    }

    /// Reads the picture the person chose: at most [`MAX_PICTURE_BYTES`], and its kind from what the file starts with, not
    /// from its name, so a file that only has a picture's name is refused.
    fn read_image(&mut self, path: &Path) -> Result<(String, Vec<u8>), String> {
        let file = fs::File::open(path).map_err(|e| e.to_string())?;
        let mut bytes = Vec::new();
        file.take((MAX_PICTURE_BYTES as u64).saturating_add(1)).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        if bytes.len() > MAX_PICTURE_BYTES {
            return Err(tr("That picture is too big (10 MB at most).").to_owned());
        }
        match picture_extension(&bytes) {
            Some(extension) => Ok((extension.to_owned(), bytes)),
            None => Err(tr("That isn't a picture WebCraft can use (png, jpg, gif, webp or avif).").to_owned()),
        }
    }

    fn choose_outline(&mut self) -> Option<Ask> {
        let ask = self.next();
        let dialog = FileDialog::open().title(tr("Choose an outline")).filter(tr("OPML outlines"), &["opml", "xml"]);
        self.dialogs.borrow_mut().ask(dialog, ask);
        Some(ask)
    }

    /// Reads the outline the person chose: one byte past `[limits.import] outline_bytes` at most, so the reader can say it is too big.
    fn read_outline(&mut self, path: &Path) -> Result<Vec<u8>, String> {
        let most = webcraft_model::limits::most_bytes(webcraft_model::limits::current().import.outline_bytes);
        let file = fs::File::open(path).map_err(|e| e.to_string())?;
        let mut bytes = Vec::new();
        file.take(most.saturating_add(1)).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        Ok(bytes)
    }

    fn save_outline(&mut self, suggested: &str) -> Option<Ask> {
        let ask = self.next();
        let dialog = FileDialog::save().title(tr("Export the list as an outline")).file_name(suggested).filter(tr("OPML outlines"), &["opml"]);
        self.dialogs.borrow_mut().ask(dialog, ask);
        Some(ask)
    }

    fn choose_translation(&mut self) -> Option<Ask> {
        let ask = self.next();
        let dialog = FileDialog::open().title(tr("Choose a translation file")).filter(tr("Translation files"), &["tsv", "txt"]);
        self.dialogs.borrow_mut().ask(dialog, ask);
        Some(ask)
    }

    fn choose_media(&mut self, pick: MediaPick) -> Option<Ask> {
        let ask = self.next();
        let dialog = match pick {
            MediaPick::Audio => {
                FileDialog::open().title(tr("Choose an audio file")).filter(tr("Audio"), &["mp3", "m4a", "ogg", "oga", "opus", "webm", "flac", "wav"])
            }
            MediaPick::Video => FileDialog::open().title(tr("Choose a video file")).filter(tr("Video"), &["mp4", "m4v", "webm"]),
            MediaPick::Poster => FileDialog::open().title(tr("Choose a poster")).filter(tr("Pictures"), &["png", "jpg", "jpeg", "webp", "avif"]),
            MediaPick::Track => FileDialog::open().title(tr("Choose a captions file")).filter(tr("WebVTT or SRT"), &["vtt", "srt"]),
        };
        self.dialogs.borrow_mut().ask(dialog, ask);
        Some(ask)
    }

    /// Copies the chosen file into `media/` under a name nothing has. Audio and video are copied a part at a time (a long video is never
    /// held whole) into a file created exclusively, which is removed again if the copy fails; a poster and a track are small and are
    /// written whole, also never over a file.
    fn copy_media(&mut self, dir: &Path, from: &Path, stem: &str, pick: MediaPick) -> Result<String, String> {
        let plain = !stem.is_empty() && stem.len() <= 128 && stem.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        if !plain {
            return Err(tr("That isn't a name WebCraft saves a file under.").to_owned());
        }
        let mut file = fs::File::open(from).map_err(|e| e.to_string())?;
        if !file.metadata().map_err(|e| e.to_string())?.is_file() {
            return Err(tr("That isn't a plain file.").to_owned());
        }
        // What is written: a whole small file, or the chosen file itself, copied as it is read.
        let (extension, whole): (&str, Option<Vec<u8>>) = match pick {
            MediaPick::Audio | MediaPick::Video => {
                let kind = if pick == MediaPick::Audio { webcraft_model::MediaKind::Audio } else { webcraft_model::MediaKind::Video };
                let mut head = [0u8; webcraft_model::SNIFF_BYTES];
                let n = file.read(&mut head).map_err(|e| e.to_string())?;
                let Some(extension) = webcraft_model::sniff_media(kind, &head[..n]) else {
                    return Err(if kind == webcraft_model::MediaKind::Audio {
                        tr("That isn't audio WebCraft can use (MP3, M4A, Ogg, Opus, WebM, FLAC or WAV).").to_owned()
                    } else {
                        tr("That isn't a video WebCraft can use (MP4 or WebM).").to_owned()
                    });
                };
                (extension, None)
            }
            MediaPick::Poster => {
                let mut bytes = Vec::new();
                (&mut file).take((MAX_PICTURE_BYTES as u64).saturating_add(1)).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
                if bytes.len() > MAX_PICTURE_BYTES {
                    return Err(tr("That picture is too big (10 MB at most).").to_owned());
                }
                match picture_extension(&bytes).filter(|e| *e != "gif") {
                    Some(extension) => (extension, Some(bytes)),
                    None => return Err(tr("That isn't a poster WebCraft can use (png, jpg, webp or avif).").to_owned()),
                }
            }
            MediaPick::Track => {
                let mut bytes = Vec::new();
                let limit = webcraft_model::MAX_TRACK_FILE_BYTES as u64;
                (&mut file).take(limit.saturating_add(1)).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
                if bytes.len() > webcraft_model::MAX_TRACK_FILE_BYTES {
                    return Err(tr("That captions file is too big (1 MB at most).").to_owned());
                }
                let text = String::from_utf8(bytes).map_err(|_| tr("That captions file isn't UTF-8 text.").to_owned())?;
                let vtt = if webcraft_model::is_vtt(&text) {
                    text
                } else {
                    webcraft_model::srt_to_vtt(&text).map_err(|why| format!("{} {why}.", tr("That isn't WebVTT, and it can't be read as SRT:")))?
                };
                ("vtt", Some(vtt.into_bytes()))
            }
        };
        let media = dir.join("media");
        match fs::symlink_metadata(&media) {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => return Err(tr("“media” in the site's folder isn't a folder, so nothing is saved there.").to_owned()),
            Err(_) => fs::create_dir(&media).map_err(|e| e.to_string())?,
        }
        for n in 1..=1000u32 {
            let name = if n == 1 { format!("{stem}.{extension}") } else { format!("{stem}-{n}.{extension}") };
            let target = media.join(&name);
            let written = match &whole {
                Some(bytes) => craft_atomic::write_new(&target, bytes),
                None => copy_new(&mut file, &target),
            };
            match written {
                Ok(()) => return Ok(format!("media/{name}")),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e.to_string()),
            }
        }
        Err(tr("The folder already has too many files with that name.").to_owned())
    }

    /// Writes `SITE-GUIDE.md` beside the site file: that name and no other, over a file of that name only when WebCraft wrote it,
    /// never through a link, and through a temporary file and a rename.
    fn write_guide(&mut self, site_file: &Path, text: &str) -> Result<PathBuf, String> {
        let dir = site_file.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
        let target = dir.join(webcraft_edit::guide::GUIDE_FILE);
        match fs::symlink_metadata(&target) {
            Ok(meta) if meta.is_file() => {
                let mut existing = String::new();
                // A guide is short; a file of that name that is large or isn't text is not ours.
                let read = fs::File::open(&target).and_then(|f| f.take(1 << 20).read_to_string(&mut existing));
                if read.is_err() || !webcraft_edit::guide::may_replace(&existing) {
                    return Err(
                        tr("A file called SITE-GUIDE.md is already beside the site, and WebCraft didn't write it, so it is left alone.").to_owned()
                    );
                }
            }
            Ok(_) => return Err(tr("SITE-GUIDE.md beside the site isn't a plain file, so it is left alone.").to_owned()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.to_string()),
        }
        craft_atomic::atomic_write(&target, text.as_bytes()).map_err(|e| e.to_string())?;
        Ok(target)
    }

    fn site_images(&mut self, dir: &Path) -> Result<Vec<(String, FileInfo)>, String> {
        let mut found = Vec::new();
        let mut pending = Vec::new();
        for top in ["images", "media"] {
            match fs::symlink_metadata(dir.join(top)) {
                Ok(meta) if meta.is_dir() => pending.push((dir.join(top), top.to_owned(), 0usize)),
                Ok(_) => return Err(format!("“{top}” {}", tr("in the site's folder isn't a folder, so its files aren't listed."))),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e.to_string()),
            }
        }
        while let Some((folder, rel, depth)) = pending.pop() {
            for entry in fs::read_dir(&folder).map_err(|e| e.to_string())?.flatten() {
                // A link is never followed, and a name that isn't plain text can't be put on a host.
                let (Ok(kind), Some(name)) = (entry.file_type(), entry.file_name().to_str().map(str::to_owned)) else { continue };
                let rel = format!("{rel}/{name}");
                if kind.is_dir() && depth < limits::most(limits::current().files.image_depth) {
                    pending.push((entry.path(), rel, depth.saturating_add(1)));
                } else if kind.is_file() && webcraft_publish::store::path_ok(&rel).is_ok() {
                    if found.len() >= limits::most(limits::current().files.images) {
                        return Err(tr("The site's images folder has too many files to list.").to_owned());
                    }
                    if let Ok(meta) = entry.metadata() {
                        found.push((rel, info_of(&meta)));
                    }
                }
            }
        }
        found.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(found)
    }

    fn site_file_info(&mut self, dir: &Path, rel: &str) -> Result<Option<FileInfo>, String> {
        let path = site_path(dir, rel, false)?;
        match fs::symlink_metadata(&path) {
            Ok(meta) => Ok(Some(info_of(&meta))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    fn site_file_read(&mut self, dir: &Path, rel: &str) -> Result<Vec<u8>, String> {
        if !rel.starts_with("images/") && !rel.starts_with("media/") {
            return Err(tr("Only files in the site's images and media folders are read from there.").to_owned());
        }
        let path = site_path(dir, rel, false)?;
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.is_file() && meta.len() <= webcraft_publish::store::MAX_FILE_BYTES => {}
            Ok(meta) if meta.is_file() => return Err(tr("That file is too big to put on a host (25 MB at most).").to_owned()),
            Ok(_) => return Err(tr("That isn't a plain file, so it is left alone.").to_owned()),
            Err(e) => return Err(e.to_string()),
        }
        fs::read(&path).map_err(|e| e.to_string())
    }

    fn site_asset_read(&mut self, dir: &Path, rel: &str) -> Result<Vec<u8>, webcraft_export::FileFault> {
        webcraft_publish::read_site_file(dir, rel)
    }

    /// Writes into the site's folder through a temporary file and a rename, never through a link, and over a file that is there
    /// only when `replace` is true (a file that is there while it is false, or that turns up meanwhile, is left as it is).
    fn site_file_write(&mut self, dir: &Path, rel: &str, bytes: &[u8], replace: bool) -> Result<(), String> {
        let path = site_path(dir, rel, true)?;
        let existing = fs::symlink_metadata(&path);
        match (&existing, replace) {
            (Ok(meta), true) if meta.is_file() => craft_atomic::atomic_write(&path, bytes).map_err(|e| e.to_string()),
            (Ok(_), true) => Err(tr("That isn't a plain file, so it is left alone.").to_owned()),
            (Ok(_), false) => Err(already_there()),
            (Err(e), _) if e.kind() == std::io::ErrorKind::NotFound => match craft_atomic::write_new(&path, bytes) {
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(already_there()),
                other => other.map_err(|e| e.to_string()),
            },
            (Err(e), _) => Err(e.to_string()),
        }
    }

    fn host_folder(&mut self) -> Option<Ask> {
        let ask = self.next();
        self.dialogs.borrow_mut().ask(FileDialog::folder().title(tr("Choose the folder to publish into")), ask);
        Some(ask)
    }

    /// Runs the request on a thread of its own: it may wait on the network or on the keychain, and the window must not.
    fn publish(&mut self, request: PublishRequest) -> Option<Ask> {
        let ask = self.next();
        let (store, tx) = (self.store.clone(), self.publish_tx.clone());
        let spawned = std::thread::Builder::new().name("webcraft-publish".to_owned()).spawn(move || {
            let reply = webcraft_publish::perform(request, store.as_ref(), None);
            // The window may be gone by now; then nobody is waiting.
            let _ = tx.send((ask, reply));
        });
        spawned.ok().map(|_| ask)
    }

    fn publish_answers(&mut self) -> Vec<(Ask, PublishReply)> {
        self.publish_rx.try_iter().collect()
    }

    fn open_link(&mut self, url: &str) -> bool {
        webcraft_publish::browser::open(url).is_ok()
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

/// What kind of picture `bytes` is, from how it starts: `png`, `jpg`, `gif`, `webp` or `avif`; `None` for anything else.
/// Copies the rest of `from` into `to`, a file created exclusively (an `AlreadyExists` error when one is there), a part at a time. A copy
/// that fails part way removes what it wrote, so no half file is left with a good name.
fn copy_new(from: &mut fs::File, to: &Path) -> std::io::Result<()> {
    use std::io::{Seek as _, SeekFrom};
    from.seek(SeekFrom::Start(0))?;
    let mut out = fs::OpenOptions::new().write(true).create_new(true).open(to)?;
    let copied = std::io::copy(from, &mut out).and_then(|_| out.sync_all());
    if copied.is_err() {
        drop(out);
        let _ = fs::remove_file(to);
    }
    copied
}

fn picture_extension(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        Some("png")
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("jpg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("gif")
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" && (&bytes[8..12] == b"avif" || &bytes[8..12] == b"avis") {
        Some("avif")
    } else {
        None
    }
}

/// Why a folder can't be opened, in the person's words.
fn folder_error(error: &webcraft_import::FolderError, dir: &Path) -> String {
    match error {
        webcraft_import::FolderError::Unlisted(why) => why.clone(),
        webcraft_import::FolderError::NoPages => format!("{} {}", tr("there are no .html files in"), dir.display()),
        webcraft_import::FolderError::NoneReadable => format!("{} {}", tr("none of the .html files could be read in"), dir.display()),
        webcraft_import::FolderError::NoProjectPages => {
            format!("{} {}", tr("it is a project, but no page of it could be found or read in"), dir.display())
        }
    }
}

/// The files of a folder that were not read, as sentences.
fn sentences(skipped: &[webcraft_import::Skipped]) -> Vec<String> {
    skipped
        .iter()
        .map(|s| {
            let why = match (&s.why, s.why.english()) {
                (webcraft_import::Skip::Unreadable(why), _) => why.clone(),
                (_, Some(english)) => tr(english).to_owned(),
                (_, None) => String::new(),
            };
            if s.name.is_empty() { why } else { format!("{}: {why}", s.name) }
        })
        .collect()
}

/// What a dialog's reply means to the editor.
fn answer_of(reply: Reply) -> Answer {
    match reply {
        Reply::Paths(mut paths) if paths.len() > 1 => Answer::Paths(std::mem::take(&mut paths)),
        Reply::Paths(paths) => paths.into_iter().next().map_or(Answer::Cancelled, Answer::Path),
        // A Save panel's name as typed; WebCraft's own file type is the only one it offers.
        Reply::Saved { path, .. } => Answer::Path(path),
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
    fn a_picture_is_known_by_how_it_starts_not_by_its_name() {
        assert_eq!(picture_extension(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0]), Some("png"));
        assert_eq!(picture_extension(&[0xff, 0xd8, 0xff, 0xe0]), Some("jpg"));
        assert_eq!(picture_extension(b"GIF89a.."), Some("gif"));
        assert_eq!(picture_extension(b"RIFF\0\0\0\0WEBPVP8 "), Some("webp"));
        assert_eq!(picture_extension(b"\0\0\0\x1cftypavif\0\0"), Some("avif"));
        assert_eq!(picture_extension(b"<svg onload=alert(1)>"), None, "a picture that can run code is not one");
        assert_eq!(picture_extension(b"#!/bin/sh\nrm -rf"), None);
        assert_eq!(picture_extension(b""), None);
        assert_eq!(picture_extension(b"RIFF"), None, "a short file is not read past its end");
    }

    #[test]
    fn the_guide_is_written_beside_the_site_and_only_over_its_own() {
        let dir = std::env::temp_dir().join(format!("webcraft-guide-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let shared: Shared = Rc::new(RefCell::new(Dialogs::new(craft_dialogs::Wake::none())));
        let mut desktop = Desktop::with_store(shared, Arc::new(webcraft_publish::Memory::default()));
        let site = dir.join("chairs.webcraft");
        let own = format!("{}\n\n# Chairs\n", webcraft_edit::guide::GUIDE_MARK);
        let written = desktop.write_guide(&site, &own).unwrap();
        assert_eq!(written, dir.join("SITE-GUIDE.md"));
        assert_eq!(fs::read_to_string(&written).unwrap(), own);
        // Again: its own, so it is replaced.
        let again = format!("{}\n\n# Chairs, again\n", webcraft_edit::guide::GUIDE_MARK);
        desktop.write_guide(&site, &again).unwrap();
        assert_eq!(fs::read_to_string(&written).unwrap(), again);
        // Someone else's file of that name is left alone.
        fs::write(&written, "my own notes").unwrap();
        assert!(desktop.write_guide(&site, &again).is_err());
        assert_eq!(fs::read_to_string(&written).unwrap(), "my own notes");
        // So is a folder of that name.
        fs::remove_file(&written).unwrap();
        fs::create_dir(&written).unwrap();
        assert!(desktop.write_guide(&site, &again).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_media_file_is_copied_into_media_by_what_it_is_never_over_another() {
        let dir = std::env::temp_dir().join(format!("webcraft-media-copy-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("chosen")).unwrap();
        let shared: Shared = Rc::new(RefCell::new(Dialogs::new(craft_dialogs::Wake::none())));
        let mut desktop = Desktop::with_store(shared, Arc::new(webcraft_publish::Memory::default()));
        let site = dir.join("site");
        fs::create_dir_all(&site).unwrap();
        // A video, named oddly: it is known by its first bytes and copied whole.
        let mut video = b"\0\0\0\x18ftypisom\0\0\x02\0".to_vec();
        video.extend((0..300_000u32).map(|i| (i % 251) as u8));
        fs::write(dir.join("chosen/Talk Final.MOV"), &video).unwrap();
        let got = desktop.copy_media(&site, &dir.join("chosen/Talk Final.MOV"), "talk-final", MediaPick::Video).unwrap();
        assert_eq!(got, "media/talk-final.mp4");
        assert_eq!(fs::read(site.join(&got)).unwrap(), video);
        // Again: a new name, the first left as it is.
        assert_eq!(desktop.copy_media(&site, &dir.join("chosen/Talk Final.MOV"), "talk-final", MediaPick::Video).unwrap(), "media/talk-final-2.mp4");
        // Audio chosen for a video, or a picture for audio: refused, nothing written.
        fs::write(dir.join("chosen/song.mp3"), b"ID3\x04\0\0\0\0\0\0").unwrap();
        assert!(desktop.copy_media(&site, &dir.join("chosen/song.mp3"), "song", MediaPick::Video).is_err());
        assert!(!site.join("media/song.mp4").exists() && !site.join("media/song.mp3").exists());
        assert_eq!(desktop.copy_media(&site, &dir.join("chosen/song.mp3"), "song", MediaPick::Audio).unwrap(), "media/song.mp3");
        // SRT becomes WebVTT, saved as .vtt; text that is neither is refused.
        fs::write(dir.join("chosen/talk.srt"), "1\n00:00:01,000 --> 00:00:02,000\nHello\n").unwrap();
        let track = desktop.copy_media(&site, &dir.join("chosen/talk.srt"), "talk", MediaPick::Track).unwrap();
        assert_eq!(track, "media/talk.vtt");
        assert_eq!(fs::read_to_string(site.join(&track)).unwrap(), "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nHello\n");
        fs::write(dir.join("chosen/notes.srt"), "not captions").unwrap();
        assert!(desktop.copy_media(&site, &dir.join("chosen/notes.srt"), "notes", MediaPick::Track).is_err());
        // A poster must be a picture.
        fs::write(dir.join("chosen/p.png"), [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0]).unwrap();
        assert_eq!(desktop.copy_media(&site, &dir.join("chosen/p.png"), "p", MediaPick::Poster).unwrap(), "media/p.png");
        // A `media` that is a link elsewhere is never written through.
        #[cfg(unix)]
        {
            let other = dir.join("other");
            fs::create_dir_all(&other).unwrap();
            let linked = dir.join("linked-site");
            fs::create_dir_all(&linked).unwrap();
            std::os::unix::fs::symlink(&other, linked.join("media")).unwrap();
            assert!(desktop.copy_media(&linked, &dir.join("chosen/song.mp3"), "song", MediaPick::Audio).is_err());
            assert_eq!(fs::read_dir(&other).unwrap().count(), 0);
        }
        let _ = fs::remove_dir_all(&dir);
    }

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
        Desktop::new(Rc::new(RefCell::new(Dialogs::new(craft_dialogs::Wake::none()))))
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
    fn a_picture_is_saved_under_images_with_a_name_nothing_has_and_never_over_a_file() {
        let dir = scratch("images");
        let mut files = desktop();
        assert_eq!(files.write_image(&dir, "cover-0a1b2c3d", "png", b"one"), Ok("images/cover-0a1b2c3d.png".to_owned()));
        assert_eq!(files.write_image(&dir, "cover-0a1b2c3d", "png", b"two"), Ok("images/cover-0a1b2c3d-2.png".to_owned()));
        assert_eq!(files.write_image(&dir, "cover-0a1b2c3d", "png", b"three"), Ok("images/cover-0a1b2c3d-3.png".to_owned()));
        assert_eq!(fs::read(dir.join("images/cover-0a1b2c3d.png")).unwrap(), b"one", "the first file was not written over");
        assert_eq!(fs::read(dir.join("images/cover-0a1b2c3d-2.png")).unwrap(), b"two");
        // A hostile name is refused before anything is written.
        for (stem, extension) in [("../x", "png"), ("a/b", "png"), ("", "png"), ("A", "png"), ("a", "html"), ("a", "png/../x"), ("a b", "png")] {
            assert!(files.write_image(&dir, stem, extension, b"x").is_err(), "{stem:?}.{extension:?}");
        }
        assert_eq!(fs::read_dir(dir.join("images")).unwrap().count(), 3);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1, "only images/ was made");
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_images_folder_or_a_file_called_images_is_not_written_through() {
        let dir = scratch("images-link");
        let elsewhere = scratch("images-link-target");
        std::os::unix::fs::symlink(&elsewhere, dir.join("images")).unwrap();
        let mut files = desktop();
        assert!(files.write_image(&dir, "a", "png", b"x").is_err());
        assert_eq!(fs::read_dir(&elsewhere).unwrap().count(), 0);
        let file = scratch("images-file");
        fs::write(file.join("images"), "a file").unwrap();
        assert!(files.write_image(&file, "a", "png", b"x").is_err());
        assert_eq!(fs::read_to_string(file.join("images")).unwrap(), "a file");
    }

    #[test]
    fn a_folder_of_notes_lists_the_json_files_by_name_and_says_what_it_left_alone() {
        let dir = scratch("notes-folder");
        for name in ["b.json", "a.JSON", "readme.txt"] {
            fs::write(dir.join(name), "{}").unwrap();
        }
        fs::create_dir(dir.join("sub.json")).unwrap();
        let mut files = desktop();
        let folder = files.read_notes_folder(&dir).unwrap();
        assert_eq!(folder.files, [dir.join("a.JSON"), dir.join("b.json")]);
        assert_eq!(folder.skipped.len(), 2, "{:?}", folder.skipped);
        assert!(folder.skipped.iter().any(|s| s.starts_with("readme.txt:")) && folder.skipped.iter().any(|s| s.starts_with("sub.json:")));
        assert!(files.read_notes_folder(&scratch("notes-empty")).is_err(), "a folder with no notes says so");
    }

    #[test]
    fn a_missing_folder_or_file_is_an_error_sentence() {
        let dir = scratch("missing");
        let mut files = desktop();
        assert!(files.write(&dir.join("no-such-folder/a.webcraft"), "x").is_err());
        assert!(files.read(&dir.join("nothing.webcraft")).is_err());
        assert!(
            files.write_site(&dir.join("site"), &webcraft_ui::blank_site(), webcraft_ui::Target::Html, webcraft_ui::Styles::Plain).is_ok(),
            "an export creates its folder"
        );
        assert!(dir.join("site/index.html").exists() && dir.join("site/style.css").exists());
    }

    #[test]
    fn a_file_over_the_limit_is_refused() {
        let dir = scratch("big");
        let path = dir.join("big.webcraft");
        let big = fs::File::create(&path).unwrap();
        big.set_len(max_site_bytes() + 1).unwrap();
        assert!(desktop().read(&path).is_err());
    }

    #[test]
    fn a_site_folder_reads_its_pages_and_stylesheet_and_lists_what_it_skipped() {
        let dir = scratch("folder");
        assert!(fs::write(dir.join("index.html"), "<p>Home</p>").is_ok());
        assert!(fs::write(dir.join("about.html"), "<p>About</p>").is_ok());
        assert!(fs::write(dir.join("style.css"), "p { margin: 0 }").is_ok());
        assert!(fs::write(dir.join("notes.txt"), "not a page").is_ok());
        assert!(fs::create_dir_all(dir.join("images")).is_ok());
        assert!(fs::write(dir.join("images/inside.html"), "<p>inside</p>").is_ok());
        assert!(fs::write(dir.join("bad.html"), [0xff, 0xfe, 0x00]).is_ok());
        #[cfg(unix)]
        assert!(std::os::unix::fs::symlink(dir.join("index.html"), dir.join("link.html")).is_ok());

        let found = desktop().read_site_folder(&dir);
        let Ok(found) = found else { panic!("the folder reads: {found:?}") };
        let mut names: Vec<&str> = found.pages.iter().map(|(n, _)| n.as_str()).collect();
        names.sort_unstable();
        assert_eq!(names, ["about.html", "index.html"], "no subfolder, no link, no non-HTML file, no unreadable file");
        assert_eq!(found.css, "p { margin: 0 }");
        assert!(found.skipped.iter().any(|s| s.starts_with("images: ")), "{:?}", found.skipped);
        assert!(found.skipped.iter().any(|s| s.starts_with("bad.html: ")), "{:?}", found.skipped);
        #[cfg(unix)]
        assert!(found.skipped.iter().any(|s| s == "link.html: a symbolic link, not read"), "{:?}", found.skipped);
        assert!(!found.skipped.iter().any(|s| s.contains("notes.txt") || s.contains("no style.css")), "{:?}", found.skipped);
    }

    #[test]
    fn a_folder_without_a_stylesheet_says_so_and_one_without_pages_is_an_error() {
        let dir = scratch("folder-plain");
        assert!(fs::write(dir.join("index.html"), "<p>Home</p>").is_ok());
        let found = desktop().read_site_folder(&dir);
        assert!(found.as_ref().is_ok_and(|f| f.css.is_empty() && f.skipped == ["no style.css"]), "{found:?}");

        let empty = scratch("folder-empty");
        assert!(fs::write(empty.join("style.css"), "p {}").is_ok());
        let error = desktop().read_site_folder(&empty);
        assert!(error.as_ref().is_err_and(|e| e.starts_with("there are no .html files in ")), "{error:?}");
        assert!(desktop().read_site_folder(&empty.join("missing")).is_err());
    }

    #[test]
    fn a_folder_holds_at_most_500_pages() {
        let dir = scratch("folder-many");
        for n in 0..=webcraft_import::MAX_FOLDER_PAGES {
            assert!(fs::write(dir.join(format!("p{n:04}.html")), "<p>x</p>").is_ok());
        }
        let found = desktop().read_site_folder(&dir);
        let Ok(found) = found else { panic!("the folder reads: {found:?}") };
        assert_eq!(found.pages.len(), webcraft_import::MAX_FOLDER_PAGES);
        assert!(found.skipped.iter().any(|s| s.starts_with("p0500.html: more pages than the limit")), "{:?}", found.skipped);
    }

    #[test]
    fn publishing_runs_off_the_frame_against_the_keychain_it_was_given() {
        let dir = std::env::temp_dir().join(format!("webcraft-desktop-publish-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        assert!(fs::create_dir_all(&dir).is_ok());
        let store = webcraft_publish::Memory::new();
        let mut files = Desktop::with_store(Rc::new(RefCell::new(Dialogs::new(craft_dialogs::Wake::none()))), Arc::new(store.clone()));
        let setup = webcraft_publish::Setup::Folder {
            path: dir.display().to_string(),
            gate: Some(webcraft_publish::Secret::new("blue-door")),
            live_at_top: false,
        };
        let Some(ask) = files.publish(PublishRequest::Connect { setup }) else { panic!("a thread starts") };
        // The connection runs on its own thread; a busy CI runner can take a few seconds, so wait up to ten.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let mut answers = Vec::new();
        while answers.is_empty() && std::time::Instant::now() < deadline {
            answers = files.publish_answers();
            if answers.is_empty() {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
        assert_eq!(answers.len(), 1, "the publish thread answered within ten seconds");
        assert_eq!(answers[0].0, ask);
        assert!(matches!(answers[0].1, PublishReply::Connected { .. }));
        assert_eq!(store.count(), 1, "the shared word went to the keychain it was given");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_sites_folder_is_listed_read_and_written_only_as_asked_and_never_through_a_link() {
        let dir = std::env::temp_dir().join(format!("webcraft-desktop-files-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        assert!(fs::create_dir_all(dir.join("images/gallery")).is_ok());
        let mut files = desktop();
        assert!(fs::write(dir.join("images/b.png"), [1, 2, 3]).is_ok());
        assert!(fs::write(dir.join("images/gallery/a.jpg"), [4]).is_ok());
        let listed = files.site_images(&dir).unwrap_or_default();
        assert_eq!(listed.iter().map(|(p, i)| (p.as_str(), i.size)).collect::<Vec<_>>(), [("images/b.png", 3), ("images/gallery/a.jpg", 1)]);
        assert_eq!(files.site_file_read(&dir, "images/b.png").ok(), Some(vec![1, 2, 3]));
        assert!(files.site_file_read(&dir, "style.css").is_err(), "only the images folder is read");

        // Nothing is replaced unless asked, and what is asked for is replaced whole.
        assert_eq!(files.site_file_info(&dir, "about.html"), Ok(None));
        assert!(files.site_file_write(&dir, "pages/about.html", b"one", false).is_ok());
        assert_eq!(fs::read(dir.join("pages/about.html")).ok(), Some(b"one".to_vec()));
        assert!(files.site_file_write(&dir, "pages/about.html", b"two", false).is_err());
        assert_eq!(fs::read(dir.join("pages/about.html")).ok(), Some(b"one".to_vec()));
        assert!(files.site_file_write(&dir, "pages/about.html", b"two", true).is_ok());
        assert_eq!(fs::read(dir.join("pages/about.html")).ok(), Some(b"two".to_vec()));
        assert_eq!(files.site_file_info(&dir, "pages/about.html").ok().flatten().map(|i| i.size), Some(3));

        // Hostile names and links are refused.
        for bad in ["../x", "/etc/x", "a//b", "a\\b", ""] {
            assert!(files.site_file_write(&dir, bad, b"x", true).is_err(), "{bad:?}");
        }
        #[cfg(unix)]
        {
            let outside = dir.join("outside");
            assert!(fs::create_dir_all(&outside).is_ok());
            assert!(std::os::unix::fs::symlink(&outside, dir.join("linked")).is_ok());
            assert!(std::os::unix::fs::symlink(dir.join("pages/about.html"), dir.join("alias.html")).is_ok());
            assert!(files.site_file_write(&dir, "linked/x.html", b"x", false).is_err(), "a folder that is a link is not written through");
            assert!(!outside.join("x.html").exists());
            assert!(files.site_file_write(&dir, "alias.html", b"x", true).is_err(), "a link is not written over");
            assert_eq!(fs::read(dir.join("pages/about.html")).ok(), Some(b"two".to_vec()));
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
