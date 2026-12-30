//! The catalogue (`catalogue/<id>/` at the repository root, `docs/design.md` §15.3): one folder per entry
//! holding `entry.json` (what it is), `fragment.webcraft` (what Insert places), `script.json` (how it is
//! driven) and `rating.json` (what the run found, written by the run and nothing else).

use std::path::{Path, PathBuf};

use webcraft_model::Element;

use crate::script::Steps;

/// The most bytes read from any file of an entry.
pub const MAX_FILE_BYTES: u64 = 1024 * 1024;

pub use webcraft_catalogue::{Entry, EntryError, Evidence, Kind, Origin, Protection, Store, element_id, id_ok, read_fragment};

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
