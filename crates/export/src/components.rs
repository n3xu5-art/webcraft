//! The component files of a site (WC-27a, `docs/design.md` §23): each `Component` node names a file, `components/<name>.wasm`, in the
//! site's folder, and pins its bytes with a SHA-256. Export reads each one (through a reader the caller gives, as [`crate::check_files`]
//! does for pictures and fonts, so the bytes that are carried never come from a path WebCraft didn't vet), refuses one that is missing,
//! over [`MAX_COMPONENT_BYTES`] or not the bytes the site says, and carries the files beside the backend's own, with the interface they
//! implement ([`WIT`]) in `wit/webcraft-node.wit`.
//!
//! Nothing here runs a component, and nothing reads a path itself except [`read_plain`], which refuses a link, a folder or a path that
//! leaves the site's folder.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use sha2::{Digest, Sha256};
use webcraft_model::{MAX_COMPONENT_BYTES, NodeKind, Site};

use crate::{ExportError, FileFault};

/// The interface a component implements, `package webcraft:node@0.1.0`: the file `wit/webcraft-node.wit` of this repository, which every
/// export that has a component carries too.
pub const WIT: &str = include_str!("../../../wit/webcraft-node.wit");
/// Where [`WIT`] is written, beside the backend's other files.
pub const WIT_PATH: &str = "wit/webcraft-node.wit";

/// One component node: where it is, the file it names and the hash it pins.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComponentRef {
    pub flow: String,
    pub node: String,
    pub file: String,
    pub sha256: String,
}

/// A component file that was read and found to be what the site says: its path in the folder and in the export
/// (`components/<name>.wasm`), and its bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComponentFile {
    pub path: String,
    pub bytes: Vec<u8>,
}

/// Every component node of the site, flow by flow, node by node.
pub fn component_refs(site: &Site) -> Vec<ComponentRef> {
    let mut out = Vec::new();
    for flow in &site.backend.flows {
        for node in &flow.nodes {
            if let NodeKind::Component { file, sha256, .. } = &node.kind {
                out.push(ComponentRef { flow: flow.id.clone(), node: node.id.clone(), file: file.clone(), sha256: sha256.clone() });
            }
        }
    }
    out
}

/// Whether the site has a component node.
pub fn has_components(site: &Site) -> bool {
    site.backend.flows.iter().any(|f| f.nodes.iter().any(|n| matches!(n.kind, NodeKind::Component { .. })))
}

/// The SHA-256 of `bytes`, in lower case hexadecimal.
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex(Sha256::digest(bytes).as_slice())
}

/// `bytes` in lower case hexadecimal (also what `into` writes a streamed hash with).
pub(crate) fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        // Writing to a `String` cannot fail.
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn refuse(r: &ComponentRef, why: impl std::fmt::Display) -> ExportError {
    ExportError::Component(format!("the component file {} of the node {:?} in the flow {:?} {why}", r.file, r.node, r.flow))
}

/// Reads every component file the site names with `read` (a path inside the site's folder, as it is written in the node) and returns
/// them, each once, in path order. Refused, with a sentence that says which: a file that is missing, a path that leaves the folder or isn't
/// a plain file, a file over [`MAX_COMPONENT_BYTES`], or one whose SHA-256 isn't the one its node pins. A site with no component reads
/// nothing.
pub fn read_components<T: AsRef<[u8]>>(site: &Site, mut read: impl FnMut(&str) -> Result<T, FileFault>) -> Result<Vec<ComponentFile>, ExportError> {
    let mut found: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for r in component_refs(site) {
        if !found.contains_key(&r.file) {
            // The model already judged the name (`components/<name>.wasm`), so there is no `..` here; a reader is told only that.
            webcraft_model::component_name(&r.file).map_err(ExportError::Component)?;
            let bytes = match read(&r.file) {
                Ok(bytes) => bytes.as_ref().to_vec(),
                Err(FileFault::Missing) => return Err(refuse(&r, "isn't in the site's folder; add it there, or change the node")),
                Err(FileFault::Outside) => return Err(refuse(&r, "is outside the site's folder")),
                Err(FileFault::NotPlain) => return Err(refuse(&r, "isn't a plain file (a link or a folder, which WebCraft doesn't follow)")),
                Err(FileFault::TooBig) => {
                    return Err(refuse(&r, format!("is over {} MiB, the most a component may be", MAX_COMPONENT_BYTES / 1024 / 1024)));
                }
                Err(FileFault::Unreadable(why)) => return Err(refuse(&r, format!("can't be read: {why}"))),
            };
            if u64::try_from(bytes.len()).map_or(true, |n| n > MAX_COMPONENT_BYTES) {
                return Err(refuse(&r, format!("is over {} MiB, the most a component may be", MAX_COMPONENT_BYTES / 1024 / 1024)));
            }
            found.insert(r.file.clone(), bytes);
        }
        let got = found.get(&r.file).map(|b| sha256_hex(b)).unwrap_or_default();
        if got != r.sha256 {
            return Err(refuse(
                &r,
                format!(
                    "has the SHA-256 {got}, and the site says {}; a file that changed doesn't run until the designer accepts the new hash",
                    r.sha256
                ),
            ));
        }
    }
    Ok(found.into_iter().map(|(path, bytes)| ComponentFile { path, bytes }).collect())
}

