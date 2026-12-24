//! A reader's review notes, read back as proposals (`docs/design.md` §14.4, WC-16c).
//!
//! A review draft's feedback layer sends or saves a snapshot of what the reader wrote
//! (`docs/schema/review-notes.schema.json`, whose limits are the constants below: the schema is built from them, so
//! there is one place). [`read_snapshot`] reads one, refusing what breaks a limit. [`OpenNotes`] holds the snapshots a
//! person opened and answers what is still open against the site as it is *now*:
//!
//! - a blank is done when its element already holds the reader's words;
//! - a photo is done when its slot already shows the file (the file's name is made from the slot and the file's own
//!   bytes, so a later look at the same notes knows it);
//! - an answer or comment is dismissed for the session.
//!
//! Nothing is saved in the site, and nothing here changes it: an [`Item`] may carry a [`Proposal`], which is only data
//! until the editor turns it into a [`Command`] and gives it to `Document::apply`, which judges it like any other.
//!
//! The snapshots come from clients' browsers, so every byte is hostile: sizes are checked before anything is
//! decoded, text is counted in characters as the schema counts it, and a file's kind comes from its first bytes.

use std::collections::BTreeMap;
use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use chrono::{DateTime, FixedOffset};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use webcraft_export::MAX_DEPTH;
use webcraft_model::{Alt, Element, ReviewMark, Site, Tag};

use crate::{Command, ElementPath};

/// The biggest snapshot file read by default, in bytes (`notes.file_bytes` in `[limits]` is the person's own).
pub const MAX_FILE_BYTES: usize = 40_000_000;
/// The most characters any text of a snapshot may have.
pub const MAX_TEXT: usize = 20_000;
/// The most entries a map of a snapshot may have.
pub const MAX_ENTRIES: usize = 200;
/// The most files a snapshot may list.
pub const MAX_UPLOADS: usize = 50;
/// The most characters a data URL may have: 25 MB of file, as base64, and its prefix.
pub const MAX_DATA: usize = 35_000_000;
/// The most characters a section's label (a key of `notes`) may have.
pub const MAX_LABEL: usize = 500;
/// The most characters a file's name may have.
pub const MAX_NAME: usize = 255;
/// The most characters the site's slug may have.
pub const MAX_SITE: usize = 64;
/// The most characters a page's slug may have.
pub const MAX_PAGE: usize = 255;
/// The most characters an id (of a blank, question or slot) may have.
pub const MAX_ID: usize = 64;
/// The most picture and video bytes held for all the snapshots a person has open, by default (`notes.open_bytes`).
pub const MAX_OPEN_BYTES: usize = 200_000_000;
/// The most snapshot files one folder is read for.
pub const MAX_FOLDER_FILES: usize = 100;

/// The kind of a file, from its first bytes. Never from its name, or from the type the reader's browser claimed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    Png,
    Jpeg,
    Gif,
    Webp,
    Avif,
    Mp4,
    Webm,
    /// Anything else: a document, an HTML page that is called `.png`, a video format that is not placed.
    Other,
}

impl FileKind {
    /// The kind of the file that starts with `bytes`.
    pub fn of(bytes: &[u8]) -> FileKind {
        let starts = |prefix: &[u8]| bytes.starts_with(prefix);
        if starts(b"\x89PNG\r\n\x1a\n") {
            FileKind::Png
        } else if starts(&[0xFF, 0xD8, 0xFF]) {
            FileKind::Jpeg
        } else if starts(b"GIF87a") || starts(b"GIF89a") {
            FileKind::Gif
        } else if bytes.get(..4) == Some(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
            FileKind::Webp
        } else if bytes.get(4..8) == Some(b"ftyp") {
            match bytes.get(8..12) {
                Some(b"avif" | b"avis") => FileKind::Avif,
                // Still pictures of the same container family are not video.
                Some(b"heic" | b"heix" | b"heim" | b"heis" | b"hevc" | b"hevx" | b"mif1" | b"msf1") | None => FileKind::Other,
                Some(_) => FileKind::Mp4,
            }
        } else if starts(&[0x1A, 0x45, 0xDF, 0xA3]) && bytes.get(..64).unwrap_or(bytes).windows(4).any(|w| w == b"webm") {
            FileKind::Webm
        } else {
            FileKind::Other
        }
    }

