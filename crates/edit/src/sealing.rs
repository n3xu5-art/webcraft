//! What an agent may not undo (WC-35a, `docs/design.md` §27.3): sealing. An agent may add a `Seal` node or a `Sealed` field; taking one
//! away, or wiring less into one, is the designer's. It is judged over everything an agent asks for at once, so it can still rebuild a flow.

use webcraft_model::{Site, sealing_count};

use crate::EditError;

/// Refuses what an agent did to `before` if less is sealed in `after`.
pub fn agent_keeps_sealing(before: &Site, after: &Site) -> Result<(), EditError> {
    if sealing_count(after) < sealing_count(before) {
        return Err(EditError::Protected(
            "this would leave less of the site sealed (a seal node, what is wired into it, or a sealed field); only the designer can do that, in WebCraft's window.".to_owned(),
        ));
    }
    Ok(())
}
