//! Words people read.

/// `name` followed by a full stop, unless it already ends with `.`, `!` or `?`: a name is whatever a person typed, and
/// "Chair Co." must not become "Chair Co..".
pub fn stop(name: &str) -> String {
    if name.ends_with(['.', '!', '?']) { name.to_owned() } else { format!("{name}.") }
}

/// Marks `english` as text a person sees and returns it unchanged. The English text is the key,
/// so a translation can later map it to another language in this one place. Every string the
/// editor shows goes through here; `tests/strings.rs` checks that no other literal in this crate
/// is one.
pub fn tr(english: &'static str) -> &'static str {
    english
}