/// Reads `relative`, a plain relative path of parts, in the folder `root`, no more than `limit` bytes: a plain file with no link on the way,
/// else the [`FileFault`] that says why not. The one reader of the site's folder, for the files a page names and for components.
#[cfg(not(target_arch = "wasm32"))]
pub fn read_plain(root: &std::path::Path, relative: &str, limit: u64) -> Result<Vec<u8>, FileFault> {
    use std::io::Read as _;

    let (file, _) = open_plain(root, relative, limit)?;
    let mut bytes = Vec::new();
    file.take(limit.saturating_add(1)).read_to_end(&mut bytes).map_err(|_| FileFault::Unreadable("the file couldn't be read".to_owned()))?;
    if u64::try_from(bytes.len()).map_or(true, |n| n > limit) {
        return Err(FileFault::TooBig);
    }
    Ok(bytes)
}

/// Opens `relative` in the folder `root` as [`read_plain`] reads it, and gives the open file and its length, for a reader that takes it a
/// part at a time (`webcraft-cli serve` sends audio and video this way, `docs/design.md` §35.2). No part of the path is a link when it is
/// looked at, the file itself is opened without following one, and what was opened is a plain file of at most `limit` bytes.
#[cfg(not(target_arch = "wasm32"))]
pub fn open_plain(root: &std::path::Path, relative: &str, limit: u64) -> Result<(std::fs::File, u64), FileFault> {
    if !crate::assets::plain_relative(relative) {
        return Err(FileFault::Outside);
    }
    let mut path = root.to_path_buf();
    let parts: Vec<&str> = relative.split('/').collect();
    for (i, part) in parts.iter().enumerate() {
        path.push(part);
        let meta = std::fs::symlink_metadata(&path).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => FileFault::Missing,
            _ => FileFault::Unreadable("the file couldn't be read".to_owned()),
        })?;
        let last = i + 1 == parts.len();
        if meta.file_type().is_symlink() || (last && !meta.is_file()) || (!last && !meta.is_dir()) {
            return Err(FileFault::NotPlain);
        }
        if last && meta.len() > limit {
            return Err(FileFault::TooBig);
        }
    }
    let file = open_no_link(&path).map_err(|e| match e.raw_os_error() {
        #[cfg(unix)]
        Some(libc::ELOOP) => FileFault::NotPlain,
        _ if e.kind() == std::io::ErrorKind::NotFound => FileFault::Missing,
        _ => FileFault::Unreadable("the file couldn't be read".to_owned()),
    })?;
    // What was opened, not what was looked at: a file swapped for a folder or a FIFO in between is refused here.
    let meta = file.metadata().map_err(|_| FileFault::Unreadable("the file couldn't be read".to_owned()))?;
    if !meta.is_file() {
        return Err(FileFault::NotPlain);
    }
    if meta.len() > limit {
        return Err(FileFault::TooBig);
    }
    Ok((file, meta.len()))
}

#[cfg(unix)]
fn open_no_link(path: &std::path::Path) -> std::io::Result<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt as _;
    std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK).open(path)
}

#[cfg(all(not(unix), not(target_arch = "wasm32")))]
fn open_no_link(path: &std::path::Path) -> std::io::Result<std::fs::File> {
    std::fs::File::open(path)
}

/// Writes the component files into the backend's folder of an export: `written` is what the export wrote (its backend files say where the
/// folder is), `out_dir` the folder it was written into. Returns the paths written, relative to `out_dir`. Nothing is written for a site
/// with no component.
#[cfg(not(target_arch = "wasm32"))]
pub fn write_component_files(
    out_dir: &std::path::Path,
    written: &[crate::OutFile],
    components: &[ComponentFile],
) -> Result<Vec<String>, crate::WriteError> {
    if components.is_empty() {
        return Ok(Vec::new());
    }
    // The backend's files are written beside the stylesheet; `openapi.json` is always among them, and says which folder that is.
    let base = written
        .iter()
        .find_map(|f| f.path.strip_suffix(crate::backend::OPENAPI).filter(|dir| dir.is_empty() || dir.ends_with('/')).map(str::to_owned))
        .unwrap_or_default();
    let mut paths = Vec::with_capacity(components.len());
    for c in components {
        let relative = format!("{base}{}", c.path);
        let target = out_dir.join(&relative);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(crate::WriteError::Io)?;
        }
        std::fs::write(&target, &c.bytes).map_err(crate::WriteError::Io)?;
        paths.push(relative);
    }
    Ok(paths)
}
