//! The two plain-text fields a designer adds when handing a site over (`docs/design.md` §14.6): who the client
//! should ask, and the designer's own words to the client. Both are optional, are left out of the file when empty,
//! and are never written by an agent (the commands that set them carry the designer's flag).

use std::fmt;

use crate::Site;

/// The longest `Site::designer`, in characters.
pub const MAX_DESIGNER_CHARS: usize = 300;
/// The longest `Site::handover_note`, in characters.
pub const MAX_HANDOVER_NOTE_CHARS: usize = 4000;

/// Why a designer line or a handover note can't be used; holds the sentence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandoverError(pub String);

impl fmt::Display for HandoverError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for HandoverError {}

/// `who` when it can be written as "who to ask": not blank, one line, at most [`MAX_DESIGNER_CHARS`] characters, no
/// control characters.
pub fn designer_ok(who: &str) -> Result<(), HandoverError> {
    if who.trim().is_empty() {
        return Err(HandoverError("who to ask can't be blank; leave it out instead".to_owned()));
    }
    if who.chars().count() > MAX_DESIGNER_CHARS {
        return Err(HandoverError(format!("who to ask can be at most {MAX_DESIGNER_CHARS} characters")));
    }
    if who.chars().any(char::is_control) {
        return Err(HandoverError("who to ask is one line of plain text, with no control characters".to_owned()));
    }
    Ok(())
}

/// `note` when it is the designer's plain words: not blank, at most [`MAX_HANDOVER_NOTE_CHARS`] characters, and no
/// control characters except line breaks (\n, \r\n) and tabs.
pub fn handover_note_ok(note: &str) -> Result<(), HandoverError> {
    if note.trim().is_empty() {
        return Err(HandoverError("the note to the client can't be blank; leave it out instead".to_owned()));
    }
    if note.chars().count() > MAX_HANDOVER_NOTE_CHARS {
        return Err(HandoverError(format!("the note to the client can be at most {MAX_HANDOVER_NOTE_CHARS} characters")));
    }
    if note.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t')) {
        return Err(HandoverError("the note to the client is plain text, with no control characters".to_owned()));
    }
    Ok(())
}

/// Checks the site's designer line and note, when it has them. `file` applies this to every site it reads or writes
/// and `edit` to every command.
pub fn site_handover_ok(site: &Site) -> Result<(), HandoverError> {
    if let Some(who) = &site.designer {
        designer_ok(who)?;
    }
    if let Some(note) = &site.handover_note {
        handover_note_ok(note)?;
    }
    Ok(())
}