    /// Whether WebCraft places it in a slot as a picture.
    pub fn is_picture(self) -> bool {
        matches!(self, FileKind::Png | FileKind::Jpeg | FileKind::Gif | FileKind::Webp | FileKind::Avif)
    }

    /// Whether it is a video, which is saved and not placed (the model has no video element).
    pub fn is_video(self) -> bool {
        matches!(self, FileKind::Mp4 | FileKind::Webm)
    }

    /// The extension a saved file of this kind gets; `None` for a file that isn't saved.
    pub fn extension(self) -> Option<&'static str> {
        match self {
            FileKind::Png => Some("png"),
            FileKind::Jpeg => Some("jpg"),
            FileKind::Gif => Some("gif"),
            FileKind::Webp => Some("webp"),
            FileKind::Avif => Some("avif"),
            FileKind::Mp4 => Some("mp4"),
            FileKind::Webm => Some("webm"),
            FileKind::Other => None,
        }
    }
}

/// Where a file's bytes are.
#[derive(Clone, Debug)]
enum Payload {
    /// Inside the snapshot, decoded.
    Bytes(Arc<Vec<u8>>),
    /// Kept by the host, to be fetched (WC-16d): the key it answered.
    Hosted,
    /// Inside the snapshot, but not readable: the sentence says why.
    Unreadable(String),
}

/// A file the reader added.
#[derive(Clone, Debug)]
struct Upload {
    slot: Option<String>,
    name: String,
    note: String,
    payload: Payload,
}

/// One snapshot, read and checked: what a reader sent for one page.
#[derive(Clone, Debug)]
pub struct Snapshot {
    site: String,
    page: String,
    sent_at: DateTime<FixedOffset>,
    name: String,
    general: String,
    fills: BTreeMap<String, String>,
    answers: BTreeMap<String, String>,
    notes: BTreeMap<String, String>,
    uploads: Vec<Upload>,
}

impl Snapshot {
    /// The page's slug the notes were written on.
    pub fn page(&self) -> &str {
        &self.page
    }

    /// The reader's name, or empty.
    pub fn sender(&self) -> &str {
        &self.name
    }

    /// The site's slug, as the draft named it.
    pub fn site(&self) -> &str {
        &self.site
    }

    /// The picture and video bytes this snapshot holds.
    fn bytes(&self) -> usize {
        self.uploads
            .iter()
            .map(|u| match &u.payload {
                Payload::Bytes(b) => b.len(),
                _ => 0,
            })
            .sum()
    }
}

