//! Hover texts for controls. Every control in the editor gets one: a plain sentence for what it does, and its
//! shortcut when its command has one. The shortcut is read from the command table (`commands::keymap`), never
//! written a second time.
//!
//! The fork of egui this crate builds against also makes the hover text the control's accessible description
//! (`Response::on_hover_text` calls `describe_for_accessibility`), so a screen reader hears what a pointer sees.
//! `tests/tooltips.rs` checks that every control in the sources has one.

use std::collections::HashMap;
use std::sync::Arc;

use craft_keymap::Keymap;
use egui::{Context, Id, Response};

fn table_id() -> Id {
    Id::unique("webcraft-shortcut-table")
}

/// Remembers each command's shortcut, in the current platform's form, so that any control can say it.
pub fn publish_shortcuts(ctx: &Context, keymap: &Keymap) {
    let platform = keymap.platform();
    let table: HashMap<String, String> = keymap
        .catalog()
        .iter()
        .filter_map(|bindable| {
            let binding = keymap.bindings(&bindable.command).into_iter().find(|b| !b.trigger.is_double())?;
            Some((bindable.command.id.clone(), binding.trigger.chord.display(platform)))
        })
        .collect();
    ctx.data_mut(|data| data.insert_temp(table_id(), Arc::new(table)));
}

/// The shortcut of the command `id`, if it has one.
pub(crate) fn shortcut(ctx: &Context, id: &str) -> Option<String> {
    ctx.data(|data| data.get_temp::<Arc<HashMap<String, String>>>(table_id())).and_then(|table| table.get(id).cloned())
}

/// `text`, with the shortcut of the command `id` after it when there is one.
pub fn with_shortcut(ctx: &Context, text: &str, id: &str) -> String {
    match shortcut(ctx, id) {
        Some(keys) => format!("{text} ({keys})"),
        None => text.to_owned(),
    }
}

/// A hover text for a control.
pub trait Tip: Sized {
    /// Says what the control does. Pass the sentence through `tr`.
    fn tip(self, text: &'static str) -> Self;
    /// Says what the control does and the shortcut of the command `command`, read from the command table.
    fn tip_command(self, text: &'static str, command: &str) -> Self;
}

impl Tip for Response {
    fn tip(self, text: &'static str) -> Self {
        // `on_hover_text` also sets the accessible description. A disabled control shows its text through the
        // other call, so the person can learn why it is not available.
        self.on_hover_text(text).on_disabled_hover_text(text)
    }

    fn tip_command(self, text: &'static str, command: &str) -> Self {
        let full = with_shortcut(&self.ctx, text, command);
        self.on_hover_text(full.clone()).on_disabled_hover_text(full)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use craft_keymap::Platform;

    #[test]
    fn a_hover_text_gets_the_shortcut_from_the_command_table() {
        let ctx = Context::default();
        // Before the table is published there is no shortcut to add.
        assert_eq!(with_shortcut(&ctx, "Saves the site.", crate::commands::FILE_SAVE), "Saves the site.");
        publish_shortcuts(&ctx, &crate::commands::keymap(Platform::Linux));
        assert_eq!(with_shortcut(&ctx, "Saves the site.", crate::commands::FILE_SAVE), "Saves the site. (Ctrl+S)");
        // A command with no shortcut, and one that does not exist, add nothing.
        assert_eq!(with_shortcut(&ctx, "Opens Preferences.", crate::commands::EDIT_PREFERENCES), "Opens Preferences.");
        assert_eq!(with_shortcut(&ctx, "Does it.", "no.such.command"), "Does it.");
    }

    #[test]
    fn the_empty_state_lines_get_the_key_of_the_platform() {
        use crate::commands::{BACKEND_ADD, FILE_EXPORT, INSERT_SEARCH};
        for (platform, insert, export) in [(Platform::Linux, "Ctrl+I", "Ctrl+E"), (Platform::Mac, "\u{2318}I", "\u{2318}E")] {
            let ctx = Context::default();
            publish_shortcuts(&ctx, &crate::commands::keymap(platform));
            assert_eq!(with_shortcut(&ctx, "Add.", INSERT_SEARCH), format!("Add. ({insert})"), "{platform:?}");
            assert_eq!(with_shortcut(&ctx, "Write.", FILE_EXPORT), format!("Write. ({export})"), "{platform:?}");
            assert_eq!(with_shortcut(&ctx, "Pick.", BACKEND_ADD), "Pick. (Insert)", "{platform:?}");
        }
    }
}
