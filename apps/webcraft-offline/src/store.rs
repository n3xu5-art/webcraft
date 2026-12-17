//! Where secret keys are kept on the offline machine: a folder of its own (`docs/design.md` §28.3, §28.4), never in the parcel, and the spare on
//! a second medium. A key file is the key's secret part, armoured and protected by its passphrase, named for its list and fingerprint, and never
//! written over.

use std::io::Write as _;
use std::path::{Component, Path, PathBuf};

use webcraft_offline::Made;

/// The most bytes of a key file read.
const MAX_KEY_FILE: u64 = 1024 * 1024;

/// The name a key is kept under.
pub fn key_file(list: &str, fingerprint: &str) -> String {
    format!("{list}.{fingerprint}.secret.asc")
}

/// Saves `made`'s secret part into `folder`, made if it isn't there (readable by its owner only, where the system has owners). A file of that
/// name is never written over. Gives the file's path.
pub fn save(folder: &Path, list: &str, made: &Made) -> Result<PathBuf, String> {
    make_folder(folder)?;
    let path = folder.join(key_file(list, &made.fingerprint));
    let mut file = create_new(&path).map_err(|e| match e.kind() {
        std::io::ErrorKind::AlreadyExists => format!("{} is already there, and is never written over.", path.display()),
        _ => format!("The key couldn't be saved in {}: {e}.", folder.display()),
    })?;
    file.write_all(made.secret.as_bytes())
        .and_then(|()| file.sync_all())
        .map_err(|e| format!("The key couldn't be saved in {}: {e}.", folder.display()))?;
    Ok(path)
}

#[cfg(unix)]
fn create_new(path: &Path) -> std::io::Result<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt as _;
    std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(path)
}

#[cfg(not(unix))]
fn create_new(path: &Path) -> std::io::Result<std::fs::File> {
    std::fs::OpenOptions::new().write(true).create_new(true).open(path)
}

fn make_folder(folder: &Path) -> Result<(), String> {
    #[cfg(unix)]
    let made = {
        use std::os::unix::fs::DirBuilderExt as _;
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(folder)
    };
    #[cfg(not(unix))]
    let made = std::fs::create_dir_all(folder);
    made.map_err(|e| format!("The folder {} couldn't be made: {e}.", folder.display()))?;
    match std::fs::symlink_metadata(folder) {
        Ok(m) if m.is_dir() => Ok(()),
        _ => Err(format!("{} isn't a folder of its own (a link is never followed).", folder.display())),
    }
}

/// The file in `folder` that holds the key `fingerprint`, kept for any list.
pub fn find(folder: &Path, fingerprint: &str) -> Option<PathBuf> {
    let end = format!(".{}.secret.asc", fingerprint.to_ascii_uppercase());
    std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .take(4096)
        .find(|e| {
            e.file_name().to_string_lossy().to_ascii_uppercase().ends_with(&end.to_ascii_uppercase()) && e.file_type().is_ok_and(|t| t.is_file())
        })
        .map(|e| e.path())
}

/// The key files in `folder` kept for `list`, in order: the key in use and the spare, when both are there.
pub fn for_list(folder: &Path, list: &str) -> Vec<PathBuf> {
    let start = format!("{list}.");
    let mut found: Vec<PathBuf> = std::fs::read_dir(folder)
        .map(|d| {
            d.flatten()
                .take(4096)
                .filter(|e| {
                    let name = e.file_name().to_string_lossy().into_owned();
                    name.starts_with(&start) && name.ends_with(".secret.asc") && e.file_type().is_ok_and(|t| t.is_file())
                })
                .map(|e| e.path())
                .collect()
        })
        .unwrap_or_default();
    found.sort();
    found.truncate(16);
    found
}

/// Reads a key file: a plain file, not a link, of at most 1 MiB, as text.
pub fn read(path: &Path) -> Result<String, String> {
    let bytes = webcraft_parcel::read_file(path, MAX_KEY_FILE)
        .map_err(|e| format!("The file {e}."))?
        .ok_or_else(|| format!("There's no file at {}.", path.display()))?;
    String::from_utf8(bytes).map_err(|_| "That file isn't an armoured key: it isn't text.".to_owned())
}

/// `path` made absolute and without links, as far as it exists: the part that doesn't exist yet is added back as written. `None` when that part
/// climbs with `..`.
pub fn resolve(path: &Path) -> Option<PathBuf> {
    let mut existing = path.to_path_buf();
    let mut rest = Vec::new();
    loop {
        if let Ok(real) = existing.canonicalize() {
            let mut out = real;
            for part in rest.iter().rev() {
                out.push(part);
            }
            return Some(out);
        }
        let name = existing.file_name()?.to_owned();
        if existing.components().next_back().is_some_and(|c| !matches!(c, Component::Normal(_))) {
            return None;
        }
        rest.push(name);
        existing = existing.parent()?.to_path_buf();
        if existing.as_os_str().is_empty() {
            existing = PathBuf::from(".");
        }
    }
}

/// Whether `folder` is the parcel or inside it: a secret key is never written there.
pub fn inside(folder: &Path, parcel: &Path) -> bool {
    match (resolve(folder), resolve(parcel)) {
        (Some(folder), Some(parcel)) => folder.starts_with(parcel),
        _ => true,
    }
}

/// The nearest folder of `path` that exists.
fn existing(path: &Path) -> Option<PathBuf> {
    path.ancestors().find(|p| !p.as_os_str().is_empty() && p.exists()).map(Path::to_path_buf)
}

/// Whether `a` and `b` (or the nearest folders of them that exist) are on one disk. `false` where the system doesn't say.
pub fn same_disk(a: &Path, b: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        let dev = |p: &Path| existing(p).and_then(|p| std::fs::metadata(p).ok()).map(|m| m.dev());
        matches!((dev(a), dev(b)), (Some(a), Some(b)) if a == b)
    }
    #[cfg(not(unix))]
    {
        let _ = (a, b, existing(a));
        false
    }
}

/// Folders that look like parcels (`*.parcel`) on the removable media mounted under `roots` (such as `/media/<user>`), one and two levels down.
pub fn parcels_on(roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for volume in volumes(roots) {
        for entry in read_dirs(&volume) {
            if is_parcel(&entry) {
                found.push(entry);
            } else if entry.is_dir() {
                found.extend(read_dirs(&entry).into_iter().filter(|e| is_parcel(e)));
            }
        }
    }
    found.sort();
    found.truncate(16);
    found
}

/// The volumes mounted under `roots`.
pub fn volumes(roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = roots.iter().flat_map(|r| read_dirs(r)).filter(|p| p.is_dir()).collect();
    found.sort();
    found.truncate(16);
    found
}

fn read_dirs(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .map(|d| d.flatten().take(256).filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()).collect())
        .unwrap_or_default()
}

fn is_parcel(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "parcel") && path.join("parcel.json").is_file()
}