#[derive(Deserialize)]
struct Head {
    format: Option<serde_json::Value>,
    version: Option<serde_json::Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Raw {
    site: String,
    page: String,
    sent_at: String,
    name: String,
    general: String,
    fills: BTreeMap<String, String>,
    answers: BTreeMap<String, String>,
    notes: BTreeMap<String, String>,
    uploads: Vec<RawUpload>,
}

#[derive(Deserialize)]
struct RawUpload {
    slot: Option<String>,
    name: String,
    note: String,
    key: Option<String>,
    data: Option<String>,
}

fn slug_like(text: &str, max: usize) -> bool {
    let n = text.chars().count();
    n >= 1 && n <= max && text.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn too_long(text: &str, max: usize) -> bool {
    text.chars().nth(max).is_some()
}

/// Reads a snapshot, or says in one sentence why it is refused: it is over the size limit, isn't JSON, isn't
/// `webcraft-review-notes` version 1, or breaks a limit of the schema (`docs/schema/review-notes.schema.json`).
/// A file the snapshot lists that can't be read is not a refusal: it is listed, and said.
pub fn read_snapshot(text: &str) -> Result<Snapshot, String> {
    let most = webcraft_model::limits::most(webcraft_model::limits::current().notes.file_bytes);
    if text.len() > most {
        return Err(format!("The file is over {} MB, which is more than a reader's notes are.", most / 1_000_000));
    }
    let head: Head = match serde_json::from_str(text) {
        Ok(head) => head,
        // JSON that isn't an object (a number, a list) is a file of another kind; only a syntax error is "not JSON".
        Err(_) if serde_json::from_str::<serde::de::IgnoredAny>(text).is_ok() => {
            return Err("The file isn't a WebCraft review notes file (its format isn't \"webcraft-review-notes\").".to_owned());
        }
        Err(_) => return Err("The file isn't JSON, so it isn't a reader's notes.".to_owned()),
    };
    if head.format.as_ref().and_then(serde_json::Value::as_str) != Some("webcraft-review-notes") {
        return Err("The file isn't a WebCraft review notes file (its format isn't \"webcraft-review-notes\").".to_owned());
    }
    if head.version.as_ref().and_then(serde_json::Value::as_u64) != Some(1) {
        return Err("These notes are in a version of the format this WebCraft doesn't read (it reads version 1).".to_owned());
    }
    let raw: Raw = serde_json::from_str(text).map_err(|why| format!("The notes break the format: {why}."))?;
    if !slug_like(&raw.site, MAX_SITE) {
        return Err(format!("The notes' site must be 1 to {MAX_SITE} characters of a-z, 0-9 and -."));
    }
    if !slug_like(&raw.page, MAX_PAGE) {
        return Err(format!("The notes' page must be 1 to {MAX_PAGE} characters of a-z, 0-9 and -."));
    }
    let sent_at = DateTime::parse_from_rfc3339(&raw.sent_at).map_err(|_| "The notes' sentAt isn't a date and time (RFC 3339).".to_owned())?;
    let texts = [("name", &raw.name), ("general comments", &raw.general)];
    for (what, value) in texts {
        if too_long(value, MAX_TEXT) {
            return Err(format!("The notes' {what} are over {MAX_TEXT} characters."));
        }
    }
    for (what, map, ids) in [("fills", &raw.fills, true), ("answers", &raw.answers, true), ("notes", &raw.notes, false)] {
        if map.len() > MAX_ENTRIES {
            return Err(format!("The notes have more than {MAX_ENTRIES} {what}."));
        }
        for (key, value) in map {
            if ids && !slug_like(key, MAX_ID) {
                return Err(format!("A key of the notes' {what} must be 1 to {MAX_ID} characters of a-z, 0-9 and -."));
            }
            if !ids && (key.is_empty() || too_long(key, MAX_LABEL)) {
                return Err(format!("A section label of the notes must be 1 to {MAX_LABEL} characters."));
            }
            if too_long(value, MAX_TEXT) {
                return Err(format!("A text of the notes' {what} is over {MAX_TEXT} characters."));
            }
        }
    }
    if raw.uploads.len() > MAX_UPLOADS {
        return Err(format!("The notes list more than {MAX_UPLOADS} files."));
    }
    let mut uploads = Vec::with_capacity(raw.uploads.len());
    for upload in raw.uploads {
        uploads.push(read_upload(upload)?);
    }
    Ok(Snapshot {
        site: raw.site,
        page: raw.page,
        sent_at,
        name: raw.name,
        general: raw.general,
        fills: raw.fills,
        answers: raw.answers,
        notes: raw.notes,
        uploads,
    })
}

fn read_upload(raw: RawUpload) -> Result<Upload, String> {
    let n = raw.name.chars().count();
    if n == 0 || n > MAX_NAME {
        return Err(format!("A file's name in the notes must be 1 to {MAX_NAME} characters."));
    }
    if too_long(&raw.note, MAX_TEXT) {
        return Err(format!("A file's note in the notes is over {MAX_TEXT} characters."));
    }
    if let Some(slot) = &raw.slot
        && !slug_like(slot, MAX_ID)
    {
        return Err(format!("A file's slot in the notes must be 1 to {MAX_ID} characters of a-z, 0-9 and -."));
    }
    let payload = match (raw.key, raw.data) {
        (Some(key), None) => {
            if key.is_empty() || too_long(&key, MAX_TEXT) {
                return Err(format!("A file's key in the notes must be 1 to {MAX_TEXT} characters."));
            }
            Payload::Hosted
        }
        (None, Some(data)) => {
            if !data.starts_with("data:") || data.len() > MAX_DATA {
                return Err(format!("A file's data in the notes must be a data URL of at most {} MB.", MAX_DATA / 1_000_000));
            }
            match decode_data_url(&data) {
                Ok(bytes) => Payload::Bytes(Arc::new(bytes)),
                Err(why) => Payload::Unreadable(why),
            }
        }
        _ => return Err("A file in the notes must have a key or data, one of the two.".to_owned()),
    };
    Ok(Upload { slot: raw.slot, name: raw.name, note: raw.note, payload })
}

/// The bytes of a base64 data URL, or why they can't be had. The size was capped by the caller; the decoded size is
/// checked here before anything is decoded.
fn decode_data_url(url: &str) -> Result<Vec<u8>, String> {
    let rest = url.strip_prefix("data:").ok_or_else(|| "The file isn't a data URL.".to_owned())?;
    let (header, body) = rest.split_once(',').ok_or_else(|| "The file's data URL has no data.".to_owned())?;
    if !header.to_ascii_lowercase().ends_with(";base64") {
        return Err("The file's data URL isn't base64.".to_owned());
    }
    // Four characters make three bytes.
    if body.len() / 4 * 3 > MAX_DATA / 4 * 3 {
        return Err("The file is bigger than a reader's notes carry.".to_owned());
    }
    STANDARD.decode(body).map_err(|_| "The file's data isn't valid base64.".to_owned())
}

/// The first eight hex digits of the SHA-256 of `bytes`: a short name for a file's content and for ids.
fn short_hash(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().take(4).map(|b| format!("{b:02x}")).collect()
}

/// What one open note is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// The reader's words over a blank.
    Blank,
    /// The reader's answer to a question.
    Answer,
    /// The reader's comment on a section.
    Comment,
    /// A file added to a picture slot.
    Photo,
    /// A file with no slot.
    File,
    /// The reader's general comments and name.
    General,
}

/// Where an item stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// It is on the page and can be read, and accepted if it has a proposal.
    Open,
    /// Its element, slot or page is no longer there; it is listed so nothing is lost.
    Gone,
    /// The host kept the file; WC-16d fetches it.
    Waiting,
    /// A file that can't be placed, and why.
    Unplaced(String),
}

