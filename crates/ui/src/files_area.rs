//! The Files area (`docs/gaps.md` WC-19): the site's own files beside the files on the connected host, with Get and Put one file at a
//! time.
//!
//! **Nothing is written without a question, and nothing is deleted.** Get and Put each open a confirmation that says what the file
//! would replace (or that it adds one), whose keyboard starts on Cancel, and only its confirm button starts the request that writes.
//! Nothing here deletes a file on the host or in the site's folder.
//!
//! The host side is the Publish area's: the same connection (`Site::host`), the same keychain, the same worker thread
//! ([`Files::publish`](crate::Files::publish)) and the same answers ([`App::publish_poll`]), so the window never waits on a host and
//! there is no second way to sign in. The area works on the host's *live site* (the folder the site is served from), and it names no
//! secret anywhere.

use egui::accesskit::Role;
use egui::{Button, Id, Key, Modifiers, ScrollArea, Ui};
use webcraft_publish::{HostFile, Request, holds_files};

use crate::files::FileInfo;
use crate::listbox::{Event, ListBox};
use crate::publish::{Job, describe};
use crate::regions::Region;
use crate::tips::Tip;
use crate::{App, ltr, tf, tr};

/// Which list a question is about.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Site,
    Host,
}

/// What a confirmation asks about.
#[derive(Clone)]
enum What {
    /// Put this file of the site on the host. `there` is what the listing says is on the host now: its size and change time.
    Put { path: String, image: bool, there: Option<(Option<u64>, Option<i64>)> },
    /// Get this file from the host into the site's folder. `here` is what is in the folder now.
    Get { path: String, here: Option<FileInfo> },
}

pub(crate) struct Confirm {
    what: What,
    /// The keyboard has not been put on Cancel yet.
    fresh: bool,
}

/// One row of "This site".
#[derive(Clone, Debug, PartialEq, Eq)]
struct LocalRow {
    path: String,
    size: u64,
    /// A file of the site's folder (under `images/` or `media/`), not one the export writes.
    image: bool,
}

/// The Files area's own state. It is dropped when another document opens.
#[derive(Default)]
pub(crate) struct FilesState {
    /// What an export would write: path and size, for the document and revision it was made for.
    exports: Vec<(String, u64)>,
    exports_for: Option<(u64, u64)>,
    export_error: Option<String>,
    /// The site's folder's `images/` and `media/`, as of the last refresh.
    images: Vec<(String, FileInfo)>,
    images_error: Option<String>,
    /// The host's live files as of the last refresh; `None` before the first answer.
    remote: Option<Vec<HostFile>>,
    remote_error: Option<String>,
    active_site: usize,
    active_host: usize,
    pub(crate) confirm: Option<Confirm>,
    /// The answer to the listing in flight is told in the status line (a person asked for it), not kept quiet (the list was only made
    /// current after a Get or a Put, whose own result is what the status line says).
    announce_list: bool,
}

impl FilesState {
    /// Forgets what was listed on the host: another host is connected, or none.
    pub(crate) fn forget_host(&mut self) {
        self.remote = None;
        self.remote_error = None;
        self.active_host = 0;
        self.confirm = None;
    }

    fn rows(&self) -> Vec<LocalRow> {
        let exports = self.exports.iter().map(|(path, size)| LocalRow { path: path.clone(), size: *size, image: false });
        let images = self.images.iter().map(|(path, info)| LocalRow { path: path.clone(), size: info.size, image: true });
        exports.chain(images).collect()
    }
}

/// "340 bytes", "1.2 kB", "3.4 MB".
fn size_text(bytes: u64) -> String {
    if bytes < 1_000 {
        tf("{n} bytes", &[("n", &ltr(&bytes.to_string()))])
    } else if bytes < 1_000_000 {
        tf("{n} kB", &[("n", &ltr(&format!("{:.1}", bytes as f64 / 1_000.0)))])
    } else {
        tf("{n} MB", &[("n", &ltr(&format!("{:.1}", bytes as f64 / 1_000_000.0)))])
    }
}

/// When, in words that don't depend on the viewer's time zone: "2026-12-01 10:30 UTC". Empty when the host didn't say.
fn when_text(seconds: Option<i64>) -> String {
    seconds.and_then(|s| chrono::DateTime::from_timestamp(s, 0)).map(|t| t.format("%Y-%m-%d %H:%M UTC").to_string()).unwrap_or_default()
}

