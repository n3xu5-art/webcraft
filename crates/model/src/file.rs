//! The `.webcraft` file: a [`Site`] saved as JSON, with a format name and a version so a later
//! release can tell what it is reading.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::{
    Site, backend_ok, code_ok, content_ok, drawing_ok, forms_ok, mirrors_ok, review_ok, site_canary_ok, site_handover_ok, site_host_ok,
    style_island_ok, tokens_ok, type_ok, video_ok,
};

/// The `format` every `.webcraft` file carries.
pub const FORMAT: &str = "webcraft";
/// The newest version this release reads. A file is written as 1 unless it needs 2, 3 or 4 ([`file_version`]); 4 is written for a Markdown element
/// that shows what a visitor wrote (WC-48), which a build that reads 3 would open and leave empty; 3 is written for a form that starts
/// from a row's values (WC-38c), which a build that reads 2 would open and drop; 2 is written for a site
/// with services (WC-26a) or a stylesheet island, so every other file is byte for byte what it was. An older build refuses either
/// as [`FileError::TooNew`] instead of reading a split site without its services, or opening a version-1 file and dropping the
/// rules (`Site` has no `deny_unknown_fields`). Version 1 stayed 1 although `Layout::Free`,
/// `Element::drawn`, and (WC-16a) `Element::review`, `Element::role`, `Token::role` and
/// `Site::handover`, (WC-16d) `Site::host` and (WC-13a) the form tags (`form`, `label`, `input`, `textarea`, `select`, `option`,
/// `submit`) and (WC-13b1) `Site::backend` and a form's `flow` and (WC-24a) `Backend::auth`, `Backend::roles`, `Flow::access`,
/// `Page::access` and the `person` field kind were added (a site with data pages, WC-28a, is the next kind of file that is
/// written as 2: an older build ignores a collection's `shown_to`, a page's `inputs` and `item` and a respond's `values`, which
/// is a misreading rather than a refusal), and although `IslandSyntax::Html` was added: no WebCraft file
/// exists outside this repository yet, every one of these is optional and left out when empty, so a file without them is
/// byte for byte what it was and an older file opens unchanged. A file that does hold an `html` island is refused by an
/// older build, not misread: that build's reader doesn't know the syntax word, so the file fails to parse. This build
/// refuses a syntax word it doesn't know the same way, with a sentence ([`crate::unknown_syntax`]), before the parse.
pub const VERSION: u32 = 4;

/// The version `site` is written as: 4 when a visitor's text is shown as Markdown; 3 when a field that a person fills in starts from the site's data (an older build would open it with every
/// field empty); 2 when it has services, shows data, has mirrors (an older build would publish every version's
/// elements together) or has a stylesheet island (an older build would drop the rules) or a Markdown element (issue #185: an older build can't read the
/// tag, and says the file is too new rather than that it is broken), else 1. The one place that decides it, so a
/// later feature that an older build must not misread adds its condition here.
pub fn file_version(site: &Site) -> u32 {
    if crate::site_needs_version_4(site) {
        4
    } else if crate::site_needs_version_3(site) {
        3
    } else if site.backend.services.is_empty()
        && !crate::site_has_data(site)
        && site.mirrors.is_empty()
        && site.style_island.is_none()
        && !crate::site_has_markdown(site)
        && !crate::has_media(site)
        && !crate::has_carousel(site)
    {
        1
    } else {
        2
    }
}
/// Largest file [`from_json`] reads by default, checked before any parsing; `files.site_bytes` in `[limits]` is the person's own
/// (design §38, [`crate::limits`]).
pub const MAX_FILE_BYTES: usize = 64 * 1024 * 1024;

/// The largest file [`from_json`] reads now: `files.site_bytes`, `usize::MAX` for no limit.
pub fn max_file_bytes() -> usize {
    crate::limits::most(crate::limits::current().files.site_bytes)
}

/// The whole file: a header and the site.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteFile {
    pub format: String,
    pub version: u32,
    /// Each part that pages share, once (`docs/design.md` §40). Where it stands, a page has a place for it: `{"part": "header"}`.
    #[serde(default, skip_serializing_if = "crate::Parts::is_empty")]
    pub parts: crate::Parts,
    pub site: Site,
}

