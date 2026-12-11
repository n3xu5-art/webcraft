# Proposal for storytold/egui: an accessibility tree in eframe's web runner

Status: a draft for the fork's maintainers. It has not been posted.

## The gap

On the desktop, eframe publishes egui's accessibility tree through AccessKit (`eframe/accesskit` enables `egui-winit/accesskit`, which uses `accesskit_winit`). On the web it does not. A page built with eframe's `WebRunner` is one `<canvas>`; a screen reader finds a single unnamed element and nothing inside it: no menus, buttons, text fields or headings.

What the fork (`storytold/egui`, rev `6d518fc`) has today:

- `egui::Context` builds the tree every frame (`PlatformOutput::accesskit_update`) when AccessKit is enabled. The `accesskit` feature of `egui` is separate from the winit one.
- `crates/eframe/src/web/app_runner.rs` destructures `PlatformOutput` and ignores the field: `accesskit_update: _, // not currently implemented`.
- `eframe`'s `accesskit` feature is `egui-winit/accesskit` only. There is no `accesskit_web` (or any other web adapter) in the dependency tree, and no feature that adds one.
- `eframe`'s only web screen-reader support is the `web_screen_reader` feature: with `options.screen_reader = true` it speaks text through `SpeechSynthesis` (`web/screen_reader.rs`). That is a self-voicing aid. It isn't an accessibility tree: it doesn't work with the user's own screen reader, braille display, switch access or voice control.
- The text agent (`web/text_agent.rs`) is a hidden `<input>` that receives keyboard and IME input. It is not exposed as a labelled control.

## What would be needed

1. An AccessKit adapter for the web: either an upstream `accesskit_web` (AccessKit has no web platform adapter at the time of writing) or a small adapter inside eframe that mirrors each `accesskit::TreeUpdate` into a visually hidden DOM subtree beside the canvas.
2. In the mirror: roles and names mapped to ARIA (`button`, `textbox`, `menuitem`, `heading` with level, `checkbox` with `aria-checked`, `slider` with `aria-valuenow`, and so on), `aria-label` from the node label, a live region for announcements, and the focused node reflected as DOM focus so the screen reader follows it.
3. Actions back: a click, focus or text-input request from assistive technology on a mirrored element becomes the matching `accesskit::ActionRequest` for egui, as `accesskit_winit` does on the desktop.
4. `WebRunner` wiring: build the tree only when a screen reader is likely in use, or when `WebOptions` asks for it, because the tree costs time every frame; the text agent should take part (name, role and value of the focused text field).
5. A test that does not need a browser: feed a known `TreeUpdate` to the mirroring function and compare the generated element description. A browser test (`wasm-bindgen-test`) for the real DOM.

## What we did meanwhile

WebCraft's web build is labelled a preview. `apps/webcraft-web/index.html` shows, as real page text above the canvas, "The browser version of WebCraft is a preview and isn't yet usable with a screen reader. The desktop app is." with a link to the install instructions. We do not mirror the interface into the DOM ourselves: the work belongs in the runner, where every eframe web app benefits and where the tree and the DOM can't drift apart.

## Questions for the maintainers

- Is a web adapter wanted in this fork, or only upstream in emilk/egui (which tracks the same gap)?
- Should it be opt-in through a feature or a `WebOptions` flag, given the per-frame cost?
