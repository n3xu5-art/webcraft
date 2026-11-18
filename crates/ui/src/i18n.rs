//! Words people read.

/// Marks `english` as text a person sees and returns it unchanged. The English text is the key,
/// so a translation can later map it to another language in this one place. Every string the
/// editor shows goes through here; `tests/strings.rs` checks that no other literal in this crate
/// is one.
pub fn tr(english: &'static str) -> &'static str {
    english
}
