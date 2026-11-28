//! Reading notes back from a host: each snapshot, with the files it was waiting for put inside it, so WebCraft's reader
//! (`webcraft_edit::notes::read_snapshot`) sees one kind of snapshot whatever host it came from.

use base64::Engine as _;
use serde_json::Value;

use crate::{Host, NoteFile, PublishError};

/// The most bytes of files put inside one snapshot (the reader refuses a snapshot over 40 MB).
const MAX_INLINED: usize = 24 * 1024 * 1024;

/// The snapshots the host holds after `since`, and sentences for what couldn't be fetched.
pub fn fetch(host: &mut dyn Host, since: Option<&str>) -> Result<(Vec<NoteFile>, Vec<String>), PublishError> {
    if !host.capabilities().notes {
        return Err(PublishError::new("This host doesn't keep notes."));
    }
    let mut said = Vec::new();
    let mut out = Vec::new();
    for file in host.notes(since)? {
        match inline_files(host, &file.json, &mut said) {
            Some(json) => out.push(NoteFile { id: file.id, json }),
            None => said.push(format!("{} isn't a snapshot of notes and was skipped.", file.id)),
        }
    }
    Ok((out, said))
}

/// Replaces each `key` of an upload with the file's bytes as a data URL. A file that can't be fetched, or won't fit, keeps its
/// key (the reader lists it as waiting for the host) and is said.
fn inline_files(host: &mut dyn Host, json: &str, said: &mut Vec<String>) -> Option<String> {
    let mut value: Value = serde_json::from_str(json).ok()?;
    let uploads = value.get_mut("uploads")?.as_array_mut()?;
    let mut budget = MAX_INLINED;
    for upload in uploads.iter_mut() {
        let Some(object) = upload.as_object_mut() else { continue };
        let Some(key) = object.get("key").and_then(Value::as_str).map(str::to_owned) else { continue };
        let name = object.get("name").and_then(Value::as_str).unwrap_or("a file").to_owned();
        match host.upload(&key) {
            Ok(bytes) if bytes.len() <= budget => {
                budget -= bytes.len();
                let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
                object.remove("key");
                object.insert("data".to_owned(), Value::String(format!("data:application/octet-stream;base64,{encoded}")));
            }
            Ok(_) => said.push(format!("{name} is too large to read with the other files; it stays on the host.")),
            Err(e) => said.push(format!("{name} couldn't be fetched: {e}")),
        }
    }
    serde_json::to_string(&value).ok()
}
