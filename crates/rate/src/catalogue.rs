//! The catalogue (`catalogue/<id>/` at the repository root, `docs/design.md` §15.3): one folder per entry
//! holding `entry.json` (what it is), `fragment.webcraft` (what Insert places), `script.json` (how it is
//! driven) and `rating.json` (what the run found, written by the run and nothing else).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use webcraft_model::{Element, Site};

use crate::script::Steps;

/// The most bytes read from any file of an entry.
pub const MAX_FILE_BYTES: u64 = 1024 * 1024;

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

/// An entry read from its folder.
#[derive(Clone, Debug)]
pub struct Loaded {
    pub dir: PathBuf,
    pub entry: Entry,
    /// What Insert places: the body of the fragment's one page.
    pub fragment: Vec<Element>,
    /// The `fragment.webcraft` text as written, for the record's hash.
    pub fragment_text: String,
    pub steps: Steps,
}

fn read(dir: &Path, name: &str) -> Result<String, EntryError> {
    let path = dir.join(name);
    let meta = std::fs::metadata(&path).map_err(|e| EntryError(format!("{}: {e}", path.display())))?;
    if meta.len() > MAX_FILE_BYTES {
        return Err(EntryError(format!("{}: over {MAX_FILE_BYTES} bytes", path.display())));
    }
    std::fs::read_to_string(&path).map_err(|e| EntryError(format!("{}: {e}", path.display())))
}

/// The fragment of a `fragment.webcraft`: a site file whose one page holds the elements.
pub fn read_fragment(text: &str) -> Result<Vec<Element>, EntryError> {
    let site: Site = webcraft_model::file::from_json(text).map_err(|e| EntryError(format!("fragment.webcraft: {e}")))?;
    match site.pages.as_slice() {
        [page] if !page.body.is_empty() => Ok(page.body.clone()),
        _ => Err(EntryError("fragment.webcraft: it holds one page, and the page has elements".to_owned())),
    }
}

/// Reads `catalogue/<id>/`; the folder's name is the entry's id.
pub fn load(dir: &Path) -> Result<Loaded, EntryError> {
    let entry = Entry::from_json(&read(dir, "entry.json")?)?;
    let folder = dir.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    if folder != entry.id {
        return Err(EntryError(format!("{}: the folder is named {folder:?} but the entry's id is {:?}", dir.display(), entry.id)));
    }
    let fragment_text = read(dir, "fragment.webcraft")?;
    let fragment = read_fragment(&fragment_text)?;
    let steps = Steps::from_json(&read(dir, "script.json")?).map_err(|e| EntryError(format!("{}: {e}", dir.display())))?;
    Ok(Loaded { dir: dir.to_owned(), entry, fragment, fragment_text, steps })
}

/// Every entry's folder under `root` (the catalogue), sorted by name. Only folders are listed.
pub fn folders(root: &Path) -> Result<Vec<PathBuf>, EntryError> {
    let mut out = Vec::new();
    let read = std::fs::read_dir(root).map_err(|e| EntryError(format!("{}: {e}", root.display())))?;
    for item in read.flatten() {
        if item.path().is_dir() {
            out.push(item.path());
        }
    }
    out.sort();
    Ok(out)
}

/// The repository's `catalogue/` folder.
pub fn catalogue_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../catalogue")
}

/// The catalogue id of the element entry for `tag`, `None` for a code island (rated `X` by definition,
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
        Tag::Button => "button",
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
        Tag::Island { .. } => return None,
    })
}
