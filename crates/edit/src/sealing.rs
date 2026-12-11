//! What an agent may not undo (WC-35a, `docs/design.md` §27.3): sealing. An agent may add a `Seal` node or a `Sealed` field; taking any away, sending
//! the value round it or changing whose keys open it is the designer's ([`webcraft_model::unsealing`] has the rule). It is judged over everything an
//! agent asks for at once, so it can still rebuild a flow.

use webcraft_model::{Site, unsealing};

use crate::EditError;

/// Refuses what an agent did to `before` if `after` is sealed less.
pub fn agent_keeps_sealing(before: &Site, after: &Site) -> Result<(), EditError> {
    match unsealing(before, after) {
        Some(what) => Err(EditError::Protected(format!("{what}; only the designer can do that, in WebCraft's window."))),
        None => Ok(()),
    }
}