/// ", changed 2026-12-01 10:30 UTC, 1.2 kB": what a person is told about a file that would be replaced.
fn describe_file(size: Option<u64>, modified: Option<i64>) -> String {
    let mut parts = Vec::new();
    let when = when_text(modified);
    if !when.is_empty() {
        parts.push(tf("changed {when}", &[("when", &ltr(&when))]));
    }
    if let Some(size) = size {
        parts.push(size_text(size));
    }
    if parts.is_empty() { String::new() } else { format!(", {}", parts.join(", ")) }
}

impl App {
    /// The folder of the site file, which is where the site's own files are.
    pub(crate) fn site_dir(&self) -> Option<std::path::PathBuf> {
        self.path.as_deref().and_then(std::path::Path::parent).map(std::path::Path::to_path_buf)
    }

    /// View, Files was turned on: looks at both sides.
    pub(crate) fn files_opened(&mut self) {
        self.files_refresh(true);
    }

    /// Looks at the site's folder and, when a host that holds files is connected and nothing else waits on it, at the host.
    fn files_refresh(&mut self, announce: bool) {
        self.publish.files.exports_for = None;
        self.publish.files.images.clear();
        self.publish.files.images_error = None;
        if let Some(dir) = self.site_dir() {
            match self.files.site_images(&dir) {
                Ok(images) => self.publish.files.images = images,
                Err(why) => self.publish.files.images_error = Some(why),
            }
        }
        let Some(host) = self.doc.site().host.clone() else { return };
        if !holds_files(&host) || self.publish_busy() {
            return;
        }
        self.publish.files.remote_error = None;
        let before = self.status.clone();
        if self.publish_start(Request::HostFiles { host }, Job::FilesList, tr("Listing the host's files…")) {
            self.publish.files.announce_list = announce;
            if !announce {
                self.status = before;
            }
        }
    }

    /// Makes the export's list again when the site changed since it was made.
    fn files_exports_current(&mut self) {
        let stamp = Some((self.generation, self.doc.revision()));
        if self.publish.files.exports_for == stamp {
            return;
        }
        self.publish.files.exports_for = stamp;
        match webcraft_export::export(self.doc.site()) {
            Ok(files) => {
                self.publish.files.exports = files.iter().map(|f| (f.path.clone(), f.contents.len() as u64)).collect();
                self.publish.files.export_error = None;
            }
            Err(why) => {
                self.publish.files.exports.clear();
                self.publish.files.export_error = Some(tf("The site can't be exported: {why}", &[("why", &why.to_string())]));
            }
        }
    }

    /// The host's answer to a listing.
    pub(crate) fn files_listed(&mut self, files: Vec<HostFile>) {
        if std::mem::take(&mut self.publish.files.announce_list) {
            self.status = match files.len() {
                0 => tr("The host has no files yet.").to_owned(),
                1 => tr("The host has 1 file.").to_owned(),
                n => tf("The host has {n} files.", &[("n", &ltr(&n.to_string()))]),
            };
        }
        self.publish.files.active_host = self.publish.files.active_host.min(files.len().saturating_sub(1));
        self.publish.files.remote = Some(files);
    }

    /// A listing that failed.
    pub(crate) fn files_list_failed(&mut self, why: &str) {
        self.publish.files.remote = None;
        self.publish.files.remote_error = Some(why.to_owned());
    }

    /// A file came back from the host: it is written into the site's folder, over one that is there only if the person was asked.
    pub(crate) fn files_got(&mut self, path: String, replace: bool, bytes: Vec<u8>) {
        let Some(dir) = self.site_dir() else {
            self.fail(tr("Couldn't get the file"), tr("Save the site first, so it has a folder."));
            return;
        };
        match self.files.site_file_write(&dir, &path, &bytes, replace) {
            Ok(()) => {
                self.status = tf("Got {path} from the host into the site's folder.", &[("path", &ltr(&path))]);
                self.files_refresh(false);
            }
            Err(why) => self.fail(tr("Couldn't get the file"), why),
        }
    }

    /// The host wrote the file.
    pub(crate) fn files_put_done(&mut self, path: String, replaced: bool) {
        let how = if replaced { tr("replaced the one there") } else { tr("added to the host") };
        self.status = tf("Put {path}: {how}.", &[("path", &ltr(&path)), ("how", how)]);
        self.files_refresh(false);
    }