/// Information about a file of a note.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileInfo {
    pub name: String,
    pub size: usize,
    pub kind: FileKind,
}

/// What accepting a photo does with the page's element.
#[derive(Clone, Debug)]
enum Onto {
    /// The slot is an image: it gets the file as its source, and this alt text.
    Image(Alt),
    /// The slot is a box: an image with this alt text is added as its first child.
    Box(String),
}

/// A picture or video to save into the site's folder, under `images/`, as `<stem>.<extension>`.
#[derive(Clone, Debug)]
pub struct SaveFile {
    /// The name without its extension: the slot's id and the first digits of the file's hash.
    pub stem: String,
    pub extension: &'static str,
    pub bytes: Arc<Vec<u8>>,
}

/// What accepting a note does. It is data until the editor applies it.
#[derive(Clone, Debug)]
pub enum Proposal {
    /// Set the element's text to the reader's words.
    Text { path: ElementPath, text: String },
    /// Save the picture, then show it in the slot.
    Photo { path: ElementPath, file: SaveFile, onto: OntoSlot },
    /// Save the video; it is not placed.
    Video { file: SaveFile },
}

/// How a photo goes into its slot (opaque: made by [`OpenNotes::items`]).
#[derive(Clone, Debug)]
pub struct OntoSlot(Onto);

impl Proposal {
    /// The file this proposal saves first, if any.
    pub fn file(&self) -> Option<&SaveFile> {
        match self {
            Proposal::Text { .. } => None,
            Proposal::Photo { file, .. } | Proposal::Video { file } => Some(file),
        }
    }

    /// The command that applies the proposal once the file is saved as `saved` (a path relative to the site's
    /// folder, `images/…`). `None` for a video, which changes nothing in the site.
    pub fn command(&self, saved: &str) -> Option<Command> {
        match self {
            Proposal::Text { path, text } => Some(Command::SetText { path: path.clone(), text: Some(text.clone()), group: None }),
            Proposal::Photo { path, onto, .. } => Some(match &onto.0 {
                Onto::Image(alt) => Command::SetTag { path: path.clone(), tag: Tag::Img { src: saved.to_owned(), alt: alt.clone() } },
                Onto::Box(alt) => Command::Add {
                    parent: path.clone(),
                    index: 0,
                    element: Element::new(Tag::Img { src: saved.to_owned(), alt: Alt::Text(alt.clone()) }, "Photo"),
                },
            }),
            Proposal::Video { .. } => None,
        }
    }
}

