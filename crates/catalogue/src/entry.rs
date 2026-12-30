//! `entry.json`: what a catalogue entry is (`docs/design.md` §15.3). Moved here from `webcraft-rate` so the editor, the CLI
//! and the agent tools can read the entries without the rating run's browser code.

use serde::{Deserialize, Serialize};
use webcraft_model::{Element, Site};

/// What an entry is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// One of WebCraft's own tags, as export writes it.
    Element,
    /// A standard composition of elements that Insert places.
    Widget,
    /// Something that brings another party's code or requests.
    ThirdParty,
}

/// Another origin an entry's page contacts, and what it receives.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Origin {
    pub host: String,
    pub receives: String,
}

/// Something an entry keeps on the reader's device: a key of `localStorage` or `sessionStorage`, and the
/// values it may hold (a preference, never anything that tells one reader from another).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Store {
    pub key: String,
    pub values: Vec<String>,
}

/// What a part that holds a secret protects (WC-36, `docs/design.md` §48.4), which no rating says: a sentence for what it does, one for what it
/// doesn't, and what stands behind them. Words and never a grade.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Protection {
    pub protects: String,
    pub does_not_protect: String,
    pub evidence: Evidence,
}

/// What stands behind a [`Protection`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Evidence {
    /// The tests, run at every change, by their path in WebCraft's repository.
    pub tests: Vec<String>,
    /// The day someone who hadn't written the code last read it.
    pub reviewed: String,
}

/// `entry.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Entry {
    pub id: String,
    pub kind: Kind,
    /// What Insert calls it.
    pub name: String,
    /// The WAI-ARIA pattern or role it follows, when it follows one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<String>,
    /// Third-party features: who provides it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    /// Every other origin it contacts. An element has none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub origins: Vec<Origin>,
    /// What it stores on the reader's device. An element stores nothing of its own; the mode switch stores
    /// the reader's choice.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stores: Vec<Store>,
    /// What a host's CSP must allow for it (third-party features).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub csp: Vec<String>,
    /// Where the provider's terms are (third-party features).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terms: Option<String>,
    /// A part that `serve` draws: what it protects. A test asks for it of every one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protection: Option<Protection>,
}

/// Why an entry can't be used. Holds the sentence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntryError(pub String);

impl std::fmt::Display for EntryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for EntryError {}

/// Whether `id` is 1–64 of `a-z`, `0-9` and `-`, as a folder name (no leading or trailing hyphen).
pub fn id_ok(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !id.starts_with('-')
        && !id.ends_with('-')
}

impl Entry {
    /// Reads the text of an `entry.json`.
    pub fn from_json(text: &str) -> Result<Entry, EntryError> {
        let entry: Entry = serde_json::from_str(text).map_err(|e| EntryError(format!("entry.json: {e}")))?;
        if !id_ok(&entry.id) {
            return Err(EntryError(format!("entry id {:?}: an id is 1 to 64 of a-z, 0-9 and -", entry.id)));
        }
        if entry.name.trim().is_empty() {
            return Err(EntryError(format!("entry {}: it needs a name", entry.id)));
        }
        Ok(entry)
    }
}

/// The fragment of a `fragment.webcraft`: a site file whose first page holds the elements. A fragment that shows data (#206f2) also
/// holds the sample collection and its item page, so that the file opens; the rating run adds its own sample to the fixture.
pub fn read_fragment(text: &str) -> Result<Vec<Element>, EntryError> {
    let site: Site = webcraft_model::file::from_json(text).map_err(|e| EntryError(format!("fragment.webcraft: {e}")))?;
    match site.pages.as_slice() {
        [page, rest @ ..] if !page.body.is_empty() && rest.iter().all(|p| p.item.is_some()) => Ok(page.body.clone()),
        _ => Err(EntryError("fragment.webcraft: its first page has elements, and any other page is an item page".to_owned())),
    }
}

/// The catalogue id of the entry for `tag` (an element entry; for a video, its third-party entry), `None` for a code island (rated `X` by definition,
/// `docs/design.md` §15.4). The match has no wildcard: a new tag fails to compile here until it has an entry.
pub fn element_id(tag: &webcraft_model::Tag) -> Option<&'static str> {
    use webcraft_model::Tag;
    Some(match tag {
        Tag::Header => "header",
        Tag::Nav => "nav",
        Tag::Main => "main",
        Tag::Section => "section",
        Tag::Article => "article",
        Tag::Aside => "aside",
        Tag::Footer => "footer",
        Tag::Div => "div",
        Tag::Heading(_) => "heading",
        Tag::P => "paragraph",
        Tag::Ul => "unordered-list",
        Tag::Ol => "ordered-list",
        Tag::Li => "list-item",
        Tag::A { .. } => "link",
        // A sign-out button is a button (its own form is the export's), so it is rated as the button entry is.
        Tag::Button | Tag::SignOut => "button",
        Tag::ModeSwitch { .. } => "mode-switch",
        Tag::Img { .. } => "image",
        Tag::Figure => "figure",
        Tag::Figcaption => "figcaption",
        Tag::Blockquote => "blockquote",
        Tag::Table => "table",
        Tag::Caption => "caption",
        Tag::Thead => "thead",
        Tag::Tbody => "tbody",
        Tag::Tr => "tr",
        Tag::Th { .. } => "th",
        Tag::Td => "td",
        Tag::Details => "details",
        Tag::Summary => "summary",
        Tag::Form { .. } => "form",
        Tag::Label { .. } => "label",
        Tag::Input { .. } => "input",
        Tag::Textarea { .. } => "textarea",
        Tag::Select { .. } => "select",
        Tag::SelectOption { .. } => "option",
        Tag::Submit => "submit",
        // A video is a third-party feature: its entry says what it sends and to whom, and its rating is of the entry
        // (§15.6), so a video rates as the entry of the way it loads.
        Tag::Video { load: webcraft_model::VideoLoad::Player, .. } => "youtube-player",
        Tag::Video { load: webcraft_model::VideoLoad::PosterFirst, .. } => "youtube-poster-first",
        // A repeat is a container drawn once for each row, so it is rated as the `div` it is written as; a hole is a run of text, so
        // it is rated as a paragraph's text. Neither has an entry of its own yet (WC-28c may give them one).
        Tag::Repeat { .. } => "div",
        Tag::Hole { .. } | Tag::Total { .. } => "paragraph",
        // Markdown is written as a `div` of headings, paragraphs, lists, quotes, code and tables (§34.2), each an element whose entry
        // rates as the `div`'s does, with no script and nothing from elsewhere; so it rates as the `div`. An entry of its own, with
        // a record from `cargo xtask rate`, is a later slice's.
        Tag::Markdown { .. } => "div",
        // The site's own audio or video (§35.2): the browser's player, rated in a real browser with a file to play (#196f).
        Tag::Media { kind: webcraft_model::MediaKind::Audio, .. } => "audio",
        Tag::Media { kind: webcraft_model::MediaKind::Video, .. } => "video-file",
        // A carousel and the script of the site's own it writes (`carousel.js`, §36.3), rated in a real browser (#206d).
        Tag::Carousel => "carousel",
        // A month grid, rated on a page filled as `serve` fills it, beside the list of the same events by month (#206f2).
        Tag::MonthGrid { .. } => "events-calendar",
        // Each part that serve draws is an entry that Insert offers (WC-36), of the same name.
        Tag::Served { part } => part.id(),
        Tag::Island { .. } => return None,
    })
}
