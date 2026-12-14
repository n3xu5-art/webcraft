# Hand-off: move craft-libs from 62f7a7e to 7c069a8 (plan step 2)

Started 2026-12-14 by a cloud session. Not a PR yet: it doesn't build.

Done here: every craft-libs pin (root Cargo.toml and apps/webcraft-web) moved to
craft-libs main 7c069a8 (2026-12-13), the egui fork to 2bb73d8 and winit to 60d49be (what
craft-libs pins), feature renames (craft-quit `egui` -> `ui`; craft-window `egui` -> `ui` +
`appkit`), Cargo.lock regenerated. Needs Rust 1.99 locally (`cargo +1.99.1 check`).

Left: `cargo check` stops in webcraft-ui with 24 errors; apps/ behind it are unchecked.
- craft_ui is now a re-export of layered crates; the old closure-style `craft_ui::ComboBox`
  (selected_text/show_ui) is gone. The new `craft_ui::pickers::{Select, ComboBox}` are
  component-model widgets (Bind, Entry). 11 call sites: colours.rs, backend_inspector.rs,
  properties.rs, properties/form_fields.rs.
- craft_menu: `BarStyle`, `bar::leave_for_shortcut` gone; `MenuBarUi` takes `&Tracked<MenuBar>`,
  has no `gate`; its struct is non-exhaustive (app.rs ~1110-1165, commands.rs ~340-370).
- craft_keymap: `Bindable`, `egui::Dispatcher` gone; `Trigger::double` is now an associated fn
  (commands.rs, app.rs, tips.rs).
- craft-libs moved about 21,900 commits between the two revisions.

Open WebCraft PRs touching crates/ui at the time: #134, #135, #138, #140, #141.