/// One open note, as the Notes panel and the agents' `review_notes` show it.
#[derive(Clone, Debug)]
pub struct Item {
    /// Stable: the same note has the same id each time the notes are opened or the list is asked for (see [`OpenNotes`]).
    pub id: String,
    pub kind: Kind,
    /// The page's slug.
    pub page: String,
    /// The element it is about, on that page, when it is still there.
    pub path: Option<ElementPath>,
    /// The element's layer name (may be empty), or the mark's label for a note that is no longer on the page.
    pub layer: String,
    /// The reader's words, or the file's own note.
    pub words: String,
    /// The reader's name, or empty.
    pub sender: String,
    pub file: Option<FileInfo>,
    pub state: State,
    /// Something to say about it: several sections share a label.
    pub warning: Option<String>,
    pub proposal: Option<Proposal>,
    /// What the note says, hashed, so that a new send with other words is a new note.
    content: String,
}

/// The snapshots a person opened, and what they dismissed. It lives with the window, never in the site.
#[derive(Clone, Debug, Default)]
pub struct OpenNotes {
    snapshots: Vec<Snapshot>,
    /// Dismissed ids, with the hash of what they said when they were dismissed.
    dismissed: BTreeMap<String, String>,
    /// Counts up whenever the snapshots or what is dismissed change, so a caller can cache [`OpenNotes::items`].
    version: u64,
}

/// What [`OpenNotes::add`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Added {
    /// The snapshot is open.
    New,
    /// It replaced an older one from the same reader for the same page.
    Replaced,
    /// An open one from the same reader for the same page is newer, so it was left out.
    Older,
}

impl OpenNotes {
    pub fn new() -> OpenNotes {
        OpenNotes::default()
    }

    /// Whether no snapshot is open.
    pub fn is_empty(&self) -> bool {
        self.snapshots.is_empty()
    }

    /// How many snapshots are open.
    pub fn len(&self) -> usize {
        self.snapshots.len()
    }

    /// A number that changes when the notes do.
    pub fn version(&self) -> u64 {
        self.version
    }

    /// Opens a snapshot. For each page and reader's name the newest (`sentAt`) wins, since each send is a whole
    /// snapshot; of two sent at the same time the one opened later does.
    pub fn add(&mut self, snapshot: Snapshot) -> Result<Added, String> {
        let same = |s: &Snapshot| s.page == snapshot.page && s.name == snapshot.name;
        let at = self.snapshots.iter().position(same);
        if let Some(i) = at
            && self.snapshots.get(i).is_some_and(|old| old.sent_at > snapshot.sent_at)
        {
            return Ok(Added::Older);
        }
        let held: usize = self.snapshots.iter().enumerate().filter(|(i, _)| Some(*i) != at).map(|(_, s)| s.bytes()).sum();
        let most = webcraft_model::limits::most(webcraft_model::limits::current().notes.open_bytes);
        if held.saturating_add(snapshot.bytes()) > most {
            return Err(format!("The notes open together would hold over {} MB of pictures; close some first.", most / 1_000_000));
        }
        self.version = self.version.saturating_add(1);
        match at {
            Some(i) => {
                if let Some(slot) = self.snapshots.get_mut(i) {
                    *slot = snapshot;
                }
                Ok(Added::Replaced)
            }
            None => {
                self.snapshots.push(snapshot);
                Ok(Added::New)
            }
        }
    }

    /// Closes every snapshot and forgets what was dismissed.
    pub fn clear(&mut self) {
        self.snapshots.clear();
        self.dismissed.clear();
        self.version = self.version.saturating_add(1);
    }

    /// Dismisses the item `id` as it says now: it is not listed again while it says the same.
    pub fn dismiss(&mut self, item: &Item) {
        self.dismissed.insert(item.id.clone(), item.content.clone());
        self.version = self.version.saturating_add(1);
    }

    /// What is still open on `site`, page by page in the site's order, each page's readers by name. Items that are done
    /// (see the module documentation) or dismissed are left out.
    pub fn items(&self, site: &Site) -> Vec<Item> {
        let mut order: Vec<(usize, &Snapshot)> =
            self.snapshots.iter().map(|s| (site.pages.iter().position(|p| p.slug == s.page).unwrap_or(usize::MAX), s)).collect();
        order.sort_by(|a, b| (a.0, &a.1.name).cmp(&(b.0, &b.1.name)));
        let mut out = Vec::new();
        for (index, snapshot) in order {
            let marks = site.pages.get(index).map(|page| marks_of(&page.body)).unwrap_or_default();
            out.extend(snapshot_items(snapshot, &marks, index != usize::MAX));
        }
        out.retain(|item| self.dismissed.get(&item.id) != Some(&item.content));
        out
    }
}

/// An element that carries a review mark, with where it is.
type Marked<'a> = (ElementPath, &'a Element);