/// Why a file can't be read or written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileError {
    /// The text is longer than [`max_file_bytes`]; holds its length in bytes.
    TooLarge(usize),
    /// The file's `format` is not `"webcraft"`.
    BadFormat,
    /// The file's `version` is newer than this release reads; holds the version.
    TooNew(u64),
    /// The text is not JSON, or not a site; holds the parser's message.
    Json(String),
    /// Saving would write a file that can't be opened again (a size or position that isn't a
    /// number, or a site over [`max_file_bytes`]); holds why it wouldn't open.
    WouldNotReopen(String),
    /// The site breaks the rule for drawn elements ([`drawing_ok`]); holds the sentence.
    BadDrawing(String),
    /// The site breaks the rule for colour tokens ([`tokens_ok`]); holds the sentence.
    BadColours(String),
    /// The site has an element where HTML doesn't allow it ([`content_ok`]); holds the sentence.
    BadContent(String),
    /// The site has code that breaks its rules ([`code_ok`]): too long, with children or text, or
    /// page code without exactly one marker line; holds the sentence.
    BadCode(String),
    /// The site breaks the rules for fonts, text properties or the light/dark switch ([`type_ok`]);
    /// holds the sentence.
    BadType(String),
    /// The site breaks the rules for review marks ([`review_ok`]); holds the sentence.
    BadReview(String),
    /// The site's host has settings that can't be used ([`site_host_ok`]); holds the sentence.
    BadHost(String),
    /// The site's designer line or handover note can't be used ([`site_handover_ok`]); holds the sentence.
    BadHandover(String),
    /// The site's canary age can't be used ([`site_canary_ok`]); holds the sentence.
    BadCanary(String),
    /// The site's mirrors, or an element's `shownOn`, can't be used ([`mirrors_ok`]); holds the sentence.
    BadMirrors(String),
    /// A video breaks its rule ([`video_ok`]); holds the sentence.
    BadVideo(String),
    /// A form, label or control breaks its rule ([`forms_ok`]); holds the sentence.
    BadForm(String),
    /// The backend breaks a rule ([`backend_ok`]), or names a kind this release doesn't know ([`crate::unknown_kind`]);
    /// holds the sentence.
    BadBackend(String),
    /// The stylesheet island breaks its rule ([`crate::style_island_ok`]); holds the sentence.
    BadStyle(String),
    /// A Markdown element is longer than one may be ([`crate::markdown_ok`]); holds the sentence.
    BadMarkdown(String),
    /// A media element breaks its rule ([`crate::media_ok`]); holds the sentence.
    BadMedia(String),
    /// The parts that pages share break their rule ([`crate::parts_ok`]); holds the sentence.
    BadParts(String),
    /// A carousel breaks its rule ([`crate::carousel_ok`]); holds the sentence.
    BadCarousel(String),
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FileError::TooLarge(n) => write!(f, "the file is {n} bytes; the limit is {}", max_file_bytes()),
            FileError::BadFormat => write!(f, "this is not a WebCraft file"),
            FileError::TooNew(v) => write!(f, "the file is version {v}; this program reads up to version {VERSION}"),
            FileError::Json(msg) => write!(f, "the file could not be read: {msg}"),
            FileError::BadDrawing(why) => write!(f, "the file has a drawing that doesn't make sense: {why}"),
            FileError::BadColours(why) => write!(f, "the file has colours that don't make sense: {why}"),
            FileError::BadContent(why) => write!(f, "the file has elements in places HTML doesn't allow: {why}"),
            FileError::BadCode(why) => write!(f, "the file has code that doesn't follow the rules for code: {why}"),
            FileError::BadType(why) => write!(f, "the file has fonts or text settings that don't make sense: {why}"),
            FileError::BadReview(why) => write!(f, "the file has review marks that don't make sense: {why}"),
            FileError::BadHost(why) => write!(f, "the file names a host that can't be used: {why}"),
            FileError::BadHandover(why) => write!(f, "the file's handover details can't be used: {why}"),
            FileError::BadCanary(why) => write!(f, "the file's canary setting can't be used: {why}"),
            FileError::BadMirrors(why) => write!(f, "the file has mirrors that can't be used: {why}"),
            FileError::BadVideo(why) => write!(f, "the file has a video that can't be used: {why}"),
            FileError::BadForm(why) => write!(f, "the file has a form that can't be used: {why}"),
            FileError::BadBackend(why) => write!(f, "the file has a backend that can't be used: {why}"),
            FileError::BadStyle(why) => write!(f, "the file has stylesheet code that can't be kept: {why}"),
            FileError::BadMarkdown(why) => write!(f, "the file has Markdown that can't be kept: {why}"),
            FileError::BadMedia(why) => write!(f, "the file has audio or a video that can't be used: {why}"),
            FileError::BadParts(why) => write!(f, "the file has shared parts that can't be used: {why}"),
            FileError::BadCarousel(why) => write!(f, "the file has a carousel that can't be used: {why}"),
            FileError::WouldNotReopen(why) => write!(f, "the site wasn't saved, because the file couldn't be opened again: {why}"),
        }
    }
}

impl std::error::Error for FileError {}

fn json_error(e: serde_json::Error) -> FileError {
    FileError::Json(e.to_string())
}