    // -----------------------------------------------------------------------------------------
    // The area

    /// The Files area's contents.
    pub(crate) fn files_panel(&mut self, ui: &mut Ui) {
        self.files_exports_current();
        let ctx = ui.ctx().clone();
        let host = self.doc.site().host.clone();
        let files_host = host.as_ref().filter(|h| holds_files(h));
        let busy = self.publish_busy();
        let rows = self.publish.files.rows();
        let site_active = self.publish.files.active_site.min(rows.len().saturating_sub(1));
        self.publish.files.active_site = site_active;
        let remote = self.publish.files.remote.clone();
        let host_active = self.publish.files.active_host.min(remote.as_ref().map_or(0, |r| r.len().saturating_sub(1)));
        self.publish.files.active_host = host_active;
        let listening = self.lists_listening(&ctx);
        let can_put = files_host.is_some() && !busy && !rows.is_empty() && self.publish.files.export_error.is_none() && !self.dialog_open();
        let can_get = files_host.is_some() && !busy && remote.as_ref().is_some_and(|r| !r.is_empty()) && self.path.is_some() && !self.dialog_open();
        let mut asked: Option<(Side, usize)> = None;
        let mut refresh = false;

        ScrollArea::vertical().id_salt("webcraft-files-scroll").auto_shrink([false, true]).show(ui, |ui| {
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                let line = match (&host, files_host) {
                    (None, _) => tr("No host is connected. Connect one in Publish to see its files.").to_owned(),
                    (Some(h), Some(_)) => tf("On {host}", &[("host", &describe(h))]),
                    (Some(h), None) => tf("{host} takes a built site, not a folder of files, so there are no files to list or move here.", &[("host", &describe(h))]),
                };
                ui.add(egui::Label::new(line).wrap_mode(egui::TextWrapMode::Wrap));
            });
            ui.horizontal_wrapped(|ui| {
                if ui.add_enabled(!busy, Button::new(tr("Refresh files"))).tip(tr("Looks again at the files on the site and on the host.")).clicked() {
                    refresh = true;
                }
                if ui.add_enabled(can_put, Button::new(tr("Put on the host"))).tip(tr("Sends the chosen files from the site to the host.")).clicked() {
                    asked = Some((Side::Site, site_active));
                }
                if ui.add_enabled(can_get, Button::new(tr("Get from the host"))).tip(tr("Brings the chosen files from the host into the site.")).clicked() {
                    asked = Some((Side::Host, host_active));
                }
            });
            if let Some(why) = &self.publish.files.export_error {
                ui.label(why.as_str());
            }
            if let Some(why) = &self.publish.files.images_error {
                ui.label(why.as_str());
            }
            if self.path.is_none() {
                ui.label(tr("Save the site to list the pictures in its folder, and to get files into it."));
            }

            ui.strong(tr("This site"));
            let site_rows: Vec<String> = rows.iter().map(|row| site_row_text(row, remote.as_deref())).collect();
            if site_rows.is_empty() {
                ui.label(tr("The site has no files to list."));
            }
            let events = ui
                .push_id("webcraft-files-site", |ui| {
                    ListBox::new(tr("This site"), &site_rows, Some(site_active))
                        .click_activates(false)
                        .listening(listening)
                        .reveal_active(true)
                        .show(ui)
                })
                .inner;
            for event in events {
                match event {
                    Event::Move(index) => self.publish.files.active_site = index,
                    Event::Activate(index) => {
                        self.publish.files.active_site = index;
                        if can_put {
                            asked = Some((Side::Site, index));
                        }
                    }
                    Event::Delete(_) => self.status = tr("Nothing is deleted from here.").to_owned(),
                    Event::Shift(..) => {}
                }
            }

            ui.strong(tr("On the host"));
            match (&remote, files_host, &self.publish.files.remote_error) {
                (_, None, _) => {}
                (_, _, Some(why)) => {
                    ui.label(why.as_str());
                }
                (None, Some(_), None) => {
                    ui.label(if busy { tr("Listing the host's files…") } else { tr("The host's files aren't listed yet. Choose Refresh files.") });
                }
                (Some(files), Some(_), None) if files.is_empty() => {
                    ui.label(tr("The host has no files yet."));
                }
                _ => {}
            }
            let host_rows: Vec<String> = remote.as_deref().unwrap_or_default().iter().map(host_row_text).collect();
            let events = ui
                .push_id("webcraft-files-host", |ui| {
                    ListBox::new(tr("On the host"), &host_rows, Some(host_active))
                        .click_activates(false)
                        .listening(listening)
                        .reveal_active(true)
                        .show(ui)
                })
                .inner;
            for event in events {
                match event {
                    Event::Move(index) => self.publish.files.active_host = index,
                    Event::Activate(index) => {
                        self.publish.files.active_host = index;
                        if can_get {
                            asked = Some((Side::Host, index));
                        }
                    }
                    Event::Delete(_) => self.status = tr("Nothing is deleted from here.").to_owned(),
                    Event::Shift(..) => {}
                }
            }
            if files_host.is_some_and(|h| !h.live_at_top()) {
                ui.label(tr(
                    "Making a draft live replaces everything in the live folder, so the next one removes a file put here by hand. Put a file again after it, or choose a host whose live site is at its top.",
                ));
            }
        });

        if refresh {
            self.files_refresh(true);
        }
        if let Some((side, index)) = asked {
            match side {
                Side::Site => self.files_ask_put(rows.get(index)),
                Side::Host => self.files_ask_get(remote.as_deref().and_then(|r| r.get(index))),
            }
        }
    }

    /// Opens the question for putting a file of the site on the host.
    fn files_ask_put(&mut self, row: Option<&LocalRow>) {
        let Some(row) = row else { return };
        if let Err(why) = webcraft_publish::store::path_ok(&row.path) {
            self.fail(tr("Couldn't put the file"), why.sentence());
            return;
        }
        let there = self.publish.files.remote.as_ref().and_then(|files| files.iter().find(|f| f.path == row.path)).map(|f| (f.size, f.modified));
        let what = What::Put { path: row.path.clone(), image: row.image, there };
        self.publish.files.confirm = Some(Confirm { what, fresh: true });
    }

    /// Opens the question for getting a file from the host into the site's folder.
    fn files_ask_get(&mut self, file: Option<&HostFile>) {
        let Some(file) = file else { return };
        let Some(dir) = self.site_dir() else {
            self.fail(tr("Couldn't get the file"), tr("Save the site first, so it has a folder."));
            return;
        };
        if let Err(why) = webcraft_publish::store::path_ok(&file.path) {
            self.fail(tr("Couldn't get the file"), why.sentence());
            return;
        }
        // The site file itself is never what a Get writes.
        if self.path.as_deref().and_then(std::path::Path::file_name).and_then(std::ffi::OsStr::to_str) == Some(file.path.as_str()) {
            self.fail(tr("Couldn't get the file"), tr("That is the site's own file, so Get leaves it alone."));
            return;
        }
        match self.files.site_file_info(&dir, &file.path) {
            Ok(here) => self.publish.files.confirm = Some(Confirm { what: What::Get { path: file.path.clone(), here }, fresh: true }),
            Err(why) => self.fail(tr("Couldn't get the file"), why),
        }
    }

    /// The question Get and Put ask. Its confirm button is the only code that starts a write.
    pub(crate) fn files_modal(&mut self, ctx: &egui::Context) {
        let Some(mut confirm) = self.publish.files.confirm.take() else { return };
        let (title, question, detail, yes) = match &confirm.what {
            What::Put { path, there, .. } => match there {
                Some((size, modified)) => (
                    tr("Put a file on the host"),
                    tf("Put {path} on the host?", &[("path", &ltr(path))]),
                    tf(
                        "Replaces {path} on the host{file}. The file that is there now isn't kept.",
                        &[("path", &ltr(path)), ("file", &describe_file(*size, *modified))],
                    ),
                    tf("Replace {path}", &[("path", &ltr(path))]),
                ),
                None => (
                    tr("Put a file on the host"),
                    tf("Put {path} on the host?", &[("path", &ltr(path))]),
                    tf("{path} isn't on the host yet, so this adds it. Nothing is replaced.", &[("path", &ltr(path))]),
                    tf("Put {path}", &[("path", &ltr(path))]),
                ),
            },
            What::Get { path, here } => match here {
                Some(info) => (
                    tr("Get a file from the host"),
                    tf("Get {path} from the host?", &[("path", &ltr(path))]),
                    tf(
                        "Replaces {path} in the site's folder{file}.",
                        &[("path", &ltr(path)), ("file", &describe_file(Some(info.size), info.modified))],
                    ),
                    tf("Replace {path}", &[("path", &ltr(path))]),
                ),
                None => (
                    tr("Get a file from the host"),
                    tf("Get {path} from the host?", &[("path", &ltr(path))]),
                    tf("{path} isn't in the site's folder yet, so this adds it. Nothing is replaced.", &[("path", &ltr(path))]),
                    tf("Get {path}", &[("path", &ltr(path))]),
                ),
            },
        };
        #[derive(PartialEq)]
        enum Move {
            Stay,
            Cancel,
            Yes,
        }
        let mut mv = Move::Stay;
        let mut fresh = std::mem::take(&mut confirm.fresh);
        egui::Modal::new(Id::unique("webcraft-files-confirm")).show(ctx, |ui| {
            ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                node.set_role(Role::AlertDialog);
                node.set_modal();
                node.set_label(title);
            });
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                mv = Move::Cancel;
            }
            ui.heading(title);
            ui.label(question.as_str());
            ui.label(detail.as_str());
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                // The keyboard starts on Cancel, so a stray Enter changes nothing.
                let cancel = ui.add(Button::new(tr("Cancel"))).tip(tr("Closes this window and moves nothing."));
                if std::mem::take(&mut fresh) {
                    cancel.request_focus();
                }
                if cancel.clicked() {
                    mv = Move::Cancel;
                }
                if ui.add(Button::new(yes.as_str())).tip(tr("Goes ahead as the question says.")).clicked() {
                    mv = Move::Yes;
                }
            });
        });
        match mv {
            Move::Stay => self.publish.files.confirm = Some(confirm),
            Move::Cancel => {
                self.pending_focus = Some(Region::Files);
                self.status = tr("Cancelled. Nothing was changed.").to_owned();
            }
            Move::Yes => {
                self.pending_focus = Some(Region::Files);
                self.files_confirmed(confirm.what);
            }
        }
    }

    /// What the confirmed button does. This function is the only place in the editor that makes a `HostPut`, and the only one that
    /// makes a `HostGet`.
    fn files_confirmed(&mut self, what: What) {
        let Some(host) = self.doc.site().host.clone() else { return };
        match what {
            What::Put { path, image, there } => {
                let bytes = match self.files_local_bytes(&path, image) {
                    Ok(bytes) => bytes,
                    Err(why) => return self.fail(tr("Couldn't put the file"), why),
                };
                let saying = tf("Putting {path} on the host…", &[("path", &ltr(&path))]);
                let request = Request::HostPut { host, path: path.clone(), bytes, replace: there.is_some() };
                self.publish_start(request, Job::FilesPut(path), &saying);
            }
            What::Get { path, here } => {
                let saying = tf("Getting {path} from the host…", &[("path", &ltr(&path))]);
                self.publish_start(Request::HostGet { host, path: path.clone() }, Job::FilesGet { path, replace: here.is_some() }, &saying);
            }
        }
    }

    /// The bytes of a file of the site as they are now: an export's file is made again, a picture is read from the folder.
    fn files_local_bytes(&mut self, path: &str, image: bool) -> Result<Vec<u8>, String> {
        if image {
            let dir = self.site_dir().ok_or_else(|| tr("Save the site first, so it has a folder.").to_owned())?;
            return self.files.site_file_read(&dir, path);
        }
        let files = webcraft_export::export(self.doc.site()).map_err(|why| tf("The site can't be exported: {why}", &[("why", &why.to_string())]))?;
        files
            .into_iter()
            .find(|f| f.path == path)
            .map(|f| f.contents.into_bytes())
            .ok_or_else(|| tf("{path} isn't one of the site's files any more.", &[("path", &ltr(path))]))
    }
}

fn site_row_text(row: &LocalRow, remote: Option<&[HostFile]>) -> String {
    let state = match remote {
        Some(files) if files.iter().any(|f| f.path == row.path) => format!(", {}", tr("on the host")),
        Some(_) => format!(", {}", tr("not on the host")),
        None => String::new(),
    };
    format!("{}, {}{state}", row.path, size_text(row.size))
}

fn host_row_text(file: &HostFile) -> String {
    let size = file.size.map(|s| format!(", {}", size_text(s))).unwrap_or_default();
    let when = when_text(file.modified);
    let when = if when.is_empty() { String::new() } else { format!(", {}", tf("changed {when}", &[("when", &ltr(&when))])) };
    format!("{}{size}{when}", file.path)
}
