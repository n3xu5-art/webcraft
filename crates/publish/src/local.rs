//! Reading one local file of a site's folder to publish with the site: the one reader for the window, the command line and
//! tests, so every caller has the same path rules as the Files area (WC-19).

use std::io::Read;
use std::path::Path;

use webcraft_export::FileFault;

use crate::relative_path_ok;
use crate::store::MAX_FILE_BYTES;

/// The bytes of `rel` (a relative path with `/`) inside the site's folder `dir`. Refused: a path with `..`, `.`, a backslash, a
/// leading `/` or an empty part ([`FileFault::Outside`]); a folder on the way, or the file itself, that is a link or isn't a plain
/// file ([`FileFault::NotPlain`]); a file over [`MAX_FILE_BYTES`] ([`FileFault::TooBig`]). Nothing is followed through a link.
pub fn read_site_file(dir: &Path, rel: &str) -> Result<Vec<u8>, FileFault> {
    if !relative_path_ok(rel) {
        return Err(FileFault::Outside);
    }
    let parts: Vec<&str> = rel.split('/').collect();
    let mut path = dir.to_owned();
    for (i, part) in parts.iter().enumerate() {
        path.push(part);
        let meta = std::fs::symlink_metadata(&path).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => FileFault::Missing,
            _ => FileFault::Unreadable(e.to_string()),
        })?;
        let last = i + 1 == parts.len();
        if (last && !meta.is_file()) || (!last && !meta.is_dir()) {
            return Err(FileFault::NotPlain);
        }
        if last && meta.len() > MAX_FILE_BYTES {
            return Err(FileFault::TooBig);
        }
    }
    let file = std::fs::File::open(&path).map_err(|e| FileFault::Unreadable(e.to_string()))?;
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES.saturating_add(1)).read_to_end(&mut bytes).map_err(|e| FileFault::Unreadable(e.to_string()))?;
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_FILE_BYTES {
        return Err(FileFault::TooBig);
    }
    Ok(bytes)
}