/// An error with the path to the part of the file it is in ("site.pages[2].body[0].children[1]"), and serde's own words, which
/// carry the line and column. A missing field is named in the part that lacks it.
fn path_error(e: serde_path_to_error::Error<serde_json::Error>) -> FileError {
    let path = e.path().to_string();
    let inner = e.into_inner();
    let (line, column) = (inner.line(), inner.column());
    // serde_json ends its sentence with " at line N column M"; the position is said once, after the path.
    let text = inner.to_string();
    let words = text.rsplit_once(" at line ").map_or(text.as_str(), |(head, _)| head);
    if path == "." || path.is_empty() {
        FileError::Json(format!("{words} (line {line}, column {column})"))
    } else {
        FileError::Json(format!("{words}, in {path} (line {line}, column {column})"))
    }
}

/// Writes a site as pretty-printed `.webcraft` JSON.
pub fn to_json(site: &Site) -> Result<String, FileError> {
    crate::parts_ok(site).map_err(FileError::WouldNotReopen)?;
    let (version, mut site) = (file_version(site), site.clone());
    let file = SiteFile { format: FORMAT.to_owned(), version, parts: crate::part::fold(&mut site), site };
    let text = serde_json::to_string_pretty(&file).map_err(json_error)?;
    // JSON has no NaN or infinity: serde_json writes them as `null`, which then can't be read
    // back as a number. Reading the text back here refuses the save instead of writing a file
    // that would never open.
    from_json(&text).map_err(|e| FileError::WouldNotReopen(e.to_string()))?;
    Ok(text)
}

/// Reads a site from `.webcraft` JSON.
///
/// The header is checked before the site is read, so a file from a newer version is refused as
/// [`FileError::TooNew`] even when it has fields this release doesn't know.
pub fn from_json(text: &str) -> Result<Site, FileError> {
    from_json_up_to(text, VERSION)
}

/// Reads as [`from_json`] does, as a build whose newest version is `newest` would: a file of a later version is refused as
/// [`FileError::TooNew`]. For tests of what an older build does.
pub fn from_json_up_to(text: &str, newest: u32) -> Result<Site, FileError> {
    if text.len() > max_file_bytes() {
        return Err(FileError::TooLarge(text.len()));
    }
    let value: serde_json::Value = serde_json::from_str(text).map_err(json_error)?;
    if value.get("format").and_then(serde_json::Value::as_str) != Some(FORMAT) {
        return Err(FileError::BadFormat);
    }
    let version = value.get("version").and_then(serde_json::Value::as_u64).unwrap_or(0);
    if version > u64::from(newest) {
        return Err(FileError::TooNew(version));
    }
    // A kind this release doesn't know is said so, with the version the file is, before serde's own words for it.
    if let Some(why) = value.get("site").and_then(|site| crate::unknown_kind(site, version)) {
        return Err(FileError::BadBackend(why));
    }
    // A code syntax this release doesn't know, the same way: a sentence, not serde's list of variants.
    if let Some(why) = value.get("site").and_then(|site| crate::unknown_syntax(site, version)) {
        return Err(FileError::BadCode(why));
    }
    // Read again from the text, not the parsed value, so the error has a line and column as well as the path to the part.
    let mut file: SiteFile = serde_path_to_error::deserialize(&mut serde_json::Deserializer::from_str(text)).map_err(path_error)?;
    crate::part::unfold(&mut file.site, file.parts).map_err(FileError::BadParts)?;
    drawing_ok(&file.site).map_err(|e| FileError::BadDrawing(e.to_string()))?;
    tokens_ok(&file.site).map_err(|e| FileError::BadColours(e.to_string()))?;
    content_ok(&file.site).map_err(|e| FileError::BadContent(e.to_string()))?;
    code_ok(&file.site).map_err(|e| FileError::BadCode(e.to_string()))?;
    type_ok(&file.site).map_err(|e| FileError::BadType(e.to_string()))?;
    review_ok(&file.site).map_err(|e| FileError::BadReview(e.to_string()))?;
    site_host_ok(&file.site).map_err(|e| FileError::BadHost(e.to_string()))?;
    site_handover_ok(&file.site).map_err(|e| FileError::BadHandover(e.to_string()))?;
    site_canary_ok(&file.site).map_err(|e| FileError::BadCanary(e.to_string()))?;
    mirrors_ok(&file.site).map_err(|e| FileError::BadMirrors(e.to_string()))?;
    video_ok(&file.site).map_err(|e| FileError::BadVideo(e.to_string()))?;
    forms_ok(&file.site).map_err(|e| FileError::BadForm(e.to_string()))?;
    backend_ok(&file.site).map_err(|e| FileError::BadBackend(e.to_string()))?;
    style_island_ok(&file.site).map_err(FileError::BadStyle)?;
    crate::markdown_ok(&file.site).map_err(FileError::BadMarkdown)?;
    crate::media_ok(&file.site).map_err(|e| FileError::BadMedia(e.to_string()))?;
    crate::carousel_ok(&file.site).map_err(FileError::BadCarousel)?;
    Ok(file.site)
}