fn marks_of(body: &[Element]) -> Vec<Marked<'_>> {
    fn walk<'a>(list: &'a [Element], at: &mut Vec<usize>, depth: usize, out: &mut Vec<Marked<'a>>) {
        for (index, element) in list.iter().enumerate() {
            at.push(index);
            if let Some(mark) = &element.review {
                out.push((at.clone(), element));
                // A question holds nothing that counts.
                if matches!(mark, ReviewMark::Ask { .. }) {
                    at.pop();
                    continue;
                }
            }
            if depth < MAX_DEPTH {
                walk(&element.children, at, depth.saturating_add(1), out);
            }
            at.pop();
        }
    }
    let mut out = Vec::new();
    walk(body, &mut Vec::new(), 0, &mut out);
    out
}

/// Whether `src` is a file saved for the slot as `stem` (`images/<stem>.png`, or with a number after it).
fn is_saved_as(src: &str, stem: &str) -> bool {
    let name = src.rsplit('/').next().unwrap_or(src);
    name.strip_prefix(stem).is_some_and(|rest| rest.starts_with('.') || rest.starts_with('-'))
}

/// Whether the slot's element already shows the file saved as `stem`.
fn shows(element: &Element, stem: &str) -> bool {
    let is = |e: &Element| matches!(&e.tag, Tag::Img { src, .. } if is_saved_as(src, stem));
    is(element) || element.children.iter().any(is)
}

fn snapshot_items(snapshot: &Snapshot, marks: &[Marked<'_>], page_found: bool) -> Vec<Item> {
    let who = short_hash(snapshot.name.as_bytes());
    let base = |kind: Kind, key: &str, words: &str| Item {
        id: format!("{}:{}:{key}:{who}", kind_word(kind), snapshot.page),
        kind,
        page: snapshot.page.clone(),
        path: None,
        layer: String::new(),
        words: words.to_owned(),
        sender: snapshot.name.clone(),
        file: None,
        state: if page_found { State::Open } else { State::Gone },
        warning: None,
        proposal: None,
        content: short_hash(words.as_bytes()),
    };
    // Matched items come first, in the page's order; then those no longer on the page; then files; then general.
    let mut matched: Vec<(ElementPath, Item)> = Vec::new();
    let mut gone: Vec<Item> = Vec::new();
    let mut files: Vec<Item> = Vec::new();
    let find = |wanted: &dyn Fn(&ReviewMark) -> bool| marks.iter().filter(|(_, e)| e.review.as_ref().is_some_and(wanted)).collect::<Vec<_>>();
    for (id, words) in &snapshot.fills {
        if words.trim().is_empty() {
            continue;
        }
        let mut item = base(Kind::Blank, id, words);
        match find(&|m| matches!(m, ReviewMark::Fill { id: mark, .. } if mark == id)).first() {
            Some((path, element)) => {
                if element.text.as_deref() == Some(words.as_str()) {
                    continue;
                }
                item.path = Some(path.clone());
                item.layer = element.name.clone();
                item.proposal = Some(Proposal::Text { path: path.clone(), text: words.clone() });
                matched.push((path.clone(), item));
            }
            None => {
                item.state = State::Gone;
                item.layer = id.clone();
                gone.push(item);
            }
        }
    }
    for (id, words) in &snapshot.answers {
        if words.trim().is_empty() {
            continue;
        }
        let mut item = base(Kind::Answer, id, words);
        match find(&|m| matches!(m, ReviewMark::Ask { id: mark, .. } if mark == id)).first() {
            Some((path, element)) => {
                item.path = Some(path.clone());
                item.layer = match &element.review {
                    Some(ReviewMark::Ask { question, .. }) => question.clone(),
                    _ => element.name.clone(),
                };
                matched.push((path.clone(), item));
            }
            None => {
                item.state = State::Gone;
                item.layer = id.clone();
                gone.push(item);
            }
        }
    }
    for (label, words) in &snapshot.notes {
        if words.trim().is_empty() {
            continue;
        }
        let mut item = base(Kind::Comment, &short_hash(label.as_bytes()), words);
        let sections = find(&|m| matches!(m, ReviewMark::Note { label: mark } if mark == label));
        match sections.first() {
            Some((path, element)) => {
                item.path = Some(path.clone());
                item.layer = element.name.clone();
                if sections.len() > 1 {
                    item.warning = Some(format!("{} sections share the comment label “{label}”; the comment is shown on the first.", sections.len()));
                }
                matched.push((path.clone(), item));
            }
            None => {
                item.state = State::Gone;
                item.layer = label.clone();
                gone.push(item);
            }
        }
    }
    matched.sort_by(|a, b| a.0.cmp(&b.0));
    for upload in &snapshot.uploads {
        files.extend(upload_item(upload, marks, &base));
    }
    let mut out: Vec<Item> = matched.into_iter().map(|(_, item)| item).collect();
    out.extend(gone);
    out.extend(files);
    if !snapshot.general.trim().is_empty() {
        let item = base(Kind::General, "-", &snapshot.general);
        out.push(item);
    }
    out
}

fn upload_item(upload: &Upload, marks: &[Marked<'_>], base: &dyn Fn(Kind, &str, &str) -> Item) -> Option<Item> {
    let (bytes, size) = match &upload.payload {
        Payload::Bytes(bytes) => (Some(bytes), bytes.len()),
        _ => (None, 0),
    };
    let kind = bytes.map_or(FileKind::Other, |b| FileKind::of(b));
    let content = bytes.map_or_else(|| short_hash(upload.name.as_bytes()), |b| short_hash(b));
    let key = match &upload.slot {
        Some(slot) => format!("{slot}.{content}"),
        None => format!("{}.{content}", short_hash(upload.name.as_bytes())),
    };
    let mut item = base(if upload.slot.is_some() { Kind::Photo } else { Kind::File }, &key, &upload.note);
    item.file = Some(FileInfo { name: upload.name.clone(), size, kind });
    item.content = content.clone();
    // Where it belongs comes first, so even a file that can't be placed says which slot it was for.
    let mut found = None;
    if let (Some(slot), true) = (&upload.slot, matches!(item.state, State::Open)) {
        found = marks.iter().find(|(_, e)| matches!(&e.review, Some(ReviewMark::Slot { id, .. }) if id == slot));
        match found {
            Some((path, element)) => {
                item.path = Some(path.clone());
                item.layer = element.name.clone();
            }
            None => {
                item.state = State::Gone;
                item.layer = slot.clone();
            }
        }
    }
    if matches!(item.state, State::Open) {
        item.state = match &upload.payload {
            Payload::Hosted => State::Waiting,
            Payload::Unreadable(why) => State::Unplaced(why.clone()),
            Payload::Bytes(_) if !(kind.is_picture() || kind.is_video()) => {
                State::Unplaced("This isn't a picture or a video WebCraft places, so it is only listed.".to_owned())
            }
            Payload::Bytes(_) if upload.slot.is_none() => State::Unplaced("It wasn't added to a picture slot, so it is only listed.".to_owned()),
            Payload::Bytes(_) => State::Open,
        };
    }
    let (Some(slot), Some(bytes), Some((path, element)), true) = (&upload.slot, bytes, found, matches!(item.state, State::Open)) else {
        return Some(item);
    };
    let Some(extension) = kind.extension() else { return Some(item) };
    let stem = format!("{slot}-{}", short_hash(bytes));
    let file = SaveFile { stem: stem.clone(), extension, bytes: bytes.clone() };
    if kind.is_video() {
        item.proposal = Some(Proposal::Video { file });
        item.warning = Some("The site has no video element, so accepting only saves the file into the site's folder.".to_owned());
        return Some(item);
    }
    if shows(element, &stem) {
        return None;
    }
    let label = match &element.review {
        Some(ReviewMark::Slot { label, .. }) => label.clone(),
        _ => String::new(),
    };
    let onto = match &element.tag {
        Tag::Img { alt, .. } => {
            let alt = match alt {
                Alt::Text(text) if !text.trim().is_empty() => alt.clone(),
                _ => Alt::Text(label),
            };
            Onto::Image(alt)
        }
        _ => Onto::Box(label),
    };
    item.proposal = Some(Proposal::Photo { path: path.clone(), file, onto: OntoSlot(onto) });
    Some(item)
}

fn kind_word(kind: Kind) -> &'static str {
    match kind {
        Kind::Blank => "blank",
        Kind::Answer => "answer",
        Kind::Comment => "comment",
        Kind::Photo => "photo",
        Kind::File => "file",
        Kind::General => "general",
    }
}

impl Kind {
    /// The kind as a lowercase word, as agents are told it.
    pub fn word(self) -> &'static str {
        kind_word(self)
    }
}
