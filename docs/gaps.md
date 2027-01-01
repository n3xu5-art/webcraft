# WebCraft: the work, in order

Each item is a brief that a contributor (or a coding agent) can finish in one sitting without
asking. Take the first one not marked done or waiting. **Who** says what it needs: *any* is
mechanical work from the brief; *design* needs someone who decides how something should behave
and writes the brief for the rest first.

Done briefs stay here, marked with their commit, until the list is tidied. Every brief ends with
`cargo xtask ci` passing. Don't add crates unless the brief names them; if
you need one, stop and say so. Don't edit `docs/design.md`'s decided lines; if a brief can't be
done without changing one, stop and say why.

---

### WC-01: the page check (warnings a designer sees) · any · **done** (`4e3826b`)

**May change:** `crates/export` only (new file `src/check.rs`, `pub mod check;` and a re-export in
`src/lib.rs`, new test file `tests/check.rs`). Don't change what `export` writes.

**Read first:** `crates/model/src/lib.rs` (`Site`, `Page`, `Element`, `Tag`), and `ExportError` in
`crates/export/src/lib.rs` for the error style.

1. Add `pub enum Problem` with these variants, each holding the page slug as `page: String`:
   `NoMain`, `NoH1`, `SeveralH1`, `SkippedHeading { from: u8, to: u8 }` (an `h2` followed by an
   `h4`, in document order), `EmptyLink` (an `a` with no text and no image with alt text inside),
   `EmptyButton` (a `button` with no text).
2. Add `pub fn check(site: &Site) -> Vec<Problem>`, walking every page in order, children after
   the element's own text, bounded by `MAX_DEPTH` like `export` (deeper elements are skipped,
   not recursed into).
3. `impl Display for Problem`, one sentence each, for example `page "about" has no main element`.

**Stop and report** if a check would need a new field in the model.

**Tests** (`tests/check.rs`, building sites the way `tests/slice.rs` does): the slice site has no
problems; one test per variant that triggers exactly that variant; a 300-deep tree doesn't panic.

**Don't:** make `export` fail on these (they are warnings); add crates.

**Done when:** `cargo xtask ci` passes and `grep -c "Problem::" crates/export/src/check.rs` shows
every variant used.

---

### WC-02: more elements (figure, quote, tables) · any · **done** (`ed69d90`)

**May change:** `crates/model/src/lib.rs` (`Tag` only), `crates/export/src/lib.rs` (`PageOut::tag`
and `tag_word`), `crates/export/tests/`.

1. Add to `Tag`: `Figure`, `Figcaption`, `Blockquote`, `Table`, `Caption`, `Thead`, `Tbody`,
   `Tr`, `Th { scope: Scope }`, `Td`, with `pub enum Scope { Col, Row }`.
2. Export writes them as `figure`, `figcaption`, `blockquote`, `table`, `caption`, `thead`,
   `tbody`, `tr`, `th scope="col"` / `th scope="row"`, `td`. `tag_word` gives `figure`, `caption`,
   `quote`, `table`, `caption`, `table-head`, `table-body`, `row`, `heading-cell`, `cell`.
3. Doc comment each new variant in one line, as the existing ones are.

**Tests:** a new test in `tests/slice.rs` builds a page with a figure (image and caption) and a
2×2 table with a caption and header cells, and asserts the exact HTML of the table (write the
expected string in the test). Don't change the golden files: the slice site doesn't use these.

**Don't:** add table layout CSS; validate table structure (that's a later check).

**Done when:** `cargo xtask ci` passes; the golden files are unchanged (`git diff --stat
crates/export/tests/golden` is empty).

---

### WC-03: save and open a site (`.webcraft` JSON) · any · **done** (`e399201`)

**May change:** `crates/model` (new `src/file.rs`, derives in `src/lib.rs`, `Cargo.toml`),
workspace `Cargo.toml` (`[workspace.dependencies]` only), new `crates/model/tests/file.rs`.

**Crates allowed:** `serde = { version = "1", features = ["derive"] }` and `serde_json = "1"`,
the versions the other Craft apps use. Nothing else.

1. Derive `Serialize, Deserialize` on every model type, `#[serde(rename_all = "camelCase")]`,
   enums tagged with `#[serde(tag = "type", rename_all = "camelCase")]` where they carry data.
2. `pub struct SiteFile { pub format: String, pub version: u32, pub site: Site }`; `format` is
   always `"webcraft"`, `version` is `1`.
3. `pub fn to_json(site: &Site) -> Result<String, FileError>` (pretty-printed) and
   `pub fn from_json(text: &str) -> Result<Site, FileError>`. `from_json` refuses text over
   `MAX_FILE_BYTES = 64 * 1024 * 1024`, a wrong `format`, and a `version` above 1, each with its
   own `FileError` variant. Implement `Display` and `Error` like `ExportError`.

**Tests:** the slice site (copy its builder into the test, or move it to a `#[cfg(test)]`-free
helper in `tests/common/mod.rs` and use it from both files) round-trips equal; each refusal has a
test; a deeply nested JSON array of 10,000 levels returns an error rather than overflowing the
stack (serde_json's default recursion limit does this: assert it).

**Don't:** change field names in the model; write a migration system.

**Done when:** `cargo xtask ci` passes.

---

### WC-04: `webcraft-cli export` on the command line · any · **done** (`c6fb11c`, item 3 in `4e3826b`)

**May change:** new `apps/webcraft-cli/` (add `"apps/*"` to the workspace members), workspace
`Cargo.toml`.

**Crates allowed:** `clap = { version = "4", features = ["derive"] }` (the suite's convention,
craft-contrib RFC-0012).

1. A binary `webcraft-cli` (named `webcraft` when built; renamed in WC-11a) with one subcommand: `webcraft-cli export <SITE.webcraft> <OUT_DIR>`, which
   reads with `webcraft_model::file::from_json` and writes with `webcraft_export::write_to`.
2. Errors print one line to stderr, `webcraft-cli: <error>`, and exit 1. No panics. (As built: a
   usage mistake, such as a missing argument, keeps clap's own message and exit code 2.)
3. After writing, print one line per file written, then any `check` problems (WC-01) prefixed
   `warning: `.

**Tests:** `apps/webcraft-cli/tests/cli.rs` runs the built binary (`env!("CARGO_BIN_EXE_webcraft-cli")`)
on a saved slice site into a folder under `std::env::temp_dir()` and compares the files with the
golden files; a missing input file exits 1 with one line on stderr.

**Done when:** `cargo xtask ci` passes.

---

### WC-05: colours, tokens and themes · design · **done** (`docs/design.md` §9; briefs WC-05a and WC-05b)

Colours chosen once and reused, written as CSS custom properties, with a dark mode, a theme every
exported page declares (background, text colour, `color-scheme`), and a contrast check. The
decisions are in `docs/design.md` §9; read it before either brief.

### WC-05a: typed colours, tokens, themes and contrast in the core crates · Sonnet (every line outside tests reviewed by the strongest model) · **done** (`888168e`)

**May change:** the root `Cargo.toml` (one `craft-color` entry at the craft-libs revision already
pinned) and `Cargo.lock`; `crates/model/` (and its `Cargo.toml` for `craft-color`); `crates/edit/`;
`crates/export/` including `tests/golden/` (blessed, and the diff read); `crates/ui/` only where
the changed types must compile (below). Not style, preview, reflow or the apps.

**Read first:** `docs/design.md` §9 (the whole decision) and §2; `crates/model/src/lib.rs`
(`Site`, `Style`) and `src/file.rs`; craft-libs `crates/color/src/lib.rs` at the pinned revision
(`parse_hex`, `to_hex`, `srgb_to_linear`), and its licence; `crates/export/src/lib.rs` (the base
stylesheet, `style_decls`, `css_value`, where rules are ordered) and `src/check.rs`;
`crates/edit/src/apply.rs` (how `EditPage` rewrites links and `RemovePage` refuses while linked:
tokens follow the same pattern).

1. **Model.** `Colour { r, g, b, a: u8 }`, serialised as `#rrggbb` (or `#rrggbbaa` when `a` isn't
   255) through `craft_color::to_hex`, read through `craft_color::parse_hex`, refusing anything else
   with "\"{text}\" isn't a colour like #1d2a3a". `Paint` (untagged: a colour string, or
   `{"token": id}`). `Style.background` and `Style.color` become `Option<Paint>`. `Token`,
   `Site.tokens` (`#[serde(default)]`), `Theme { page, text }` and `Site.theme` with the defaults of
   §9 (`#[serde(default)]`). `Mode { Light, Dark }`. `Site::paint(&Paint, Mode) -> Option<Colour>`
   (`None` for a missing token) and `Site::has_dark_mode()`. `pub fn contrast(a: Colour, b: Colour)
   -> f64` (WCAG 2.2 relative luminance through `craft_color::srgb_to_linear`), with
   `Colour::over(self, below: Colour) -> Colour` for alpha. `file::read` refuses a token id that
   breaks the page-name rule or repeats, and a paint naming a missing token, with a sentence.
   Remove `css_value`'s job for colours: a colour is never free text again.
2. **Edit.** `AddToken { token }`, `EditToken { id, token }` (a new id rewrites every `Paint::Token`
   in elements and the theme, one undo step), `RemoveToken { id }` (refused while the theme or an
   element uses it: `EditError::TokenUsed { token, element, page }`, or "the page theme"), and
   `SetTheme { theme }`. Refusals: `BadTokenId`, `TokenExists`, `NoToken`, `EmptyTokenName`, and a
   paint naming a missing token in `SetStyle` or `SetTheme`. Tests in `tests/commands.rs` and
   `tests/refusals.rs` as for pages.
3. **Export.** As §9 says: `:root` with `color-scheme` and the used tokens in site order, the dark
   `@media` block when the site has dark mode, `body` with the theme, then the class rules; paints
   as hex or `var(--id)`; `ExportError::MissingToken`. Bless the golden files and read the diff:
   the test site gains `:root { color-scheme: light; }` and `body { background-color: #ffffff;
   color: #1a1a1a; }` and nothing else changes. New tests: a token used by an element is written
   once and referenced; an unused one isn't written; a dark value gives `light dark` and the media
   block; a missing token is refused.
4. **Check.** `Problem::LowContrast { page, path, mode, ratio }` exactly as §9 says, with its
   `Display` sentence ("page \"index\" has text at 3.1:1 contrast in dark mode; it needs 4.5:1").
   Tests: the test site has none; white text on `#cccccc` is reported with its ratio; 24 px text
   at 3.5:1 isn't; a dark token that fails only in dark mode is reported once, for dark; a
   half-transparent background is composited over the page colour.
5. **UI, only to compile.** The canvas's own `parse_colour` and its sixteen names go: it resolves
   paints with `Site::paint(.., Mode::Light)`. Properties' colour fields keep their text field, now
   parsing with `Colour`'s reader and showing its refusal; tokens aren't offered yet (WC-05b).
   `Problem::LowContrast` gets a Problems sentence through `tr()`.

**Don't:** accept colour names or `#rgb` (that's `craft-color`'s to add, upstream); write unused
tokens; add size tokens; bump `file::VERSION`.

**Done when:** `cargo xtask ci` passes; the golden diff is only the `:root` and `body` rules; the
reviewer opens the test site in the editor (it looks the same) and exports it, and the exported
page in a dark-mode browser is white with dark text, not transparent.

### WC-05b: colours in the editor · Sonnet (reviewed by the strongest model) · **done** (`9b43bbb`)

**May change:** `crates/ui/` (new `src/colours.rs`; hooks in `properties.rs`, `site.rs`,
`canvas.rs`, `problems.rs`, `app.rs`; tests in `tests/colours.rs`). Not the core crates.

**Read first:** `docs/design.md` §9; WC-05a's commit; `crates/ui/src/site.rs` (the Site settings
dialog and its breakpoints table, the pattern for the colours table); `crates/ui/src/properties.rs`
(the colour fields).

1. **Choosing a paint.** Each colour field in Properties (Background, Text colour) and in Site
   settings (Page background, Page text) is a combo box: "None" (inherit; not offered for the
   theme), each token by name, and "Custom colour"; with Custom, a hex field beside it. A swatch
   (a small square of the colour, with a 1 px border at 3:1 against the panel) is drawn next to
   it, and the combo's accessible value says the token's name and hex, so colour is never the
   only cue.
2. **Colours in Site settings.** A Colours table under the breakpoints: each token a row with Name,
   Id, Light and Dark (empty for none) fields and Remove; an "Add colour" row. Each change is its own
   command on Enter or leaving the field; refusals (bad or taken id, not a colour, a colour still
   used) show under the field. Then Page background and Page text pickers (item 1).
3. **New sites** (`blank_site`) start with the `page` and `text` tokens and the theme of §9.
4. **Light and dark on the canvas.** When the site has dark mode, the canvas toolbar shows two
   toggle buttons, "Light" and "Dark" (pressed state on the node), and the canvas draws the page
   in that mode (the page colour behind it, every paint resolved by `Site::paint`). The choice is
   remembered for the session, not in the file. Without dark mode the buttons aren't shown.
5. **Problems.** `LowContrast` reads "About: text at 3.1:1 contrast in dark mode; it needs 4.5:1."
   and opens the element, like the others.
6. All strings through `tr()`.

**Tests** (`crates/ui/tests/colours.rs`, harness, accessibility check on): choosing a token for a
background sends `SetStyle` with `Paint::Token` and the canvas draws its colour; Custom with
`#zzz` shows the refusal under the field; adding a colour `brand` in Site settings, then renaming
its id to `brand-blue`, keeps the element using it; removing a used colour is refused with the
sentence; giving `text` a dark value shows the Light/Dark buttons, and Dark draws the page dark;
a new site has the two tokens.

**Done when:** `cargo xtask ci` passes; the reviewer, in the real editor, adds a brand colour with a
dark value, uses it on the header, switches the canvas to Dark, exports, and opens the page in a
dark-mode browser.

---

### WC-06: turning a freely drawn layout into flow, stacks and grids · design · **done** (WC-06a to 06d)

The design is `docs/reflow.md` (2026-11-18): the rules, the API, and fourteen worked examples that
become the tests. It's built in four briefs, WC-06a to WC-06d, in order. Every one works in a new
crate, `crates/reflow`, and nothing else unless it says so. If the code and `docs/reflow.md`
disagree on an example, the example wins: stop and report which rule gave a different answer
rather than changing either.

---

### WC-06a: the reflow crate, and rows and columns · any · **done** (`57c5299`)

**May change:** new `crates/reflow/` (`Cargo.toml`, `src/lib.rs`, `tests/stack.rs`). Nothing else.
The workspace already includes `crates/*`.

**Read first:** `docs/reflow.md` §1–§4 and §10, all of it; `crates/model/src/lib.rs` (`Layout`,
`Stack`, `Direction`, `Align`, `Length`); `crates/export/Cargo.toml` and the top of
`crates/export/src/lib.rs` for the package and lint pattern.

1. Package `webcraft-reflow`, depending on `webcraft-model` only (`workspace = true`). Crate root
   starts with the same `#![deny(...)]` line as the other crates.
2. The types of §10 exactly: `Rect`, `Proposal`, `Item`, `Note`, `CantTell`, and
   `pub fn propose(inner: (f64, f64), children: &[Rect]) -> Result<Proposal, CantTell>`. Derive
   `Clone, Debug, PartialEq` on all of them. Constants `TOL = 4.0`, `SPREAD = 3.0`,
   `MAX_CHILDREN = 500`, `MAX_DEPTH = 16`, each with a one-line doc comment pointing at the section
   of `docs/reflow.md` that uses it.
3. §3 steps 1–5: no children, bad rectangles (`CantTell::BadRect(index)` for the first child with
   a non-finite value or zero or negative width or height, and also for a non-finite or
   non-positive `inner`, as index `usize::MAX`), more than `MAX_CHILDREN` (`TooMany`), overlap,
   one child, a row, a column. Steps 6 and 7 aren't built yet: where the decision would reach them,
   return `CantTell::Tangled`.
4. §4 in full: gaps and the uneven-gaps note, measured space, padding or free space, space between,
   main and cross alignment, sizes. The proposal's `items` are `Item::Child` in reading order, and
   a `Note::Reordered` when that order differs from `0..n`.
5. Padding goes into `Stack.padding` as `[top, right, bottom, left]`; for a row, main start is
   left, for a column it's top.

**Stop and report** if an example below can't be met by the rules as written.

**Tests** (`tests/stack.rs`): examples 1, 2, 3, 7, 8, 10, 11, 12 and 13 from `docs/reflow.md` §8,
one test each, named after the example (`example_01_menu`, …), asserting the whole `Proposal` (or
`CantTell`) with `assert_eq!`. For example 7 use fixed offsets you choose within ±3 px and assert
the layout kind, the order, and that gap and padding are within 3 of example 1's. Plus: no
children gives `Flow` with no items; a NaN width gives `BadRect`; one child gives a column.

**Don't:** add crates; build grids or cuts; touch `crates/model` or `crates/export`.

**Done when:** `cargo xtask ci` passes.

---

### WC-06b: grids · any · **done** (`28da106`)

**May change:** `crates/reflow/src/` (a new `grid.rs` is fine), new `crates/reflow/tests/grid.rs`.

**Read first:** `docs/reflow.md` §3 and §5; WC-06a's code.

1. §3 step 6 and §5 in full: column and row clusters, one cell per child, filled in reading order,
   tracks (`Fr(1)`, small whole ratios up to 4, or `Px` with `Note::FixedColumns`), the column gap
   with `Note::RowGapDiffers`, padding as for a stack.
2. Grid items are in reading order: row by row, left to right.
3. Where WC-06a returned `Tangled` for "would reach step 6", try the grid first and return
   `Tangled` only if it doesn't fit (cuts are still WC-06c).

**Tests** (`tests/grid.rs`): examples 4, 5 and 14 (14 is `Tangled`: no grid, and no cuts yet,
which is still the right answer after WC-06c), plus: a 2 × 2 grid whose columns are 200 and 400
wide gives `Fr(1.0)` and `Fr(2.0)`; columns 200 and 333 give `Px` with `FixedColumns`; a grid
with a hole in its middle row is not a grid (assert only that the result isn't `Layout::Grid`, so
the test still holds once WC-06c adds cuts).

**Done when:** `cargo xtask ci` passes, and WC-06a's tests still pass unchanged.

---

### WC-06c: cuts and new groups · any (reviewed by the strongest model) · **done** (`15d78f2`)

**May change:** `crates/reflow/src/` (a new `cut.rs` is fine), new `crates/reflow/tests/cut.rs`.

**Read first:** `docs/reflow.md` §3, §6 and §7; WC-06a's and WC-06b's code.

0. Add `width: Length, height: Length` to `Item::Group` (after `rect`), as §10 now says.
1. §3 step 7 and §6 (including its "Settled before WC-06c" list): horizontal cuts first, then vertical; each band of one child is that child,
   a band of several becomes `Item::Group` named `Row 1`, `Row 2`… (horizontal cuts) or
   `Column 1`… (vertical cuts), numbered within the container being cut; the group's `rect` is its
   children's bounding box in the parent's coordinates, and its `proposal` is `propose` run on the
   group's inner size with its children's rectangles moved into the group's coordinates.
2. Indices in a group's proposal refer to the **original** `children` slice (§10), at any depth.
3. The outer layout comes from §4 applied to the bands' bounding boxes.
4. Depth: a group inside a group inside … more than `MAX_DEPTH` deep gives `TooMany`. Use an
   inner function with a depth argument; the public `propose` starts it at 0.
5. No cut either way: `Tangled`.

**Tests** (`tests/cut.rs`): examples 6, 9 and 14, asserting the whole proposal for 6 and 9.
Plus: a page of 20 bands of one child each makes a column with no groups.

**Done when:** `cargo xtask ci` passes and every earlier test still passes unchanged.

---

### WC-06d: property tests · any · **done** (`43ec0c5`)

**May change:** workspace `Cargo.toml` (`[workspace.dependencies]`: `proptest = "1"`),
`crates/reflow/Cargo.toml` (`[dev-dependencies]` only), new `crates/reflow/tests/props.rs`.

**Crates allowed:** `proptest` 1, as a dev-dependency only (the other Craft apps use it).

1. `docs/reflow.md` §8's property tests: generate a row, a column or a grid (2–12 children, sizes
   20–400, gaps 8–64, paddings 0–40), jitter every value by less than `TOL / 2`, shuffle, and
   assert the same layout kind comes back with the items in the original reading order.
2. Any rectangle with a NaN or infinite value gives `BadRect`, never a panic.
3. Any list of up to 40 random rectangles (overlapping or not) returns *something* without
   panicking.

**Stop and report** any failing case proptest finds, with its shrunk input: it's either a bug in
the code or a gap in the design, and the design's owner decides which.

**Done when:** `cargo xtask ci` passes (proptest's default 256 cases per property).
---

### WC-07: the editor · design · **designed**

The design is `docs/editor.md` (2026-11-18): the crates and why their edges are where they are,
the canvas (a preview laid out with `taffy` from the same typed styles export writes), the window,
the editor's own accessibility, commands and undo, the code view, drawing with reflow, and the
order of work. Briefs WC-07a to WC-07c are below; WC-07d onwards are written when the one before
lands (`docs/editor.md` §11).

---

### WC-07a: the document, commands and undo (`crates/edit`) · any · **done** (`e9ebdee`)

**May change:** new `crates/edit/` (`Cargo.toml`, `src/lib.rs` and modules, `tests/`). `Cargo.lock`
(cargo adds the crate). Nothing else.

**Read first:** `docs/editor.md` §2 and §6; `crates/model/src/lib.rs` and `src/file.rs`;
`crates/export/src/check.rs` (`check`, `Problem`).

1. Package `webcraft-edit`, depending on `webcraft-model` and `webcraft-export` (`workspace =
   true`). No other crates. The crate root's `#![deny(...)]` line copied from the export crate.
2. `pub type ElementPath = Vec<usize>` (child indices from the page body down; `[]` is the body
   itself and is only valid as a parent).
3. `pub struct Document { site: Site, page: usize, selection: Option<ElementPath>, dirty: bool,
   revision: u64, … }` with `Document::new(site)`, `open_json(text) -> Result<Document, EditError>`
   (through `model::file::from_json`), `save_json(&mut self) -> Result<String, EditError>` (through
   `to_json`; clears `dirty`), getters for each field, `set_page(usize)` and
   `select(Option<ElementPath>)` (both checked, not undoable, not commands), and `problems()`
   (`export::check` on the site).
4. `pub enum Command`, each variant carrying everything it needs:
   `Add { parent: ElementPath, index: usize, element: Element }`, `Delete { path }`,
   `Duplicate { path }` (the copy goes right after the original), `Move { path, parent, index }`,
   `SetTag { path, tag }`, `SetName { path, name, group: Option<u64> }`,
   `SetText { path, text: Option<String>, group: Option<u64> }`, `SetLayout { path, layout }`,
   `SetWidth { path, length }`, `SetHeight { path, length }`, `SetStyle { path, style }`,
   `SetOverride { path, breakpoint: String, overrides: Option<Overrides> }` (`None` removes it),
   `AddPage { index, page }`, `EditPage { index, slug, title }`, `RemovePage { index }`,
   `MovePage { from, to }`, `AddBreakpoint { breakpoint }`,
   `EditBreakpoint { id, min_width }`, `RemoveBreakpoint { id }`.
5. `Document::apply(&mut self, command) -> Result<(), EditError>`: all checks first, then the
   change, so a refused command changes nothing. Refuse: a path or page that doesn't exist, a
   move into the element itself or its own descendant, a slug that `export` would refuse (only
   `a-z`, `0-9`, `-`; not empty) or one already used, removing the last page, a breakpoint id
   already used, removing a breakpoint any element still overrides (say which element, by name
   and page), a `min_width` that isn't a finite number ≥ 0. `EditError` has a `Display` sentence
   for each, like `ExportError`.
6. After a successful apply: `dirty = true`, `revision += 1`; `Add` and `Duplicate` select the new
   element; `Delete` selects the parent (or nothing if it was at the top level); `Move` selects the
   moved element at its new path; `RemovePage` of the open page opens the one before it (or the
   first).
7. **Undo:** before each applied command, push a snapshot `(site, page, selection)`; at most 200,
   dropping the oldest. A new command clears redo. `undo()` and `redo()` return `bool` (whether
   anything happened) and restore the snapshot, set `dirty = true`, `revision += 1`; a selection
   that no longer points at an element becomes `None`.
8. **Merging:** a `SetText` or `SetName` with `group: Some(g)` whose previous applied command was
   the same variant, on the same path, with the same `Some(g)`, pushes no new snapshot (one undo
   step for one typing session).

**Tests** (`crates/edit/tests/`, one file per area): each command applies and each refusal leaves
the site unchanged (compare with a clone); undo and redo round-trip several commands exactly;
history stops at 200; redo is cleared by a new command; merging by group makes one undo step and a
different group makes two; selection rules of item 6; `open_json` of `save_json` gives an equal
site; deleting the last element of a page leaves an empty body.

**Don't:** add crates; touch other crates; put any UI, file system or clock code in `edit`.

**Done when:** `cargo xtask ci` passes.

---

### WC-07b: one meaning for the model (`crates/style`) · any (reviewed by the strongest model) · **done** (`330a787`)

**May change:** new `crates/style/`; `crates/export/src/lib.rs` and `crates/export/Cargo.toml`
(dependency on `webcraft-style`); `Cargo.lock`. **Not** the golden files or any existing test:
they're the proof that nothing changed.

**Read first:** `docs/editor.md` §2 and §3; `crates/export/src/lib.rs` in full, especially
`decls`, `size`, `gap`, `padding`, `style_decls`, `effective_layout`, `effective_width` and
`Css::rules_for`.

1. Package `webcraft-style`, depending on `webcraft-model` only, with the usual `deny` line.
2. Move into it, as public functions on typed values (not CSS strings):
   - `effective_layout` and `effective_width` (unchanged behaviour);
   - `pub fn resolve(layout: &Layout, width: Length, height: Length, parent: Option<&Layout>) ->
     Result<Resolved, StyleError>` with
     `pub struct Resolved { pub display: Display, pub padding: [f64; 4], pub width: Size, pub height: Size }`,
     `pub enum Display { Block, Flex { direction: Direction, wrap: bool, justify: Option<Align>, align: Option<Align>, gap: f64 }, Grid { columns: Vec<Track>, gap: f64 } }`
     and `pub enum Size { Auto, Grow, Full, Px(f64), Max(f64) }` (`Grow` is today's `flex: 1 1 0`,
     `Full` today's `100%`). `justify` and `align` are `None` exactly where `decls` writes nothing
     today. `StyleError::BadNumber(String)` where `decls` returns `ExportError::BadNumber`.
3. In export, `decls` becomes: `resolve(...)`, then a function `css(&Resolved) -> Decls` that writes
   the same properties, values and order as today. `ExportError::BadNumber` keeps its message.
4. Nothing else in export changes: the class naming, the breakpoint diff, `initial`, the base
   stylesheet and `style_decls` stay where they are.

**Stop and report** if any golden file or existing test would have to change.

**Tests:** `crates/style/tests/resolve.rs`: one test per `Display` and `Size` case, and a non-number
refused. The export tests and golden files pass **unchanged**: `git diff --stat crates/export/tests`
must be empty.

**Done when:** `cargo xtask ci` passes and that diff is empty.

---

### WC-07c: the preview (`crates/preview`), and export's base rules · any (reviewed by the strongest model) · **done** (`b0e42c8`)

**May change:** new `crates/preview/`; `crates/style/src/` (base rules, item 1); the base
stylesheet in `crates/export/src/lib.rs` (`Css::finish`) and the golden `style.css` (blessed, item
2); workspace `Cargo.toml` (`taffy`); `Cargo.lock`.

**Read first:** `docs/editor.md` §3; `crates/style/src/`; `crates/export/src/lib.rs` (`Css::finish`);
taffy 0.15's documentation for `TaffyTree`, `Style`, `compute_layout_with_measure`.

**Crates allowed:** `taffy = { version = "0.15", default-features = false, features = ["std",
"taffy_tree", "flexbox", "grid", "block_layout", "content_size"] }`. Never the `parse` feature.
List the licence of every crate it adds to the lock in the report.

1. In `crates/style`: `pub const LIST_INDENT: f64 = 24.0`, `pub const LINE_HEIGHT: f64 = 1.2`,
   and `pub fn default_font_size(tag: &Tag) -> f64` (h1 32, h2 24, h3 18.72, h4 16, h5 13.28,
   h6 10.72, everything else 16).
2. Export's base stylesheet gains, after the `img` rule:
   `body, h1, h2, h3, h4, h5, h6, p, ul, ol, figure, blockquote { margin: 0; }`,
   `ul, ol { padding-left: 24px; }` (from `LIST_INDENT`), and
   `body { font-family: system-ui, sans-serif; line-height: 1.2; }`, and the heading sizes in
   `rem` so they don't depend on the parent's size as the browser's `em` defaults do:
   `h1 { font-size: 2rem; }`, `h2 { font-size: 1.5rem; }`, `h3 { font-size: 1.17rem; }`,
   `h4 { font-size: 1rem; }`, `h5 { font-size: 0.83rem; }`, `h6 { font-size: 0.67rem; }` (from
   `default_font_size`, divided by 16 and written as `fmt_num` does). Bless the golden files
   (`WEBCRAFT_BLESS=1 cargo test -p webcraft-export`) and say in the report exactly what changed in
   `style.css` (only these lines may).
3. Package `webcraft-preview`, depending on `webcraft-model`, `webcraft-style` and `taffy`.
   `pub trait MeasureText { fn measure(&self, text: &str, font_size: f64, max_width: Option<f64>) -> (f64, f64); }`
   and `pub struct FixedMeasure` (every character `0.5 × font_size` wide, lines
   `LINE_HEIGHT × font_size` high, wrapping at `max_width` by whole characters) for tests.
4. `pub fn layout_page(site: &Site, page: usize, width: f64, measure: &dyn MeasureText) ->
   Result<Vec<Placed>, PreviewError>` with `pub struct Placed { pub path: Vec<usize>, pub x: f64,
   pub y: f64, pub w: f64, pub h: f64 }`, page coordinates, in document order. The body is a block
   `width` wide. Each element's taffy style comes from `style::resolve` at that width (with
   `effective_layout` / `effective_width` for the breakpoints at or below it), plus its font size
   (the element's own; else for a heading `default_font_size`; else the nearest ancestor's own
   size, as CSS inherits it; else 16); an element's text is a measured leaf placed before its
   children; lists get `LIST_INDENT` of left padding unless their resolved padding has any side
   above 0, which then replaces it (the class rule beats the `ul` rule in CSS); an image with no size is 150 × 100 (the browser's empty-image box is smaller, but
   the canvas needs something to select). `PreviewError` for a page that doesn't exist and for
   `StyleError`.
5. Elements deeper than export's `MAX_DEPTH` are refused, as export does.

**Tests** (`crates/preview/tests/`), on the slice site from `crates/export/tests/slice.rs` (copy
its builder) with `FixedMeasure`: at 1024 the two cards share a `y` and the second's `x` is the
first's plus its width plus 16; at 375 they share an `x` and the second is below the first; the
header is 1024 wide at 1024 and 375 at 375; the `h1`'s `x` is 16 (main's padding); the intro is at
most 640 wide at 1024; the list items are indented 24 from the list. Plus: a page index out of
range is an error; a 300-deep tree is refused.

**Don't:** add crates other than `taffy`; draw anything (that's the canvas, WC-07f).

**Done when:** `cargo xtask ci` passes; the only golden change is item 2's lines.
---

### WC-07d: the editor window (`crates/ui`, `apps/webcraft`) · Sonnet (reviewed by the strongest model) · **done** (`f17d2da`)

A window with the shell every Craft app has, the six areas of `docs/editor.md` §4 as named,
keyboard-reachable regions (mostly empty for now), menus, files, and undo, with accessibility
tests from the start. The panels' contents come in WC-07e onwards. This is integration work across
craft-libs and a patched egui, which is why it's a Sonnet brief.

**May change:** new `crates/ui/` (`webcraft-ui`) and `apps/webcraft/`; the root `Cargo.toml`
(`[workspace.dependencies]` and a new `[patch.crates-io]` section); `Cargo.lock`. Nothing in the
other crates. If something there needs to change, stop and say what.

**Read first:** `docs/editor.md` (all; §2, §4, §5, §6, §9 and §10 most); `crates/edit/src/` (the
public API); craft-libs at revision `62f7a7e4777d9b60f55a18a8865c73bb12297f38` (the one `craft-html`
is pinned to): the root `Cargo.toml`'s `[patch.crates-io]` egui block, and the crate docs (`lib.rs`
headers) of `craft-menu`, `craft-keymap`, `craft-dialogs`, `craft-settings`, `craft-window`,
`craft-quit` and `craft-ui`. For the pattern, FigCraft's `apps/figcraft/src/main.rs` (eframe options,
`craft_window::Choice::probe`, `craft_menu::mac::install_app_menu`) and
`crates/ui-egui/src/a11y_tests.rs` (driving keys and reading the AccessKit tree). Clone FigCraft
and craft-libs read-only into a scratch folder to read them; never depend on FigCraft.

**Pins.** Every craft-libs crate at that one revision. Copy that revision's git
`[patch.crates-io]` entries exactly: `ecolor`, `emath`, `epaint`, `epaint_default_fonts`, `egui`,
`egui-winit`, `egui-wgpu`, `egui_glow`, `egui_extras`, `egui_kittest`, `egui_system_font_provider`,
`eframe`, `egui_demo_lib`, `egui_inspection` (all ArtCraft's egui fork at one revision) and `winit`
(ArtCraft's winit fork). Not its `vendor/` path entries. A second winit is a failure too. `egui = "0.37"`, `eframe = { version = "0.37", default-features = false,
features = ["default_fonts", "wgpu", "accesskit", "wayland", "x11"] }`, `egui_kittest = "0.37"`
(dev). A second egui version in the lock is a failure: `cargo tree -d -e normal | grep -E 'egui|winit'`
must print nothing.

1. **`crates/ui`**, depending on `webcraft-edit`, `webcraft-export`, `webcraft-model`, `egui`,
   `craft-menu`, `craft-keymap` (feature `egui`), `craft-ui`. No file system, threads or dialogs
   here (§9): those go through a trait the app implements.
   - `pub fn tr(english: &'static str) -> &'static str` returning its argument, used for **every**
     string a person sees, so translation can come later (FigCraft's convention: the English text
     is the key). A test greps that `ui` has no other user-visible string literal: list them, and
     the reviewer checks the list.
   - `pub trait Files` with `open(&mut self) -> Ask`, `save_as(&mut self, suggested: &str) -> Ask`,
     `export_folder(&mut self) -> Ask`, `confirm_discard(&mut self, name: &str) -> Ask`,
     `read(&mut self, path) -> Result<String, String>`, `write(&mut self, path, text)`,
     `write_site(&mut self, dir, &Site) -> Result<usize, String>`, `tell(&mut self, message: &str)`,
     and `answers(&mut self) -> Vec<(Ask, Answer)>` (non-blocking, as `craft-dialogs` is: ask now,
     answer on a later frame). Define `Ask` and `Answer` in `ui` so it doesn't depend on
     `craft-dialogs`; the app maps them.
   - `pub struct App` holding the `edit::Document`, the focused region, and a `Box<dyn Files>`;
     `App::ui(&mut self, ctx: &egui::Context)` draws one frame.
2. **Regions** (§4): Pages, Layers, Canvas, Properties, Code, Problems, laid out as panels (left:
   Pages over Layers; right: Properties; bottom: Code beside Problems; centre: Canvas), each with a
   visible heading and an AccessKit node with that name and a landmark-like role. Contents for now:
   Pages lists the site's pages (title and slug) and the open one is selected; Problems lists
   `document.problems()` as sentences; the others show one line saying what will be there ("The
   layer tree comes next."). **F6** moves focus to the next region and **Shift+F6** to the previous,
   in that order, wrapping; the new region's name is announced. **Esc** in the canvas clears the
   selection and focuses Layers.
3. **Commands and menus.** Command ids in `craft_keymap` (`file.new`, `file.open`, `file.save`,
   `file.save_as`, `file.export`, `edit.undo`, `edit.redo`, `view.code`, `view.problems`, `app.quit`)
   with the platform's usual chords (`craft-keymap`'s defaults where it has them). One `MenuBar`
   (File, Edit, View, Help) laid out by `craft_menu::layout`, drawn in-window with `MenuBarUi` on
   Linux and Windows and installed natively on macOS (behind `cfg`, as FigCraft does). Every menu
   item and every shortcut runs the same function. Undo and redo call `Document::undo`/`redo`;
   the items are disabled when there's nothing to undo or redo (`craft_menu::apply_state`).
4. **Files.** New, Open, Save, Save As and Export through `Files`. Open reads and calls
   `Document::open_json`; Save writes `save_json` to the document's path (Save As when it has none);
   Export asks for a folder and calls `write_site`, then tells how many files were written and lists
   `problems()` if any (warnings, never blocking). New, Open and Quit with unsaved changes ask
   `confirm_discard` first (Save, Don't save, Cancel). Errors are told as sentences, never panics.
   The window title is `name — WebCraft`, with "(edited)" after the name when dirty.
5. **`apps/webcraft`**: `eframe` with the wgpu renderer and AccessKit; `craft_window::Choice::probe`
   for the frame; `craft_settings` for a `Prefs { recent: Vec<String> }` (five most recent files,
   shown under File → Open Recent); `craft_dialogs::Dialogs` implementing `Files`; on macOS,
   `craft_menu::mac` and `craft_quit`. A new document starts as a one-page site
   (`index`, title "Home", an empty `main`).
6. Every crate root gets the usual `#![deny(...)]` line. No unwrap, expect or panic outside tests.

**Tests** (`crates/ui/tests/`, with `egui_kittest`'s harness and its accessibility check on, and a
fake `Files` that records asks and returns scripted answers):
- F6 visits the six regions in order and Shift+F6 goes back; each region's name is in the tree.
- Ctrl+Z after a command undoes it (the document's revision moves; the site equals the one before),
  and the Undo item is disabled on a fresh document.
- File → Open from the keyboard (open the menu with F10 or Alt, arrows, Enter) asks `open`; the
  scripted answer loads the site; the Pages region lists its pages.
- New on a dirty document asks `confirm_discard`; Cancel leaves the document as it was.
- Export of the slice site (copy its builder from `crates/export/tests/slice.rs`) calls
  `write_site` once and tells "3 files written".
- Problems lists a page without `main` as a sentence.

**Stop and report** if: a second egui ends up in the lock; a craft-libs crate's API differs from
what this brief assumes in a way that changes the design; the build needs a system library that
isn't installed (don't install anything; name it).

**Don't:** draw the canvas, the layer tree or properties (WC-07e, 07f); add crates beyond the ones
named; touch `crates/edit`, `crates/export`, `crates/model` or `crates/preview`; run the app with a
real window in tests.

**Done when:** `cargo xtask ci` passes; `cargo tree -d -e normal | grep -E 'egui|winit'` prints nothing;
`cargo run -p webcraft` opens a window (the reviewer checks this by hand and looks at it).

---

### WC-07e: the layer tree · Sonnet (reviewed by the strongest model) · **done** (`befd384`)

*Follow-up seen in review:* a row wider than the Layers panel is cut at the panel's edge with no
ellipsis. Cut it with "…" to the panel width and show the whole label as a tooltip on hover
(AccessKit already has it). Small; goes with WC-07f.

The Layers region becomes a tree of the open page's elements that you can walk, select, add to,
delete from and rearrange, entirely from the keyboard, following the WAI-ARIA tree view pattern.
Properties (WC-07f) and the canvas (WC-07g) come after; this brief doesn't draw either.

**May change:** `crates/ui/` only: new modules `src/tree.rs` (the widget) and `src/layers.rs` (the
region), changes to `src/app.rs`, `src/commands.rs` and `src/regions.rs` where they hook in, and
new tests in `crates/ui/tests/layers.rs`. Nothing in `crates/edit`: if a command is missing there,
stop and say which.

**Read first:** `docs/editor.md` §4 (Layers row), §5 and §6; the WAI-ARIA Authoring Practices'
**tree view** pattern (keyboard interaction and roles; the "file directory treeview" example);
`crates/ui/src/app.rs` (how `pages` and `problems` draw a region and publish AccessKit nodes, and
how `run_command` and the keymap work); `crates/ui/tests/common/mod.rs` (the harness);
`crates/edit/src/command.rs` (`Add`, `Delete`, `Duplicate`, `Move`) and `Document::select`.

1. **`tree.rs`: a reusable tree view**, independent of WebCraft's model, so it can be offered to
   craft-libs later (house rule 16; craft-libs has no tree view at revision 62f7a7e, and that gap
   is recorded here). Input: a flat list of rows `{ id, depth, label, has_children }` in display
   order, the selected id, and the set of expanded ids; output: what happened (selected another
   id, expanded or collapsed one, or an action key: Delete, Alt+arrows, Enter). It draws only the
   rows whose ancestors are all expanded, one per line, indented 16 px per level, with a
   disclosure triangle drawn with the painter (not a glyph: kittest panics on missing glyphs) for
   rows with children.
   - **Keys** (APG tree view): Up/Down to the previous/next visible row; Right expands a closed
     row, or moves to its first child if open; Left collapses an open row, or moves to its parent;
     Home/End to the first/last visible row. Moving also selects. A click selects; a click on the
     triangle expands or collapses.
   - **Focus:** the tree is one focusable widget; Tab enters and leaves it, and the selected row
     carries the focus within it (roving focus).
   - **AccessKit:** the tree has role `Tree` and a label; each visible row is a `TreeItem` with its
     label, `level` (depth + 1), `expanded` (only for rows with children), `selected`, and its
     position in its set of siblings. The focused row is the tree's active descendant.
2. **`layers.rs`: the region.** Rows are the open page's elements, depth-first, `id` = the element
   path. A row's label is the tag's HTML name, then the layer name if it has one (`h1 Title`,
   `section`), then for text-bearing elements the first 30 characters of their text in quotes
   (`p "Draw a page, get HTML & CSS…"`). New pages show every row expanded; the expanded set is UI
   state, kept per page in `App`, and dropped for paths that no longer exist after a command.
   The tree's selection is the document's (`Document::select`); selecting in the tree changes it,
   and a selection made elsewhere scrolls its row into view. With nothing on the page, the region
   says "This page is empty. Use Insert to add an element."
3. **Commands** (in `commands.rs`, with menu items and chords, all running through `run_command`):
   - `element.delete` (Delete, also Backspace on macOS) → `Command::Delete`.
   - `element.duplicate` (Ctrl/Cmd+D) → `Command::Duplicate`.
   - `element.move_up` / `move_down` (Alt+Up/Down): within its siblings, `Command::Move` to one
     place earlier/later; at the end, nothing happens and the status line says why.
   - `element.move_out` (Alt+Left): to its parent's level, just after its parent.
   - `element.move_in` (Alt+Right): into the previous sibling, as its last child; refused (status
     line) when there's no previous sibling or it's an `img`.
   - An **Insert** menu with one item per tag, in the order of `Tag`'s variants, named in plain
     words ("Header", "Navigation", "Main content", "Section", "Article", "Aside", "Footer",
     "Box", "Heading 1"… "Heading 6", "Paragraph", "Bulleted list", "Numbered list",
     "List item", "Link", "Button", "Image", "Figure", "Caption", "Quote", "Table", "Table
     caption", "Table head", "Table body", "Table row", "Header cell", "Cell"). Each inserts a new
     element after the selection at the same level (or at the end of the page when nothing is
     selected), named after the item, and selects it. Elements that need something get a safe
     start: a link points at the open page's own slug, and a header cell starts with `Scope::Col`.
     An image's alt text is a decision only the designer can make, so **Image** first opens a small
     modal (an alt text field, a "Decorative" checkbox, Insert and Cancel) and inserts only on
     Insert, with `Alt::Text` of what was typed or `Alt::Decorative`. Insert is disabled while the
     field is empty and Decorative is unticked.
   - Edit → Delete, Duplicate and Move items are disabled when nothing is selected.
4. All new visible strings through `tr()`; the strings test's list gains them.

**Tests** (`crates/ui/tests/layers.rs`, the existing harness, accessibility check on), on the
slice site (`tests/common/slice.rs`):
- The tree's AccessKit nodes: a `Tree` with `TreeItem`s whose labels, levels, expanded states and
  selected state match the page.
- Down/Up walk the visible rows in order and select each (the document's selection follows);
  Left on an open row collapses it and its children disappear from the tree; Left again moves to
  the parent; Right expands and then moves to the first child; Home/End.
- Delete removes the selected element, selects its parent, and Ctrl+Z brings it back.
- Alt+Up on the second child of a list makes it the first; Alt+Up on the first says so and
  changes nothing; Alt+Right moves an element into its previous sibling; Alt+Left moves it back
  out, just after the parent.
- Insert → Paragraph with a heading selected adds a `p` right after it and selects it; Insert →
  Image opens the modal, Cancel inserts nothing, Decorative + Insert inserts an image with
  `Alt::Decorative`.
- Delete with nothing selected does nothing and the menu item is disabled.

**Don't:** draw properties or the canvas; add drag-and-drop (moves are keyboard and menu only for
now; dragging comes later, and is never the only way); add crates.

**Done when:** `cargo xtask ci` passes; the reviewer runs the editor, opens a saved slice site and
walks the tree with the keyboard.

---

### WC-07f: the properties panel · Sonnet (reviewed by the strongest model) · **done** (`d2ff27c`)

*Follow-ups seen in review, for WC-07g:* the helper lines under groups ("Same at every width.",
"Set for all widths") are egui's small, dim text; draw them at body size in the weak colour. The
status line names the selection by its path ("Selected: 1/0"); `docs/editor.md` §5 says
"Selected: heading level 1, Title", announced through the live region.

The Properties region becomes a form for the selected element: what it is, its text, alt text and
link, its layout, its size and its style, with a picker for which width a layout or width change
applies to. Everything goes through `edit` commands, so it undoes. The canvas (WC-07g) comes after.

**May change:** `crates/ui/` only (new `src/properties.rs`, and `src/columns.rs` for item 5;
changes in `app.rs`, `layers.rs`, `regions.rs`, `commands.rs` where they hook in; new
`tests/properties.rs`). Not `crates/edit` or the model: if something's missing there, stop and say
what.

**Read first:** `docs/editor.md` §3 ("Which breakpoint edits go to"), §4 and §5; `crates/model/src/lib.rs`
(`Tag`, `Alt`, `Href`, `Scope`, `Layout`, `Stack`, `Grid`, `Track`, `Length`, `Style`, `Overrides`);
`crates/style/src/lib.rs` (`effective_layout`, `effective_width`); `crates/edit/src/command.rs`
(`SetTag`, `SetName`, `SetText`, `SetLayout`, `SetWidth`, `SetHeight`, `SetStyle`, `SetOverride`);
`crates/ui/src/layers.rs` (the image modal and the Insert names); craft-ui's `combo` module
(`craft_ui::ComboBox`, egui's combo box with a menu that resizes correctly).

1. **Nothing selected:** the region says "Select an element in Layers to see its properties."
2. **"Changes apply to"** at the top: a combo box with "All widths" and one entry per breakpoint,
   smallest first, as "From 768 px (wide)". It's UI state in `App` (default "All widths"), kept
   when the selection changes. The Layout and Width fields show and edit the value at that
   breakpoint:
   - shown: the effective value there (`effective_layout`/`effective_width` with the breakpoints
     up to and including it), with a line under the group saying where it comes from: "Set for
     all widths", "Set from 768 px", or "From smaller widths";
   - edited: "All widths" sets the element's own value (`SetLayout`/`SetWidth`); a breakpoint sets
     that field of its override (`SetOverride`, keeping the override's other field), and a
     "Use smaller widths' value" button clears that field (removing the override when both
     fields are then empty).
   Groups that can't vary by width (Element, Height, Style) say once, under their heading,
   "Same at every width."
3. **Element group:**
   - **Tag:** a `craft_ui::ComboBox` of every tag in plain words. The words are the Insert menu's;
     move that list into one place (a `tags.rs` with one function from `Tag` kind to its name) so
     there's one list, and both the Insert menu and this combo use it. Changing tag keeps name,
     text, layout, sizes, style and children. Changing **to an image** opens the same alt-text
     modal as Insert → Image and changes nothing on Cancel; **to a link** points it at the open
     page and the status line says "The link goes to this page; change it under Link."; **to a
     header cell** starts with "Heads a column". Changing **from** these drops what only they had.
   - **Name:** a single-line field (`SetName`).
   - **Text:** a multi-line field, shown for every tag except `img` (`SetText`; empty → `None`).
   - **Alt text** (images only): the text field, and a "Decorative" checkbox that disables the
     field; unticking Decorative with an empty field puts back the last text or, if none, refuses
     with "Write what the image shows, or keep it decorative." in the status line.
   - **Link** (links only): "Goes to" as two radio buttons, "A page of this site" (with a combo of
     the pages by title) and "An address" (with a URL field). An address starting with
     `javascript:`, `vbscript:` or `data:` isn't applied, and the line under the field says
     "Export refuses links that run code." (the same rule export has).
   - **Heads** (header cells only): "A column" / "A row" radio buttons.
   Text fields commit as you type, with one undo step per focus: when a field gains focus, take a
   new group number from `App`, and pass it in every `SetName`/`SetText` while it keeps focus.
4. **Layout group:** "Arrange children" as three radio buttons, "In normal flow", "In a row or
   column", "In a grid". Switching keeps the gap and padding where both kinds have them.
   - Row or column: "Direction" (Row / Column radios), "Gap", "Wrap" (checkbox), "Padding" (four
     fields: Top, Right, Bottom, Left), "Align along" (Start, Centre, End, Space between),
     "Align across" (Start, Centre, End, Stretch).
   - Grid: "Columns" (item 5), "Gap", "Padding" (the four fields).
5. **Columns field:** text like `1fr 1fr 200px auto`, parsed in `columns.rs` into `Vec<Track>`
   (`Nfr` → `Fr(N)`, `Npx` → `Px(N)`, `auto` → `Auto`; numbers finite and ≥ 0; whitespace between;
   at most 12 columns). It shows the current tracks in that form. It applies on Enter or when it
   loses focus; text that doesn't parse isn't applied, and the line under it says what's wrong
   ("“2em” isn't a column size. Use fr, px or auto."). Unit-tested on its own.
6. **Size group:** Width and Height, each a combo (Natural size, Fill, Fixed, Fill up to) and, for
   Fixed and Fill up to, a number in px.
7. **Style group:** Background and Text colour as text fields taking any CSS colour (empty clears
   it; applied on Enter or when focus leaves), and Font size as a number in px with a "Default"
   checkbox (ticked → `None`).
8. **Numbers** (gap, padding, sizes, font size): `egui::DragValue` with a range of 0 to 10 000
   (font size 1 to 400), so a negative or non-number can't be entered. Typing works, and arrow
   keys step, so nothing needs dragging. A change is applied as a command **once**: on Enter, when
   focus leaves, at the end of a drag, or per arrow-key step; the field shows the value being
   dragged meanwhile. One drag is one undo step.
9. **Labels and order:** every field's AccessKit name starts with its visible label ("Gap",
   "Padding top", "Align along"), radio groups are named by their question, and Tab moves through
   the fields in the order they're drawn. Each group is a labelled group node.
10. **The Layers row follow-up from WC-07e:** a row wider than the panel is cut with "…" at the
    panel's edge, and hovering it shows the whole label.

**Tests** (`crates/ui/tests/properties.rs`, the existing harness, accessibility check on; and unit
tests for `columns.rs`), on the slice site:
- Nothing selected says so; selecting the `h1` shows Element, Layout, Size and Style groups with
  its tag, name and text.
- Typing a name letter by letter is one undo step; Ctrl+Z restores the old name.
- Tag → Paragraph changes the element's tag and keeps its text; Tag → Image opens the modal and
  Cancel leaves it unchanged; Tag → Link points at the open page.
- An image's Decorative checkbox sets `Alt::Decorative`; unticking with no remembered text refuses.
- A link set to "An address" with `javascript:alert(1)` leaves the link as it was and shows the
  line under the field.
- Arrange children → In a row or column, Direction Row, Gap 24 gives the element a row `Stack`
  with gap 24.
- With "From 768 px (wide)" chosen, changing the menu's direction writes the `wide` override and
  leaves the base layout as it was; "Use smaller widths' value" removes it again.
- Columns `1fr 2fr` gives `[Fr(1.0), Fr(2.0)]`; `2em` is refused with the message.
- Width → Fixed 300 gives `Length::Px(300.0)`; a DragValue drag is one undo step.
- Each field's AccessKit name starts with its label (walk the Properties region's nodes).
- The Layers row ellipsis: a long label ends in "…" in the drawn text, and its AccessKit label is
  still whole.

**Don't:** let the canvas or code view in (WC-07g, WC-07h); add crates; validate colours beyond
what export's `css_value` already does (WC-05 will bring tokens).

**Done when:** `cargo xtask ci` passes; the reviewer opens the slice site in the editor and looks
at the Properties region with the `h1` and the header selected.

---

### WC-07g: the canvas · Sonnet (reviewed by the strongest model) · **done** (`0b025ea`)

The Canvas region shows the open page laid out as a browser would at a chosen width, from
`crates/preview`, with a width handle that is also a slider, breakpoint marks, selection by
pointer and keyboard, and a node per element for assistive technology. The code view (WC-07h)
comes after.

**May change:** `crates/ui/` (new `src/canvas.rs` and `src/measure.rs`, hooks in `app.rs`,
`properties.rs`, `regions.rs`, `commands.rs`; new `tests/canvas.rs`); `crates/ui/Cargo.toml` (add
`webcraft-preview`); `Cargo.lock`; `apps/webcraft/src/main.rs` (item 9). Not `crates/preview`,
`crates/style`, `crates/edit` or the model: if one needs a change, stop and say what.

**Read first:** `docs/editor.md` §3 (all of it, including what the preview can't do yet) and §5;
`crates/preview/src/lib.rs` (`layout_page`, `MeasureText`, `Placed`, `PreviewError`);
`crates/style/src/lib.rs` (`LINE_HEIGHT`, `default_font_size`); `crates/ui/src/properties.rs` (the
"Changes apply to" picker); the WC-07f follow-ups under its heading above.

1. **`measure.rs`:** `EguiMeasure` implementing `MeasureText` with egui's text layout
   (proportional font at the given size in CSS px, wrapped at `max_width`, line height
   `LINE_HEIGHT` × size), holding an `egui::Context`.
2. **Laying out:** `layout_page(site, open page, width, &EguiMeasure)` once per change of document
   revision, open page or width (cache it in `App`), not every frame. A `PreviewError` shows as a
   sentence in the canvas instead of the page.
3. **Drawing** (`canvas.rs`), inside a scroll area:
   - The page is a white rectangle `width` px wide and as tall as its content, black text: the
     browser's own defaults, whatever the editor's theme. If the region is narrower than `width`,
     scale the whole page down to fit (never up), and say the scale in the toolbar ("75 %").
   - Each `Placed` box: its background colour if the element's style has one that is `#rgb`,
     `#rrggbb` or one of the 16 basic CSS colour names (anything else draws no background; WC-05
     will bring tokens); its text, at its font size and colour, wrapped to the box; an image as a
     light grey box with its alt text, or "Decorative image" in italics.
   - The hovered element has a 1 px outline; the selected one a 2 px outline in the selection
     colour, and its tag and name in a small label above its top-left corner.
   - One line under the toolbar, in the weak text colour at body size: "Preview: text widths
     are approximate."
4. **Selecting:** a click selects the deepest box under the pointer (the last in document order
   that contains the point); a click on the page outside every box clears the selection. In the
   canvas, Tab and Shift+Tab move the selection to the next and previous element in document
   order (wrapping), Esc clears it and focuses Layers (already the rule), and Enter focuses the
   Properties region.
5. **The width:** a toolbar with a **Width** number field (`DragValue`, 240 to 2560 px) and one
   button per breakpoint plus "Smallest" (240) that set the width to that breakpoint's minimum.
   Above the page, a ruler with a mark at each breakpoint's width, labelled with its id. On the
   page's right edge, a **handle** you can drag; dragging resizes live and the page reflows as you
   drag. The handle is also a slider for the keyboard and for assistive technology: AccessKit
   role `Slider`, label "Page width", numeric value, min, max and step, `Increment`/`Decrement`
   actions; Right/Left change it by 1, Page Up/Down by 16, Home/End go to 240 and 2560.
   Default width 1024. The width is UI state, kept per open document.
6. **Width and "Changes apply to" are one thing** (`docs/editor.md` §3): the picker shows the
   breakpoint whose range contains the canvas width (the largest breakpoint whose minimum is at
   or below it, else "All widths"), and choosing in the picker sets the width to that
   breakpoint's minimum ("All widths": 240). There is no other state for it.
7. **Assistive technology:** the page is a `Group` node labelled "Page at 1024 px" (the width
   changes the label). Each `Placed` box is a node with its bounds (in screen coordinates, scaled),
   `selected`, a `Click` action that selects it, and a role and label from its tag:
   `header` Banner, `nav` Navigation, `main` Main, `footer` ContentInfo, `aside` Complementary,
   `section` Region (only when it has a name), `article` Article, `h1`–`h6` Heading with its
   level, `p` Paragraph, `ul`/`ol` List, `li` ListItem, `a` Link, `button` Button, `img` Image
   (label: its alt text; a decorative image has no node), `figure` Figure, `blockquote`
   Blockquote, `table` Table, `tr` Row, `th` ColumnHeader or RowHeader by scope, `td` Cell,
   everything else GenericContainer. The label is the element's text, else its alt text, else its
   name.
8. **The two WC-07f follow-ups:** the helper lines under property groups at body size in the weak
   colour; and the status line names a new selection by role and name, from any area ("Selected:
   heading level 1, Title"; "Selected: image, A page being drawn on a canvas"; nothing selected:
   "Nothing selected."), through the existing live region.
9. **`webcraft FILE --width N`** starts the canvas at that width (240 to 2560; anything
   else is ignored with the reason in the status line), alongside `--select`.

**Tests** (`crates/ui/tests/canvas.rs`, the existing harness, accessibility check on), on the
slice site:
- The canvas publishes a Banner, a Navigation, a Main, a ContentInfo, a Heading level 1 labelled
  "Plain files you own", and an Image labelled with the hero's alt text; the decorative image on
  About has no node.
- At 1024 the two cards' nodes share a top edge; at 375 the second is below the first.
- Clicking (kittest pointer) inside the `h1`'s bounds selects `[1, 0]`; clicking a node by AccessKit
  `Click` selects it too; clicking the empty page clears the selection.
- With the slider focused: Right → 1025, Page Down → 1009, End → 2560, Home → 240; AccessKit
  `Increment` → +1.
- Setting the width to 800 shows "From 768 px (wide)" in the picker; choosing "All widths" in the
  picker sets the width to 240.
- Tab in the canvas moves the selection from `[1, 0]` to `[1, 1]`; Shift+Tab back.
- After a command changes the site, the canvas shows the change (the laid-out boxes are
  recomputed: e.g. Width → Fixed 300 on the intro gives its node a 300 px wide box at zoom 1).
- The status line after selecting the `h1` says "Selected: heading level 1, Title".
- A property group's helper line is drawn at body size (read the text style or its galley's
  font size).
- A site whose layout can't be resolved (a NaN gap, built in the test) shows the error sentence.

**Don't:** draw resize handles on elements, or move elements by dragging (moves stay in Layers);
build the code view (WC-07h) or drawing mode (WC-07j); add crates other than `webcraft-preview`
(already in the workspace).

**Done when:** `cargo xtask ci` passes; the reviewer opens the slice site with `--width 375` and
`--width 1024` (and `--select 1/0`) and looks at the canvas.

---

### WC-07h: the code view · Sonnet (export changes reviewed line by line by the strongest model) · **done** (`639e99a`)

*Follow-up seen in review, for WC-07i:* the Code and Problems areas share a short bottom strip, so
each code pane shows about eight lines. Give the bottom strip a resizable height (remembered in
settings) and a larger default.

The Code region shows the open page's HTML and the site's CSS as export writes them, with the
selected element's lines highlighted and scrolled into view, and clicking a line of HTML selects
its element. Read-only: editing the code needs the HTML reader (WC-08). To know which lines belong
to which element, export returns a **line map** from the same writer that writes the files
(`docs/editor.md` §7): never a second writer.

**May change:** `crates/export/src/lib.rs` (the map, item 1) and new
`crates/export/tests/map.rs`; `crates/ui/` (new `src/code.rs`, hooks in `app.rs`, `regions.rs`;
new `tests/code.rs`). **Not** the golden files: the writer's output must not change, and they're
the proof.

**Read first:** `docs/editor.md` §7; `crates/export/src/lib.rs` in full (`export`, `document`,
`PageOut::element`, `Css::rules_for`, `rule`, `Css::finish`); `crates/export/tests/golden/` and
`slice.rs`; `crates/ui/src/canvas.rs` (how a region caches what it shows per revision).

1. **The map, in export.**
   - `pub struct Lines { pub first: usize, pub last: usize }` (1-based, inclusive).
   - `pub struct SiteMap { pub pages: Vec<PageMap>, pub css: BTreeMap<String, Vec<Lines>> }`:
     `css` maps each class to the line ranges of its rules in `style.css`, base rule first, then one
     per `@media` block it appears in, in file order.
   - `pub struct PageMap { pub html: BTreeMap<Vec<usize>, Lines>, pub class: BTreeMap<Vec<usize>, String> }`:
     for each element path of that page (in the page's order in `SiteMap::pages`), the lines of its
     HTML from its opening tag's line to its closing tag's line (one line when it's written on one),
     and its class if it has one.
   - `pub fn export_with_map(site: &Site) -> Result<(Vec<OutFile>, SiteMap), ExportError>` does the
     writing and records lines **as it writes**; `export` becomes `export_with_map(site).map(|(f, _)| f)`.
     Count lines from the start of each file (so the `<head>` lines before `<body>` count). Don't
     re-scan the output text for tags or class names afterwards.
   - **Stop and report** if recording lines would need the output to change.
2. **`code.rs`, the region.** Two read-only panes side by side, headed "HTML (index.html)" (the
   open page's file) and "CSS (style.css)", each a monospace text view with line numbers and its
   own scroll area. They regenerate (with `export_with_map`) when the document's revision or open
   page changes, cached like the canvas's layout.
   - **Highlight:** the selected element's HTML lines and each of its CSS ranges get a background
     in the selection colour (as the canvas uses it) and the first of each is scrolled into view
     when the selection changes. An element without a class highlights no CSS, and the CSS pane
     says so in one line under its heading: "This element has no styles of its own." Several
     elements sharing a class highlight the same CSS (that's true: it's one rule).
   - **Selecting from the code:** a click on an HTML line selects the deepest element whose range
     contains it (the narrowest range); a click on a line outside every element's range changes
     nothing. A click on a CSS line selects nothing (a rule may belong to many elements).
   - **When export refuses** (a link to a missing page, an unsafe link, a bad number), the panes
     are replaced by the refusal as a sentence: "The page can't be written yet: page \"index\"
     links to \"gone\", which doesn't exist." The Problems region is unaffected.
   - **Keyboard and copying:** each pane is focusable, its text can be selected with the keyboard
     and the pointer, and Ctrl/Cmd+C copies; Tab moves from HTML to CSS. Arrow keys move the caret;
     moving the caret onto another HTML line selects that line's element, as a click does.
   - **AccessKit:** each pane is a read-only multi-line text field labelled with its heading; the
     region says nothing else. Highlighting isn't conveyed by colour alone: the status line already
     names the selection, and the CSS pane's "no styles" line is text.
3. All new visible strings through `tr()`; the strings test's allowlist gains only what it must.

**Tests:**
- `crates/export/tests/map.rs`, on the slice site: in `index.html`, the `header` (`[0]`) is lines
  10–21 and the `h1` (`[1, 0]`) is line 23; the `h1`'s class is `title` and `.title` is lines
  74–76 of `style.css`; `.site-header` has two ranges, 51–59 and 96–101; the About page's header
  maps to class `site-header` too (one shared rule); an element with no class has no entry in
  `class`; `export` and `export_with_map` give identical files; the golden files are unchanged.
- `crates/ui/tests/code.rs` (the harness, accessibility check on): the two panes exist as read-only
  multi-line text fields with their labels; selecting the `h1` highlights HTML line 23 and CSS
  lines 74–76 (read from the region's state or the galley's background, whichever the code
  exposes; say which); selecting the footer (no class) shows "This element has no styles of its
  own."; clicking HTML line 23 selects `[1, 0]`; a site with a link to a missing page shows the
  refusal sentence; after a command that changes the site, the panes show the new text.

**Don't:** let the code be edited; add syntax colouring beyond a monospace font (later, and only
if it reaches the contrast rule in both themes); add crates; change the golden files.

**Done when:** `cargo xtask ci` passes and `git diff --stat crates/export/tests/golden` is empty;
the reviewer opens the slice site with `--select 1/0` and looks at the code view.

---

### WC-07i: pages, problems, site settings and area sizes · Sonnet (the `edit` and `export` changes reviewed by the strongest model) · **done** (`370a89b`)

Managing the site's pages, a Problems list that takes you to each problem, a Site settings dialog
(name, language, breakpoints), and the editor's areas sized by keyboard as well as by dragging,
remembered between runs. Two small additions to core crates make it possible; they're specified
exactly in items 1 and 2.

**May change:** `crates/edit/src/` and `crates/edit/tests/` (item 1 only); `crates/export/src/check.rs`
and `crates/export/tests/check.rs` (item 2 only); `crates/ui/` (new `src/site.rs` replacing what's
there if it fits, `src/pages.rs`, `src/problems.rs`, hooks in `app.rs`, `commands.rs`, `regions.rs`;
new tests); `apps/webcraft/src/` (item 7). Not the golden files, the model, style or preview.

**Read first:** `docs/editor.md` §4 to §6; the WC-07h follow-up under its heading; `crates/edit/src/`
(`AddPage`, `EditPage`, `RemovePage`, `MovePage`, the breakpoint commands, `EditError`);
`crates/export/src/check.rs`; `crates/ui/src/app.rs` (`pages`, `problems`, the panels in `ui`);
`crates/ui/src/layers.rs` (the image modal, as the pattern for dialogs); `apps/webcraft/src/prefs.rs`.

1. **`edit`: `Command::EditSite { name: String, lang: String }`.** Refused when the name is empty
   after trimming (`EditError::EmptySiteName`: "a site needs a name") or the language isn't a
   plausible BCP 47 tag: 2 to 35 characters, ASCII letters, digits and `-`, starting with a letter,
   no `--`, not starting or ending with `-` (`EditError::BadLanguage(lang)`: "\"{lang}\" isn't a
   language tag like en, fr-CA or zh-Hant"). Also refuse breakpoint ids that aren't `a-z`, `0-9`
   and `-`, non-empty, in `AddBreakpoint` (`EditError::BadBreakpointId(id)`): ids are kept in files
   and shown in the editor, so they get the page-slug rule. Tests for each, following
   `tests/refusals.rs` and `tests/commands.rs`.
2. **`export::check`: problems point at their element.** `SkippedHeading`, `EmptyLink` and
   `EmptyButton` gain `path: Vec<usize>` (the element's path on its page, as in `edit`), and
   `SeveralH1` gains `path` of the **second** `h1`. `NoMain` and `NoH1` stay page-only. `Display`
   doesn't change. Update `tests/check.rs` to the new fields (same expectations otherwise) and
   add one test that the paths are right on a small page.
3. **Pages region** (WAI-ARIA list box, as it is now, made complete):
   - Up/Down move the selection and open that page (`Document::set_page`); Home/End; the list is
     one focusable widget with the open page as its active option.
   - A **Site** menu (between Insert and View): "Add page…", "Rename page…", "Remove page",
     "Move page up", "Move page down", a separator, "Site settings…". Alt+Up/Down in the Pages
     list move the open page; Delete there removes it.
   - "Add page…" and "Rename page…" open a small modal with Title and Page name fields; the page
     name is suggested from the title as you type (lowercase, spaces and other characters to `-`,
     runs of `-` collapsed, trimmed) until you edit it yourself; under the field, a line says the
     file it makes ("about-us.html"). Add puts the page after the open one with an empty `main`,
     and opens it. A refusal from `edit` (bad or duplicate name, last page, a page still linked to)
     is shown in the modal or the status line as its sentence.
4. **Problems region:** a WAI-ARIA list of the problems, each a sentence that starts with the
   page's title ("About: the page has no main element." — reword `Display`'s page-first sentences
   in the UI, not in export). Up/Down and Enter, or a click, open the problem's page and select
   its element when it has one (else the page's first element). It updates after every command.
   With none: "No problems found." (as now).
5. **Site settings dialog** (modal): Name and Language fields; a Breakpoints table, smallest first,
   each row an id and a "From N px" number field, with Remove; an "Add breakpoint" row (id, width).
   Each change is its own command, applied on Enter or when the field loses focus; refusals (an id
   in use, a bad id, a breakpoint still overridden by an element, a bad language) are shown under
   the field they're about. Close with Esc or a Close button. Changing a breakpoint's width moves
   its mark on the canvas ruler at once.
6. **Area sizes without dragging** (the house rules: nothing drag-only). In the View menu, "Larger"
   and "Smaller" for the left area (Pages and Layers), the right area (Properties) and the bottom
   area (Code and Problems), 40 px a step, within each panel's limits; check that egui's panel
   resize handles answer AccessKit `Increment`/`Decrement` (test it) and add them if not. Default
   bottom height 260 (from 170).
7. **Remembered sizes:** the app saves the three sizes in `Prefs` (`craft-settings`) when they
   change and restores them at start-up; `App` exposes `area_sizes()` and `set_area_sizes(..)` for
   that. Missing or out-of-range values fall back to the defaults.
8. All new visible strings through `tr()`.

**Tests:** in `edit` and `export` as items 1 and 2 say. In `crates/ui/tests/` (the harness,
accessibility check on), on the slice site: Down in Pages opens About; Site → Add page… with title
"About us" suggests `about-us`, Add opens the new page with an empty `main`; Rename of About to
`about-us` keeps the menu's link working (the link now says `about-us`); Remove of About is refused
with the linked sentence; a problem's Enter opens its page and selects the element (build a page
with an empty link); the Site settings dialog renames the site (the title bar follows) and refuses
`english` as a language; adding a breakpoint `tablet` at 600 puts a mark on the ruler; View →
Bottom larger makes the bottom area 40 px taller; the app crate's prefs test covers sizes.

**Don't:** let these dialogs edit page content; add crates; change what export writes.

**Done when:** `cargo xtask ci` passes and the golden files are unchanged; the reviewer opens the
slice site, adds and renames a page, opens Site settings, and looks.

### WC-07j: drawn elements in the core crates (model, style, reflow, edit, export, preview) · Sonnet (every line outside tests reviewed by the strongest model) · **done** (`877ad09`)

The first half of `docs/editor.md` §8: what a drawn, not-yet-laid-out container is in the model and
in every crate that reads the model, and the commands that draw, move, re-draw and accept a reflow
proposal. No interface: the Draw tool, the Lay out overlay and the Properties fields are WC-07k,
briefed when this lands. Split from one WC-07j because this half changes six core crates and the
file format, and is reviewed line by line, while the other half is interface work like 07e–07i.

**May change:** `crates/model/src/` and `tests/` (items 1, 2); `crates/style/src/` (item 3);
`crates/reflow/src/lib.rs` (item 4, the `Rect` type only); `crates/edit/` (item 5, and its
`Cargo.toml` to depend on `webcraft-reflow`); `crates/export/src/lib.rs`, `src/check.rs` and their
tests (item 6); `crates/preview/` (item 7); `crates/ui/` only where a new enum variant must be
matched to compile (no new behaviour: `Free` shows as "Drawn (not laid out)" where layouts are
named, and nothing offers it yet). Not the golden files, `Cargo.lock` beyond the new path
dependency, or the apps.

**Read first:** `docs/editor.md` §6 and §8; `docs/reflow.md` §2, §4 (the image rule), §9, §10;
`crates/model/src/lib.rs` (`Element`, `Layout`, `Overrides`) and `src/file.rs`; `crates/style`
(`resolve`, `effective_layout`); `crates/reflow/src/lib.rs` (`Rect`, `Proposal`, `Item`,
`MAX_DEPTH`); `crates/edit/src/apply.rs` (`validate`, `perform`, how `Move` and `Duplicate` find
and change parents); `crates/export/src/lib.rs` (`ExportError`, where pages are walked) and
`check.rs`; `crates/preview/src/lib.rs` (`taffy_style`, `element`).

1. **Model.** `Layout::Free`: "drawn, not laid out yet", serialised as `{"type": "free"}` like the
   other variants. `pub struct Rect { x, y, w, h: f64 }` (serde, camelCase), the drawn rectangle
   in CSS pixels from the parent's content box's top-left corner. `Element` gains
   `drawn: Option<Rect>`, `#[serde(default, skip_serializing_if = "Option::is_none")]`, so files
   without drawings are byte-for-byte as before; `Element::new` sets `None`.
   **The rule** (one place, `pub fn drawing_ok(site) -> Result<(), DrawingError>` in model, used by
   `file` and by `edit`'s tests): a child has `drawn` exactly when its parent's layout is `Free`;
   every drawn rectangle is finite, with `w` and `h` above 0 and every value within ±100 000;
   `Free` never appears in an `Overrides`, and an element whose layout is `Free` has no layout
   overrides. `DrawingError` names the page and element in a sentence ("\"Card\" on page \"index\"
   is drawn but its parent isn't a drawing").
2. **The file.** `file::read` refuses a site that breaks the rule (`FileError::BadDrawing(sentence)`),
   after the JSON is read and before the site is returned; `file::write` refuses the same as
   `WouldNotReopen`. `VERSION` stays 1: no WebCraft file exists outside this repository yet, and a
   file with no drawing is unchanged. Say this in a comment beside `VERSION`. Tests: a round trip
   of a site with a `Free` element; each way of breaking the rule is refused with its sentence; a
   file written before this change reads the same.
3. **Style.** `resolve` maps `Free` to `Display::Free` with no padding; sizes resolve as for
   `Flow`. Nothing else in `style` changes.
4. **Reflow uses the model's `Rect`.** Delete reflow's own `Rect` and `pub use webcraft_model::Rect`
   in its place, so there is one rectangle type (`AGENTS.md`: one way to do each thing). Reflow's
   tests compile unchanged; if a test builds `Rect { .. }` it still does.
5. **Edit.**
   - `Command::Unlayout { path, rects: Vec<Rect> }` makes an element `Free` and gives its children,
     in order, these drawn rectangles (the editor passes their boxes from the preview, so you can
     rearrange and lay out again). Refused when `rects.len()` isn't the number of children
     (`EditError::WrongCount`), a rectangle breaks the rule (`EditError::BadRect`), or the element
     has layout overrides (`EditError::HasLayoutOverrides(breakpoint)`: "clear its layout at
     \"wide\" first").
   - `SetLayout` with `Free`, and `SetOverride` with a `Free` layout, are refused
     (`EditError::FreeNeedsRects`, `EditError::FreeAtBreakpoint`). `SetLayout` from `Free` to any
     other layout clears the children's `drawn` in the same command.
   - `Command::SetDrawn { path, rect }` moves or resizes a drawn child. Refused when the parent
     isn't `Free` (`EditError::NotDrawn`) or the rectangle breaks the rule.
   - `Command::Draw { parent, rect }` adds a `div` named "Box" (then "Box 2", … , the first free
     name among its siblings) at the end of a `Free` parent, drawn at `rect`. Refused as `SetDrawn`.
   - `Add`, `Duplicate` and `Move` keep the rule without new arguments: an element arriving in a
     `Free` parent is drawn below its lowest sibling (`x` 0, `y` the largest `y + h` plus 16, or 0
     with no siblings; `w` 160, `h` 48; a duplicate keeps its original's `w` and `h`); one leaving
     a `Free` parent loses `drawn`. Undo restores both, as it does everything.
   - `Command::ApplyProposal { path, proposal: webcraft_reflow::Proposal }` replaces a `Free`
     element's drawing with the proposal, as one command: the element's layout becomes
     `proposal.layout`; its children are rebuilt in `items` order; an `Item::Child` keeps its
     element with the item's `width` and `height`, except an image's width, which becomes
     `Max(drawn width)` (`docs/reflow.md` §4); an `Item::Group` becomes a new `div` with the
     group's name, layout, width and height, holding its own items the same way; every `drawn` is
     cleared. Refused, changing nothing, when the element isn't `Free` (`EditError::NotDrawn`) or
     the proposal doesn't use each child index exactly once, or nests deeper than
     `webcraft_reflow::MAX_DEPTH` (`EditError::StaleProposal`: "the drawing changed since this
     proposal was made; lay it out again").
   - Tests in `tests/commands.rs` and `tests/refusals.rs`: each command and each refusal; after
     every successful command in those tests, `model::drawing_ok` holds; `ApplyProposal` with a
     proposal from `reflow::propose` on three drawn boxes in a row gives a row `Stack` in the
     drawn order with `drawn` cleared; with a cut, gives the new group `div`s; an image child gets
     `Max`; undo after it gives back the drawing exactly.
6. **Export and check.** Export refuses a site with any `Free` element or any `drawn` rectangle,
   naming the first: `ExportError::NotLaidOut { page, element }` ("\"Hero\" on page \"index\" is
   drawn but not laid out yet; use Lay out on it first"). `check` adds
   `Problem::NotLaidOut { page, path }` ("page \"index\" has a drawing that isn't laid out yet"),
   one per `Free` element, with its path, so the Problems list can take you there. The code view
   already shows export's refusal as its sentence; check that it does with a `Free` element and
   say so in the report. Golden files unchanged.
7. **Preview.** A `Free` element is a block whose children are placed at their drawn rectangles:
   in taffy, `position: absolute` children with `inset` left and top from `drawn.x`/`drawn.y` and
   size `drawn.w` × `drawn.h`; the element's own height, when it is `Auto`, is at least the largest
   `y + h` of its children (taffy doesn't grow a block for absolute children; set `min_size`).
   Text inside drawn children is laid out in their rectangle as everywhere else. Test in
   `tests/layout.rs`: three drawn boxes come back at their rectangles (offset by the parent's
   position), and the parent's height covers the lowest.

**Don't:** add interface beyond what compiles; change what export writes for sites without a
drawing; touch the golden files; add crates other than the `webcraft-reflow` path dependency in
`edit` (which `docs/editor.md` §2 already lists).

**Done when:** `cargo xtask ci` passes; golden files unchanged; the reviewer has read every changed
line outside tests, opened the slice site in the editor (nothing looks different) and round-tripped
a file with a drawing through `webcraft` save and open.

### WC-07k: drawing and Lay out in the editor · Sonnet (the `edit` change reviewed by the strongest model) · **done** (`17baed7`)

The second half of `docs/editor.md` §8, on top of WC-07j's commands: turn an element into a
drawing, draw boxes in it, move and resize them, and lay it out from reflow's proposal. Everything
done by dragging can also be done from the keyboard and from fields (house rules: nothing
drag-only).

**May change:** `crates/edit/src/` and `tests/` (item 1 only); `crates/ui/` (new `src/drawing.rs`
for the drawing tools and `src/layout_dialog.rs` for Lay out, hooks in `canvas.rs`,
`properties.rs`, `app.rs`, `commands.rs`; new tests in `tests/drawing.rs`). Not the model, style,
reflow, export, preview, the golden files or `Cargo.lock`.

**Read first:** `docs/editor.md` §5 and §8; `docs/reflow.md` §4 and §6 (what the notes mean);
`crates/edit/src/apply.rs` (`typing_of`, `below`, the WC-07j commands); `crates/reflow/src/lib.rs`
(`propose`, `Proposal`, `Item`, `Note`, `CantTell`); `crates/ui/src/canvas.rs` (`surface`,
`publish`, `handle` for a drag with a keyboard twin); `crates/ui/src/properties.rs`
(`layout_group`, how fields send commands with a `group`); `crates/ui/src/site.rs` (the dialog
pattern from WC-07i).

1. **`edit`: drawing moves are one undo step per gesture.** `SetDrawn` gains `group: Option<u64>`,
   and `typing_of` merges consecutive `SetDrawn`s of the same element with the same group, as it
   does `SetText`. Make `below` public as `next_drawn_rect(siblings, w, h) -> Rect` so the editor
   proposes the same place `Add` uses (one rule, not two). Tests: three `SetDrawn` with one group
   undo in one step; with different groups, in three.
2. **Making a drawing.** Properties' layout radios offer "Drawn (not laid out)" (WC-07j listed it
   only when already drawn). Choosing it sends `Unlayout` with each child's box from the preview,
   relative to the element's content box, so the page looks the same and you can rearrange from
   there. Offered only under "All widths"; a refusal (layout at a breakpoint) shows its sentence in
   the status line. Leaving it by another radio is `SetLayout`, which drops the drawing; the
   status line says so ("The drawing was replaced by a column.").
3. **Seeing a drawing.** On the canvas a `Free` element has a dashed outline and, at its top left,
   the label "Not laid out yet"; its children draw at their rectangles as the preview places them.
   Each drawn child's canvas node gets a description "Drawn at x, y, w × h px".
4. **Drawing a box.** With a `Free` element (or a child of one) selected, dragging on the canvas
   inside that element where no child is draws a rectangle; on release, `Draw` with the rectangle
   in the element's coordinates (divided by the canvas scale, rounded to whole pixels). A drag
   under 8 px is a click (selects, as now). Without dragging: Insert → "Box…" (enabled under the
   same selection) opens a dialog with X, Y, Width and Height fields, filled with
   `next_drawn_rect(.., 160, 48)`; Add sends `Draw`, refusals show under the fields.
5. **Moving and resizing.** A selected drawn child: dragging inside it moves it, dragging its
   bottom-right handle resizes it, both sending `SetDrawn` every frame with one group per drag (so
   the page reflows as you drag, and undo takes the whole drag back). With the keyboard on the
   canvas: arrows move 1 px, Shift+arrows 10 px, Alt+arrows resize (right and down grow), one group
   per run of keys on one element; the status line says where it is ("Box 2: 16, 90, 200 × 48 px").
   Properties shows a "Drawn at" group for a drawn child with X, Y, Width and Height fields
   (`SetDrawn`, a group per focus of a field, like the other fields).
6. **Lay out.** A `Free` element shows a "Lay out…" button in Properties, and Edit → "Lay out
   drawing…" (Ctrl+L, enabled when the selection is a `Free` element) does the same. It runs
   `reflow::propose` with the element's content size from the preview and its children's drawn
   rectangles, and opens the Lay out dialog (modal, the WC-07i dialog pattern):
   - **A proposal:** one sentence for the layout ("A column, 24 px apart, 16 px padding, items
     stretched." / "A row …" / "A grid of 3 columns, 16 px apart." / "Normal flow."); the new
     groups by name ("New groups: Row 1, Row 2."); each note as a sentence (below). Behind the
     dialog the canvas shows the page as Accept would leave it: apply `ApplyProposal` to a clone
     of the document and lay the clone out with the preview (no second layout code), new groups
     outlined dashed with their names. Accept (Enter) sends `ApplyProposal`; Cancel (Esc) leaves
     everything as it was and returns focus where it was. The status line says what happened.
   - **Can't tell:** the reason as a sentence, and "Select" selects the elements it names (the
     first of an overlapping pair, both named in the sentence). Close returns focus.
   - **Sentences** (through `tr()`): `UnevenGaps` "The gaps were uneven: 20, 20 and 36 px. They'll
     all be 24 px." (the gap from the proposal); `MixedAlignment` "The boxes don't line up on one
     edge, so they'll line up at the start."; `Reordered` "The reading order will be Title, Hero,
     Intro, not the order they were drawn in." (names in the new order); `FixedColumns` "The grid's
     columns keep the widths they were drawn at."; `RowGapDiffers` "Rows were 30 px apart and
     columns 16 px; both will be 16 px." `Overlap` "Hero and Intro overlap. Move them apart and lay
     out again."; `Tangled` "These boxes interlock, so they aren't a row, a column or a grid. Move
     them so they line up, or group some first."; `TooMany` "A drawing can lay out at most 500
     boxes."; `BadRect` "Hero's drawn size can't be used." Check each against what reflow does
     before using it (`docs/reflow.md`); where reflow does something else, say what it does.
7. All new visible strings through `tr()`; new menu items in the strings test's allowlist where
   needed.

**Tests** (`crates/ui/tests/drawing.rs`, harness, accessibility check on, on the slice site):
choosing "Drawn (not laid out)" on About's `main` gives each child a rectangle equal to its box
and the canvas items don't move; a drag inside it draws "Box" at the dragged rectangle; Insert →
Box… with fields draws one where the fields say, and refuses width 0 under the field; Right moves
the selected box 1 px, Shift+Right 10 px, Alt+Down makes it 1 px taller, and one Undo takes a run
of them back; the "Drawn at" X field moves it; three boxes drawn in a row, Lay out shows "A row"
and Accept makes a row `Stack` with `drawn` cleared, and one Undo brings the drawing back; Cancel
changes nothing; two overlapping boxes give the Overlap sentence and Select selects the first;
uneven gaps give the UnevenGaps sentence; the dialog takes focus and Esc returns it.

**Don't:** draw a layout overlay of lines and gaps by hand (the preview of the clone is the
overlay); add a second rule for where a new box goes; let Lay out or the box dialog edit anything
but the drawing; change what export writes.

**Done when:** `cargo xtask ci` passes; the golden files are unchanged; the reviewer, in the real
editor, makes About's `main` a drawing, draws three boxes in a row, moves one by keyboard, lays
it out and accepts, undoes, and looks.

### WC-07l: sizes after Lay out, and what "Fill up to" means · Sonnet (every line outside tests reviewed by the strongest model) · **done** (`66ff70b`; along a row it is `RowMax`, `flex: 0 1 <n>px`, not the `flex: 1 1 0` item 1 asked for, which left boxes 0 wide)

Found in WC-07k's review. Three boxes drawn in a row and an image drawn 375 px wide were laid out;
afterwards the boxes were 0 px tall and the image was 150 px wide. Two causes:

- **Empty elements hug nothing.** Reflow gives a child `Auto` (natural size) unless it spans the
  container (`docs/reflow.md` §4), and an element with no text and no children has no natural
  size. Reflow doesn't see content, so, like the image rule, the fix belongs where the proposal is
  applied (`edit`'s `rebuild`).
- **"Fill up to" (`Length::Max`) doesn't always fill.** The model says `Max(n)` is "fill the
  parent up to n px", but `style` resolves it to `max-width` alone. That fills only where the
  browser stretches the element anyway: a block in normal flow, a grid cell, a column whose items
  stretch. An image (a replaced element) never stretches, and neither does an item along a row's
  main axis or across a column whose items are aligned to the start, centre or end. There it is
  only a cap, and the element keeps its natural size (the preview's 150 px placeholder for an
  image with no file, or 0 for an empty box).

**May change:** `crates/style/src/` and `tests/`; `crates/export/src/lib.rs` (where sizes are
written) and `tests/` (not `tests/golden/`); `crates/preview/src/` and `tests/`;
`crates/edit/src/apply.rs` (`rebuild` only) and `tests/commands.rs`; `crates/ui/` only where the
new `Size` variants must be matched to compile.

**Read first:** `docs/reflow.md` §4 (sizes, and the image rule); `docs/editor.md` §8;
`crates/style/src/lib.rs` (`Size`, `resolve`, `size`); `crates/export/src/lib.rs` (`size_decl`,
`decls`, where `resolve` is called); `crates/preview/src/lib.rs` (`taffy_style`, the `Size` match);
`crates/edit/src/apply.rs` (`rebuild`).

1. **`style`: one meaning for "Fill up to", on the width.** `resolve` takes one more argument,
   `replaced: bool` (true for `Tag::Img`; callers pass it from the tag). A width of `Max(n)`
   resolves to:
   - `Size::GrowMax(n)` along a row's main axis (`flex: 1 1 0; max-width: n`);
   - `Size::FullMax(n)` (`width: 100%; max-width: n`) for a replaced element anywhere else, and
     for any element across a column whose cross alignment isn't `Stretch`;
   - `Size::Max(n)` (`max-width: n`, as now) everywhere else: a block in flow, a grid cell, a
     column that stretches. The golden files use only this case, so they don't change.
   Heights keep today's meaning (`max-height` alone); say so in the doc comment, as a known limit.
   Name the three cases in `Size`'s doc comments.
2. **Export and preview write it.** Export: `GrowMax` as `flex: 1 1 0` and `max-width`, `FullMax`
   as `width: 100%` and `max-width`, in that order, through `size_decl`. Preview: the same in taffy
   (`flex_grow`/`flex_shrink`/`flex_basis` and `max_size`; `size` 100% and `max_size`). Tests:
   export a row with a `Max(200)` child, a column with cross `Start` and a `Max(300)` paragraph,
   and an image with `Max(375)` in flow, asserting the CSS; the preview lays each out filling up
   to the cap (an image at 375 in a 600 px page, at 300 in a 300 px one).
3. **`edit`: empty elements keep their drawn size.** In `rebuild`, a child with no text and no
   children (and not an image) gets width `Max(drawn w)` unless the proposal gave `Fill`, and
   height `Px(drawn h)` unless the proposal gave `Fill`. Images keep today's rule (`Max(drawn w)`,
   height as proposed). Test in `tests/commands.rs`: three empty boxes in a row, laid out, have
   `Max(100)` widths and `Px(48)` heights; a box with text keeps the proposal's sizes.
4. **The example from the review, end to end.** In `crates/ui/tests/drawing.rs` or
   `crates/edit/tests/commands.rs` (whichever already builds a proposal from drawn rectangles):
   a 375 px drawing with an image drawn at 0, 38, 375 × 100 and three 100 × 48 boxes in a row
   below; after Lay out and Accept, the preview at 375 px places the image 375 px wide and each box
   48 px tall.

**Don't:** change what export writes for sizes that aren't `Max`; touch the golden files; change
reflow (it doesn't see content, by design); give heights the new meaning.

**Done when:** `cargo xtask ci` passes; the golden files are unchanged; the reviewer repeats
WC-07k's check in the real editor (About made a drawing, three boxes in a row, Lay out, Accept)
and sees the boxes and the image at their drawn sizes.

---

### WC-08: opening HTML and CSS · design · **done** (the RFC still waits on Nova's go) (`docs/design.md` §10; waits on Nova's choice there)

Opening exported sites (and later hand-written ones) into the model, through a model-free tree
and stylesheet reader proposed to craft-libs (`docs/upstream/craft-html-tree-and-css.md`, a draft,
not posted). Nova chose "build here, post later" (11-19): the reader is built here first, the RFC posted on
her go.

### WC-08a: the element tree (`crates/htmlread`, feature-shaped for craft-html) · Sonnet (reviewed by the strongest model) · **done** (`ffeeaec`)

**May change:** new `crates/htmlread/` (its `Cargo.toml`, `src/`, `tests/`, a short `README.md`
saying it waits to move to craft-html and citing the RFC); the root `Cargo.toml` (workspace member
and dependency entry); `AGENTS.md`'s crate table (one row). Nothing else.

**Read first:** `docs/design.md` §10; `docs/upstream/craft-html-tree-and-css.md`; craft-html at the
pinned revision: `src/lex.rs` (the `Lexer`, `Options`, `Limits`, `Token`) and `src/doc/builder.rs`
(its open-element stack, `closes_p`, `close_implicitly`, `close_head_for_start`, `MAX_STACK`): the
rules to follow, not code to call (that module is crate-private and tied to `craft-flow`).

1. **API.** `pub fn parse(html: &str, limits: Limits) -> Tree`; `Tree { children: Vec<Node> }`;
   `Node::Element(Element { name: String /* lowercase */, attrs: Vec<(String, String)> /*
   unescaped */, children: Vec<Node> })`, `Node::Text(String) /* unescaped */`; `Limits { depth,
   nodes }` with defaults 256 and 1 000 000; `Tree::truncated: bool` when a cap was hit. Built on
   `craft_html::Lexer` (dropping `script`, `style` kept as an element with its text), and
   `craft_html::unescape`/`unescape_attr`.
2. **Tree rules.** Void elements (`area`, `base`, `br`, `col`, `embed`, `hr`, `img`, `input`,
   `link`, `meta`, `source`, `track`, `wbr`) never take children; an end tag closes up to the
   nearest open element of that name, or is ignored when there is none; a start tag implicitly
   closes an open `p` for the block elements HTML lists, an open `li` for `li`, `dt`/`dd` for each
   other, `tr`/`td`/`th` and `option` as HTML does, and an omitted `</head>` for body content;
   `html`, `head` and `body` are kept when present and not invented when absent. Whitespace-only
   text between block elements is dropped; other text is kept as written.
3. **Hostile input.** No panics on any input (a proptest of arbitrary strings), linear time (a test
   of 100 000 nested `div`s finishes under the depth cap with `truncated`), and the crate root
   denies `unwrap`, `expect`, `panic`, `todo`, `unimplemented`, `unreachable` like the others.
4. **Tests.** Every file in `crates/export/tests/golden/` parses to a tree whose element names, in
   order, match the tags the exporter wrote; the implicit-close cases one by one; caps.

**Don't:** depend on any WebCraft crate; read CSS (WC-08b); add dependencies other than
`craft-html` (already pinned) and `proptest` for tests.

**Done when:** `cargo xtask ci` passes; the reviewer reads the crate as a craft-libs maintainer
would.

### WC-08b: stylesheets and the cascade (`crates/htmlread`, shaped for craft-html's `css` feature) · Sonnet (reviewed by the strongest model) · **done** (`3ab357d`)

The second model-free layer of `docs/design.md` §10: read a stylesheet, and say which declarations
each element of a WC-08a tree ends up with at a width and in light or dark mode. Inheritance and
what a property means stay the caller's; this layer only matches and orders.

**May change:** `crates/htmlread/` (new `src/css.rs` as a public module, `tests/css.rs`,
`tests/cascade.rs`, the README and crate docs); its `AGENTS.md` row. Nothing else.

**Read first:** `docs/design.md` §10; `docs/upstream/craft-html-tree-and-css.md` (the API sketch:
keep to it, or change the draft in the same commit and say why); WC-08a's `src/lib.rs` (the tree,
`Limits`, the style of docs and caps to match); craft-html at the pinned revision,
`src/doc/builder.rs` (`parse_sheet`, `simple_selector`, `decls`, `Rule`, the `MAX_*` caps) and
`src/doc/css.rs` (`strip_important`, `css_unescape`): rules to follow, not code to call (crate-private,
tied to `craft-flow`); `crates/export/tests/golden/style.css` (what WebCraft writes: the first thing
this must read exactly).

1. **Reading a sheet.** `css::Sheet::parse(css: &str, limits: CssLimits) -> Sheet`, never failing.
   - Comments removed; strings (`"…"`, `'…'`) and escapes respected, so a `{`, `}` or `;` inside
     one never ends a block or a declaration.
   - `Sheet { rules: Vec<Rule>, skipped: Vec<Skipped> }`; `Rule { selectors: Vec<Selector>, decls:
     Vec<Decl>, media: Media }` in source order; `Decl { name /* lower case */, value /* trimmed */,
     important: bool }` with `!important` taken off the value.
   - `Selector`: an optional type (`p`, or `*`), classes (`.note.wide`), and `:root`; selector lists
     split on top-level commas. Anything else in a selector (ids, attributes, pseudo-classes other
     than `:root`, pseudo-elements, combinators) skips that selector, with the selector text in
     `skipped` and the reason ("pseudo-element", "combinator", …); the rest of its list still
     applies.
   - `Media::{All, MinWidth(f64), Dark, MinWidthDark(f64)}`: top-level rules are `All`;
     `@media (min-width: Npx)` (also with `screen and`), `@media (prefers-color-scheme: dark)`, and
     both joined by `and`. Other at-rules and media queries are skipped whole and listed;
     `@media` doesn't nest further.
   - `CssLimits { rules: 10 000, decls_per_rule: 512, selectors_per_rule: 256, value_len: 64 KiB,
     var_depth: 32 }` (defaults, following craft-html's caps); hitting one stops reading and sets
     `Sheet::truncated`.
2. **Where sheets come from.** `css::style_text(&Tree) -> String` (the text of every `style`
   element, in order) and `css::stylesheet_links(&Tree) -> Vec<String>` (the `href` of every
   `link rel="stylesheet"`, for the caller to read); `css::inline(&Element) -> Vec<Decl>` (its
   `style` attribute, read as one block of declarations).
3. **The cascade.** `Sheet::cascade(&self, tree: &Tree, at: At) -> Vec<Declared>` with
   `At { width: f64, dark: bool }`, one `Declared` per element in `Tree::elements()` order:
   `Declared { decls: Vec<Decl> }`, one per property, the winner by importance, then specificity
   (`:root` and each class 10, a type 1, `*` 0), then source order, with the element's `style`
   attribute after all rules (and `!important` in rules beating it). A rule applies when its media
   applies at `at` (`MinWidth(n)` when `width >= n`, `Dark` when `dark`). Element matching is by
   lower-case type and exact class names from the `class` attribute (split on ASCII whitespace,
   at most 32 looked at).
4. **Custom properties and `var()`.** Custom properties (`--name`, case kept) declared on `:root`
   rules that apply at `at`, cascaded like any declaration, are substituted into every value's
   `var(--name)` and `var(--name, fallback)` (nested `var()` in a fallback too), up to `var_depth`;
   a missing one with no fallback, or a cycle, leaves the declaration out and lists it in
   `Sheet::cascade`'s companion `Unresolved` list (`(element index, property, reason)`). Custom
   properties on other elements are kept as declarations but not substituted (listed once as
   unsupported). Returns `(Vec<Declared>, Vec<Unresolved>)`.
5. **Hostile input.** Never panics (proptests on arbitrary text and on brace and quote soup), work
   bounded by the caps (a sheet of 10 000 rules against a tree of 10 000 elements finishes; index
   rules by first class and by type as craft-html does, so matching isn't rules × elements in the
   common case), no recursion over anything input-sized (`var()` substitution counts its depth).
6. **Tests.**
   - `tests/css.rs`: reading the golden `style.css` gives the rules in order with their media, and
     `skipped` holds exactly `*::before` and `*::after` as pseudo-elements; each selector kind and
     its skip reason; strings and comments; `!important`; each media form; caps.
   - `tests/cascade.rs`: the golden `index.html` with the golden sheet: at 375 px the header has
     `display: flex` and `flex-direction: column`, at 1024 px `row` (the breakpoint rule wins by
     order); `body, h1, …` lists match each; specificity and source order cases; the `style`
     attribute and `!important`; a page whose `:root` has `--brand` and a dark block resolves a
     `var(--brand)` background to the light value, and with `dark: true` to the dark one; a fallback;
     a cycle is reported.

**Don't:** compute inherited or initial values, parse what values mean (lengths, colours: that is
WebCraft's importer, WC-08c), depend on any WebCraft crate, add dependencies, or post anything.

**Done when:** `cargo xtask ci` passes; the reviewer reads `src/css.rs` as a craft-libs maintainer
would, and the RFC draft still matches the API.

### WC-08c: the importer, and export read back (`crates/import`) · Sonnet (every line outside tests reviewed by the strongest model) · **done** (`83bc703`)

`docs/design.md` §10's importer: HTML files and a stylesheet in, a `Site` and an `ImportReport`
out, through `webcraft-htmlread`. The bar is exact: any site WebCraft exports reads back as the
same site, but for the names export doesn't write. Hand-written pages read as far as the model
goes, and the report lists the rest.

**May change:** new `crates/import/` (`webcraft-import`: `Cargo.toml`, `src/`, `tests/`);
`crates/export/src/lib.rs` (item 2 only) and `tests/`; `crates/style/src/lib.rs` (item 3 only) and
`tests/`; the root `Cargo.toml` (workspace entry) and `Cargo.lock` (the new crate only);
`AGENTS.md`'s crate table. Not htmlread, model, edit, preview, the UI or the golden files.

**Read first:** `docs/design.md` §2, §4, §9 and §10; `crates/htmlread/src/lib.rs` and `src/css.rs`
(the tree, `Sheet`, `cascade`, `At`, `Unresolved`); `crates/export/src/lib.rs` (the base
stylesheet in `finish`, `css()`, `size_decl`, `padding_decl`, `gap_decl`, `align_value`,
`initial()`, how breakpoints write differences, `Css::paint`, class names from `class_stem`);
`crates/style/src/lib.rs` (`resolve`, `size`, `Size`, `Display`); the model's `Tag`, `Href`,
`Alt`, `Layout`, `Length`, `Style`, `Paint`, `Token`, `Theme`, `Breakpoint`, `Overrides`.

1. **API.** `webcraft_import::import(pages: &[(String /* file name */, String /* html */)],
   css: &str) -> (Site, ImportReport)`, never failing; `ImportReport { items: Vec<NotKept> }`,
   `NotKept { page: String, path: Vec<usize> /* empty: the page or the sheet */, what: String,
   why: String }` (sentences, e.g. "the `em` inside \"Intro\"", "inline elements aren't in the model
   yet"). Page slugs from file names (`about.html` → `about`; names that aren't page names are
   reported and the file skipped); `index` first, then by name; titles from `title`; `lang` from
   the first page's `html`; the site name from `index`'s title (the caller may rename).
2. **`export::read_decls`** (beside `css()`; the inverse of it and of `size_decl`, `padding_decl`,
   `gap_decl`, `align_value`): a slice of declarations (name, value) and the element's parent
   layout to `Result<Resolved, Vec<String>>`, the error listing each declaration it couldn't read.
   It reads every form export writes (`display`, `flex-direction`, `flex-wrap`, `gap`, one-, two-
   and four-value `padding`, `justify-content`, `align-items`, `grid-template-columns` of `Npx`,
   `minmax(0, Nfr)` and `Nfr`, `width`, `height`, `max-width`, `max-height`, `flex`), and treats the
   values `initial()` writes and CSS's own defaults (`auto`, `none`, `normal`, `0 1 auto`, `row`,
   `nowrap`, `initial`, `revert`) as not set. Units other than `px` (and `0`) are refused with the
   value named.
3. **`style::unresolve`** (beside `resolve`): a `Resolved` and the parent's layout to
   `(Layout, Length, Length)`, the inverse of `resolve` and `size` including WC-07l's `RowMax` and
   `FullMax`; `Err` naming the size when it isn't one `resolve` makes in that place (a
   `flex: 1 1 0` outside a row, say). Unit tests in `style`: `unresolve(resolve(x)) == x` for every
   layout and length in every parent.
4. **Elements.** Tag names to `Tag` (`h1`–`h6` to `Heading`, `a` with `href` to `A` with an
   `Href::Page` when it names one of the files read, `Href::Address` otherwise, refusing what
   export refuses; `img` with `src` and `alt`, an empty `alt` decorative, a missing one reported
   and decorative). The `body`'s children are the page's elements. `html`, `head`, `body` are
   structure, not elements. Unknown tags and inline elements (`em`, `strong`, `span`, `br`, …) are
   reported, and their text and children kept in their place in the parent. An element's text is
   the text before its first child element; text after or between children is reported.
5. **Styles.** Each element's declarations come from `Sheet::cascade`, read at the base width (0)
   and at each `min-width` the sheet uses. Rules that are WebCraft's base stylesheet (those `finish`
   writes before `:root`, matched by selector and declarations exactly) are left out first, so they
   aren't read as the designer's. At the base width: `read_decls` and `unresolve` give the element's
   layout, width and height; `background-color` and `color` give paints (`#hex` through
   `Colour::parse`, `var(--id)` to `Paint::Token`); `font-size` in `rem` gives px (× 16).
   Other properties are reported. At each `min-width` N: a breakpoint `from-N` (`min_width` N) and,
   where an element's layout or width differs from the width below, an override; any other
   difference is reported.
6. **Colours.** `:root` custom properties holding colours become tokens (id from the property, name
   the same), dark values from the dark block; `color-scheme` is read but not kept (the model
   derives it); the `body` rule's `background-color` and `color` become the theme. Custom
   properties that aren't colours are reported.
7. **Names.** Layer names from the element's first class: `site-header` → "Site header", and the
   `-2` suffix export adds to a taken class is dropped. Elements without a class have no name.
8. **Hostile input.** Never panics; `htmlread`'s limits and its `truncated` and `Unresolved`
   become report items; no recursion over input depth (walk with a stack).
9. **Tests.**
   - The golden pages and stylesheet import to the test site (`crates/export/tests/` builds it)
     with an empty report, comparing all but element names, breakpoint ids and token names.
   - **Round trip, a property test:** a strategy for sites (pages of nested supported elements
     with text, every layout and length in every parent, padding, gaps, alignments, grids,
     colours as hex and tokens with and without dark values, a theme, breakpoints with layout and
     width overrides; at most a few pages of a few dozen elements) is exported and imported, and
     the result equals the site but for element names, breakpoint ids and token names, with an
     empty report.
   - Hand-written cases, each with its report item: an `em` in a paragraph, text after a child, a
     `margin`, an `em` unit, an unknown tag, a missing `alt`, a link to a missing page, a type rule
     that isn't WebCraft's base (`h2 { color: red }`), a sheet over the limits.

**Don't:** change what export writes or the golden files; read inline styling into the model
(that's a model change for later); guess at what the report could list instead.

**Done when:** `cargo xtask ci` passes; the property test has run its default cases; the reviewer
reads every line outside tests, and exports the test site, imports it, and diffs the two.

**Found by WC-08c's round trip** (things export writes that can't be read back as the same site;
each is in `crates/import/tests/limits.rs`). Most are harmless: a stack's `main: Stretch` and
`cross: SpaceBetween` write nothing, as `Start` and `Stretch` do; `Href::Url("x.html")` reads as a
page link; `Alt::Text("")` reads as decorative; page order, unused tokens, breakpoints that change
nothing and text whitespace aren't in the files. Three are worth a brief:
- **A `p`, heading or `li` holding a block element** is written, and is invalid HTML: browsers
  close the `p` first. The model or `edit` should refuse it: WC-10 (**done** in WC-10a).
- **Font sizes** are rounded to four places of `rem`, so 12.5 px reads back as 12.5008.
- **A page with an empty title** is written with the site's name; the site name has no other place
  in the files.

### WC-10: what each element may hold · found by WC-08c's round trip

Nothing says what an element may contain, so WebCraft can write HTML that browsers rebuild into
another page: a `div` in a `p` (the `p` closes first), a `div` straight in a `ul`, a `tr` outside a
table. "The output is the product" and "invalid states unrepresentable" (`AGENTS.md`) both say the
model should refuse these. HTML's content model, for the tags the model has, is the rule.

### WC-10a: content rules in the core crates · Sonnet (every line outside tests reviewed by the strongest model) · **done** (`3f58b15`)

**May change:** `crates/model/` (new `src/content.rs`); `crates/edit/src/apply.rs` and tests;
`crates/export/src/lib.rs` and tests; `crates/import/src/` and tests; `crates/reflow` not at all;
`crates/ui/` only to compile and where tests build invalid trees. Test fixtures anywhere that build
a tree these rules refuse are changed to valid ones, each listed in the report. Not the golden
files: the test site already follows the rules (say so, or stop and report if it doesn't).

**Read first:** `AGENTS.md` (the output rules); the model's `Tag`; `crates/model/src/drawing.rs`
and `colour.rs` (`drawing_ok`, `tokens_ok`: the pattern this follows: one function, applied by the
file reader, after every edit command, and by export); `crates/import/tests/limits.rs` (the
paragraph case); the WHATWG HTML content models of `p`, `h1`–`h6`, `a`, `button`, `img`, `ul`,
`ol`, `li`, `table`, `caption`, `thead`, `tbody`, `tr`, `th`, `td`, `figure`, `figcaption`,
`main`, `header`, `footer` (the rules below are those, cut to the model's tags; where the spec says
more, follow the spec and say so).

1. **The rules** (one place: `model::content_ok(&Site) -> Result<(), ContentError>`, and
   `model::may_hold(parent: Option<&Tag>, child: &Tag) -> bool` for the direct parent rules, which
   the editor's menus will use; `None` is the page body):
   - **Phrasing only:** `p`, `h1`–`h6` and `button` hold only `a`, `button` and `img` (and text).
   - **Interactive:** no `a` or `button` inside an `a` or a `button`, at any depth.
   - **`a`** otherwise holds what its parent may hold (it's transparent): a link may wrap a card.
   - **`img`** holds nothing and has no text.
   - **Lists:** `ul` and `ol` hold only `li`, and no text; an `li`'s parent is a `ul` or `ol`.
   - **Tables:** `table` holds an optional `caption` (first), an optional `thead`, then either
     `tbody`s or `tr`s, and no text; `thead` and `tbody` hold only `tr`; `tr` holds only `th` and
     `td`; each of these has the parent its name says; a `caption` holds no `table`; a `th` holds no
     `header`, `footer`, `section`, `article`, `aside`, `nav` or heading.
   - **Figures:** a `figcaption`'s parent is a `figure`, at most one per figure, first or last.
   - **Landmarks:** no `main` inside `article`, `aside`, `footer`, `header` or `nav`; no `header`
     or `footer` inside a `header` or `footer`.
   - Checked in document order with an explicit stack (no recursion); the first break is the error:
     `ContentError { page, element /* its name, or its tag when unnamed */, why }`, a sentence
     ("\"Card\" (a div) can't be inside a paragraph: a paragraph holds only text, links, buttons and
     images").
2. **Applied everywhere drawings and tokens are:** `file::from_json` refuses a site that breaks
   them (`FileError::BadContent(sentence)`); `edit`'s `apply` checks after every command and undoes
   one that breaks them (`EditError::Content(ContentError)`), so `Add`, `Move`, `Duplicate`,
   `SetTag`, `AddPage` and `ApplyProposal` are all covered without per-command checks; export
   refuses (`ExportError::Content`) before writing anything.
3. **The importer keeps to them.** An element its parent may not hold is moved to just after its
   nearest ancestor that may hold it (as browsers do with a `div` in a `p`), and reported ("moved
   out of the paragraph"); an `li` outside a list, a `tr` outside a table and the like are
   unwrapped (their children kept in their place) and reported. The site it returns always passes
   `content_ok`; the round-trip property test's generator builds only valid trees, and the
   `limits.rs` paragraph case becomes a test that the import is valid and reports the move.
4. **Tests.** In `model`: each rule, allowed and refused, with its sentence; `may_hold` for every
   pair of tags; a 10 000-deep tree checked on a small stack. In `edit`: inserting a `div` into a
   `p`, moving an `li` out of its list, changing a `ul`'s `li` to a `div`, and a reflow proposal
   that would put a group in a `ul` are refused with the sentence and change nothing. In `export`:
   a site that breaks a rule is refused. In `import`: the cases of item 3.

**Don't:** add tags or inline elements to the model; check attributes (that's elsewhere); relax a
rule to make a test pass.

**Done when:** `cargo xtask ci` passes with the golden files unchanged; the reviewer opens the test
site in the editor (no refusal) and tries to insert a box into a paragraph (refused, with the
sentence in the status line).

### WC-10b: the editor offers only what fits · Sonnet (reviewed by the strongest model) · **done** (`a2b8d73`)

With WC-10a, a command that breaks a content rule is refused after you choose it. The editor should
offer only what fits, so refusals are rare. And with the rules, Insert (which always places after
the selection) could never put the first `li` into an empty list.

**May change:** `crates/ui/` (`app.rs`, `commands.rs`, `layers.rs`, `properties.rs`, `tags.rs`, a new
`src/fits.rs`; tests in a new `tests/fits.rs` and existing ones where Insert's placement changes);
`docs/editor.md` (one paragraph on Insert's placement). Not the core crates.

**Read first:** `docs/gaps.md` WC-10a and `crates/model/src/content.rs` (`content_ok`, `may_hold`,
`Place`, `why_not_here`); `crates/ui/src/layers.rs` (`insert_item`, `insert_element`, the
Move Up/Down/In/Out code); `crates/ui/src/commands.rs` (`MenuState`, `apply_state`); the Tag box in
`properties.rs`; `crates/ui/src/tags.rs`.

1. **One way to know what fits: try it.** `fits.rs` answers "would this command be accepted?" by
   applying it to `edit::Document::new(site.clone())` (with the same open page and selection; not a
   clone of the history) and keeping the refusal's sentence. `edit` stays the only judge, so
   content rules, drawings and tokens are all covered. The answers for the current selection are
   computed once per (document generation, revision, page, selection) and cached, not every frame.
2. **Insert places where it fits.** A new element goes after the selection when it fits there;
   otherwise at the end of the selection's children when it fits there (so selecting an empty list
   and choosing "List item" adds the first item); otherwise nowhere. With nothing selected, at the
   end of the page as now. The status line says which: "Added: List item (inside List)". Each
   Insert item is enabled only when one of the two fits. `docs/editor.md` says this in a paragraph.
3. **Edit's moves and Duplicate** (Move Up, Move Down, Move In, Move Out, Duplicate, Delete) are
   enabled only when the command would be accepted; the keyboard shortcuts, which act even with the
   menu closed, still show the refusal sentence in the status line as now.
4. **The Tag box** in Properties lists every tag; those the selected element can't become (a
   trial `SetTag`) are shown disabled, with the refusal sentence as the option's AccessKit
   description and its hover text, so it is said, not only greyed.
5. **A gap to note, not fill:** craft-menu items have no description, so a disabled Insert item
   can't say why. Write it in `docs/gaps.md` under this brief as a craft-libs proposal candidate
   (not posted).

**Tests** (`crates/ui/tests/fits.rs`, harness, accessibility check on, on the test site): with the
intro paragraph selected, Insert → Box is enabled (it fits after) and adds after it, Insert → List
item is disabled; with an empty `ul` selected, Insert → List item adds it inside, and the status
line says so; with an `li` selected, Move Out is disabled and Alt+Left says why; the Tag box with
the intro paragraph selected shows "Bulleted list" disabled with the sentence as its description
(the paragraph has text); the cache is recomputed after an edit (insert, then the menu states
change).

**Done when:** `cargo xtask ci` passes; the reviewer, in the real editor, selects a paragraph and
opens Insert (blocks after it enabled, list and table parts disabled), and builds a list from an
empty `ul` with Insert alone.

**A gap to note (craft-libs proposal candidate, not posted):** `craft-menu` items have no
description, so a disabled Insert item can't say why it is disabled (the Tag box can: its options
are WebCraft's own widgets). A description on `Item`, exposed as the AccessKit description of the
menu item node, would let the menus say what the Tag box says.

### WC-08d: File → Open Site Folder… · Sonnet (reviewed by the strongest model) · **done** (`e921fdd`)

The last part of `docs/design.md` §10: open a folder of HTML files and a stylesheet in the editor,
through `webcraft-import`, with what wasn't kept shown in Problems.

**May change:** `crates/ui/` (`files.rs`, `app.rs`, `commands.rs`, `problems.rs`, its
`Cargo.toml` for `webcraft-import`, `tests/common/mod.rs`'s `Fake`, new `tests/open_folder.rs`);
`apps/webcraft/src/desktop.rs` and its tests. Not the core crates (if the importer needs a change,
stop and report).

**Read first:** `docs/design.md` §10; `crates/import/src/lib.rs` (`import`, `ImportReport`,
`NotKept`); `crates/ui/src/files.rs` (`Files`, `Ask`, `Answer`); `crates/ui/src/app.rs` (`After`,
`guard`, how `Open` and `export_folder` are asked and answered, `open_file`, the status line);
`apps/webcraft/src/desktop.rs` (`export_folder`'s folder dialog, `read`'s size limit);
`crates/ui/src/problems.rs`.

1. **`Files`** gains `open_site_folder(&mut self) -> Ask` (a folder picker titled "Open a site
   folder") and `read_site_folder(&mut self, dir: &Path) -> Result<SiteFiles, String>`, with
   `SiteFiles { pages: Vec<(String, String)> /* file name, text */, css: String, skipped:
   Vec<String> /* sentences */ }`. The desktop reads the `.html` files directly in the folder (not
   subfolders, not symbolic links: listed in `skipped`), at most 500 of them and 64 MiB in all
   (more is listed, not read), each through the same size limit and UTF-8 check as `read`; and
   `style.css` beside them, or nothing (`skipped` says "no style.css"). A folder with no `.html`
   file is an error sentence ("there are no .html files in …").
2. **The command.** File → "Open Site Folder…" after "Open…" (no shortcut). It guards unsaved
   changes as Open does (`After::OpenFolder`), asks for the folder, reads it, and imports. The site
   opens as a new, unsaved document (no path; Save asks where, suggesting the folder's name with
   `.webcraft`), on its first page. The status line says "Opened 3 pages from \"site\"; 2 things
   weren't kept (see Problems)." or "… everything was kept."
3. **What wasn't kept.** Problems shows, above the check's problems, a group "Not kept when
   opening" with one row per `NotKept` and per `skipped` sentence: "about.html: the `em` inside
   \"Intro\" — inline elements aren't in the model yet". The rows are list items like the others;
   Enter on one opens the page it names (the paths are of the file as read, not the model, so it
   doesn't select an element). The group stays until another site is opened or a new one started,
   and isn't saved in the file.
4. Strings through `tr()`.

**Tests** (`crates/ui/tests/open_folder.rs`, the harness with `Fake` answering the folder and
returning `SiteFiles`, accessibility check on): opening the golden export folder's files gives the
test site's pages, unsaved, with "everything was kept"; a page with an `em` gives the Problems row
and Enter on it opens that page; unsaved changes are asked about first; a read error is told as a
sentence and changes nothing; Save after opening asks where, suggesting the folder's name. In the
app crate: reading a scratch folder with two pages, a stylesheet, a subfolder and a non-HTML file.

**Done when:** `cargo xtask ci` passes; the reviewer exports the test site from the editor, opens
the exported folder with Open Site Folder…, and sees the same pages with nothing reported, then
opens a hand-written folder and reads the Problems rows.


### WC-11: agents and scripts · designed (`docs/design.md` §11.2)

Everything the editor does, reachable from scripts and agents through the same commands, so the
CLI, MCP and the editor never disagree.

### WC-11a: commands as data, published schemas, CLI parity · Sonnet (the `edit` and `reflow` changes and the schema reviewed by the strongest model) · **done** (`2cf578b`)

**May change:** `crates/edit/` (serde on `Command`); `crates/reflow/src/lib.rs` (serde on
`Proposal`, `Item`, `Note` only); new `crates/mcp/` (`webcraft-mcp`: the schemas, and later the
MCP server, as GridCraft's `crates/mcp`); `apps/webcraft-cli/` and `apps/webcraft/` (item 0's
renames); the root `Cargo.toml` (`craft-mcp-server` at the pinned craft-libs revision, the new crate)
and `Cargo.lock`; new `docs/schema/` (two generated files); `AGENTS.md`'s crate table; `README.md`
(a short "Scripts and agents" section), `justfile`, and any doc naming the old binaries. Not the model's
types beyond what serde needs, not export or the UI.

**Read first:** `docs/design.md` §11; `crates/edit/src/command.rs`, `apply.rs` (every refusal: they
are the checks a hostile command meets); the model's serde attributes (`#[serde(tag = "type",
content = "value", rename_all = "camelCase")]` and the rest); craft-libs at the pinned revision,
`crates/mcp-server/src/schema.rs` (`tool`, `object`, `string`, `check_arguments`: the schema
helpers to use) and `server.rs`; `apps/webcraft-cli/src/` (how `export` is built with clap).

0. **The suite's names** (`docs/design.md` §11.2): the editor's binary becomes `webcraft` and the
   CLI's `webcraft-cli` (from `webcraft-editor` and `webcraft`), as `apps/<id>` and `apps/<id>-cli`
   are named in GridCraft and FigCraft. Every doc, the `justfile` and the tests follow.
1. **Commands as data.** `Command` and everything it carries serialise with serde, in the model's
   style: `{"command": "setText", "path": [0, 1], "text": "Hi", "group": null}` (internally tagged
   by `command`, camelCase). `reflow::Proposal`, `Item` and `Note` get serde too, so
   `applyProposal` can be sent. Deserialising never panics on any JSON; a command that reads is
   still judged by `Document::apply` (nothing new is trusted). Round-trip test: every variant,
   serialised and read back, equals itself.
2. **Schemas, written once.** `webcraft-mcp` builds two JSON Schemas (draft 2020-12) with
   `craft-mcp-server`'s schema helpers, by hand, from the types: `command_schema()` (one command;
   an array of them for `apply`) and `file_schema()` (a `.webcraft` file: `format`, `version`,
   `site`, everything in it). They are written to `docs/schema/webcraft-command.schema.json` and
   `docs/schema/webcraft-file.schema.json`; a test fails when the files differ from what the code
   builds (bless with `WEBCRAFT_BLESS=1`, as the golden files are). Tests: a proptest of commands
   and of sites: each serialises to JSON the schema accepts (`craft_mcp_server::check_arguments`
   where it checks enough, otherwise a small validator in the test for the keywords the schema
   uses); and the golden test site's file is accepted.
3. **CLI parity** (`webcraft-cli`, clap, beside `export`):
   - `webcraft-cli check <site>`: the problems, one sentence a line; `--json` for a JSON array of
     `{page, path, problem}`; exit 0, or 1 with `--strict` when there are any.
   - `webcraft-cli apply <site> <commands.json> [--out <file>]`: applies an array of commands in order
     through `Document`, all or nothing (the first refusal is printed with its index and the file is
     not written); writes `--out`, or the site in place.
   - `webcraft-cli import <folder> <out.webcraft>`: as Open Site Folder (the same reading and limits:
     move the desktop's folder reader where both can use it, or say why not), printing the report;
     `--json` for it as JSON.
   - `webcraft-cli schema command|file`: prints the schema.
   Each with tests in `apps/webcraft-cli/tests/`, using the golden site and scratch folders under
   `target/`.
4. **README:** a short "Scripts and agents" section: the commands, the schemas' paths, an example
   `commands.json`.

**Don't:** add a schema-derive crate (one way: the helpers); trust a command because it parsed;
change what export writes; start the MCP server (WC-11b).

**Done when:** `cargo xtask ci` passes; the reviewer runs `webcraft-cli apply` with a hand-written
commands file on the test site, `webcraft-cli check --json`, and `webcraft-cli import` on the
exported test site, and reads the schemas.

### WC-11b: `webcraft-cli mcp`, to the open editor, on craft-control · Sonnet (the control channel and its token handling reviewed by the strongest model) · **done** (`2541fd5`)

`docs/design.md` §11.2, the suite's way: an agent's tool call goes to the open WebCraft window over
`craft-control`'s loopback channel, so the person sees every change and can undo it. Only tools that
act on the open document come now; tools that open, save or write files, and the headless route,
wait for craft-libs' `confine` crate (RFC-0015 §4 names it; it hasn't landed), so WebCraft doesn't
write its own copy of a security boundary (house rule 16). That is WC-11c.

**May change:** `crates/mcp/` (tools and their schemas, the CLI's side); `crates/ui/` (a pure
`App::control(method, params) -> Result<Value, String>` that runs a tool on the open document, the
status line, a Preferences dialog's Agents section); `apps/webcraft/` (the window's side: the switch,
the connection file, the loopback server, prefs); `apps/webcraft-cli/` (the `mcp` subcommand); the
root `Cargo.toml` (`craft-control` with feature `agents`, at the pinned craft-libs revision) and
`Cargo.lock`; `README.md`'s "Scripts and agents"; `docs/editor.md` (a paragraph). Not the core
crates.

**Read first:** `docs/design.md` §11.2 and §11.5; craft-libs at the pinned revision:
`crates/control/src/agents/mod.rs` (its "Adding an app" section, followed step by step: GridCraft is
the example), `agents/settings.rs` (`AgentSettings`, `agents_allowed`), `agents/live.rs` (`Live`,
`LiveConfig`, `Route`, `Window`, `launcher`), `server.rs` (`Hub`, `listen_stoppable`, `new_token`),
`client.rs`, `request.rs` (`ControlRequest`: a method name and JSON params, answered by the window);
`crates/mcp-server/src/server.rs` (`Tools`, `Server`) and `schema.rs`; the RFC-0015 text
(storytold/craft-contrib `rfcs/0015-confined-file-access.md`) for what is deferred and why;
WebCraft's `crates/mcp` (WC-11a's schemas), `crates/ui/src/fits.rs` (what fits where).

1. **Tools** (`webcraft-mcp`, defined with `craft_mcp_server::schema::tool`, their arguments checked
   with `check_arguments` and the command schema of WC-11a): `outline` (the site's pages, the open
   page, and its element tree with paths, tags, names and text excerpts), `get_element` (one element,
   as the model's JSON), `apply` (an array of commands, all or nothing, as one undo step per command
   as the editor does), `undo`, `redo`, `select` (a page and element, so the person sees what the
   agent means), `check` (the problems, with paths), `fits` (WC-10b's answers for a selection: what
   Insert offers and where), and `page_html` (the open page's exported HTML and the stylesheet, from
   memory, as text). Each says in its description what it changes; `apply`, `undo` and `redo` are
   marked as changing the document (the schema helper's `Effect`).
2. **The window's side** (`apps/webcraft`, following "Adding an app"): at start
   `remove_stale_connection` in the settings folder, `AgentSwitch::watch("webcraft", wake)`;
   `AgentSettings` saved in `Prefs` (its own section, camelCase as craft-control writes it). While
   `allow_agent_control && switch.allows(..)`: listen on loopback with a fresh token
   (`new_token`, the token file owner-only), `write_connection`; stop and `remove_connection` when it
   turns false and when the app quits. Each `ControlRequest` is answered on the UI thread through
   `App::control`, so a tool runs exactly as the person's own command would.
3. **What the person sees:** each change an agent makes says so in the status line ("An agent:
   Added: Box (after Intro)") and is one undo step like any other; the window's title or status shows
   "Agents connected" while a client is connected. A Preferences dialog (WebCraft has none yet:
   Edit → Preferences…, or the platform's place for it through craft-menu's roles) gets an Agents
   section: "Let agents use this window" (`allow_agent_control`) and what to do when the app is
   closed (`when_app_closed`: open it, or refuse). The read and write folders are not offered until
   WC-11c.
4. **The CLI's side:** `webcraft-cli mcp` serves `craft_mcp_server::Server` over stdio. Before every
   tool call, `Live::resolve` (with `LiveConfig`: the app's settings folder, `consent` from the saved
   `AgentSettings` and `agents_allowed(mcp_flag(), launcher_allows("webcraft"), ..)`, `connect` to the
   window's client, `launcher` to start `webcraft` when the app is closed and the setting says so).
   A `Route::Window` call is sent as a `ControlRequest` (`method` the tool's name, `params` its
   arguments) and its answer returned as the tool's result. `Route::Headless`, and `--headless`,
   answer every call with one sentence: "WebCraft works with agents through its open window for now;
   working without it waits for the suite's shared folder lock (RFC-0015)."
5. **Tests:**
   - `crates/ui/tests/control.rs` (the harness): each tool through `App::control` on the test site:
     `outline` lists the pages and paths; `apply` changes the document, makes one undo step, and the
     status line says an agent did it; a refused command changes nothing and answers with the
     sentence; `select` moves the selection; `fits` and `check` match what the editor shows;
     `page_html` matches export.
   - `crates/mcp/tests/`: every tool's schema checks good and bad arguments; the tool list is what
     the README says.
   - An end-to-end test (`apps/webcraft-cli/tests/mcp.rs`): a fake window (craft-control's `Hub`
     with a test protocol answering through `App::control` on a test site) and `webcraft-cli mcp`
     driven over stdio: `initialize`, `tools/list`, an `apply`, an `outline`; and the headless
     sentence when no window is there.
6. **README and `docs/editor.md`:** how to add WebCraft to an MCP client (`webcraft-cli mcp` as the
   command), the tools, and the switch.

**Don't:** offer open, save, export, import or any path in a tool; write WebCraft's own path
checks; add a network listener other than craft-control's loopback; keep the token anywhere but the
owner-only token file; post anything.

**Done when:** `cargo xtask ci` passes; the reviewer runs the editor with the test site, connects an
MCP client (`webcraft-cli mcp` over stdio, by hand with JSON lines if need be), calls `outline` and
an `apply`, sees the change and the status line in the window, undoes it there, and turns the switch
off in Preferences and sees the next call refused.

### WC-11c: files and the headless route, on `confine` · waits on craft-libs

When craft-libs' `confine` crate lands (RFC-0015 §4): `--automation-read-root` and
`--automation-write-root` on `webcraft-cli mcp`, the headless route, the read and write folders in
Preferences, and tools that open, save, export and import inside them, all through `confine`, with
the shared escape tests in CI.

### WC-12: frameworks · designed (`docs/design.md` §11.3)

WC-12a the site IR and shared parts; 12b template targets (Eleventy, Hugo, Jekyll, Astro, askama);
12c component targets (React, Vue, Svelte, Solid, Web Components); 12d Tailwind out and in; 12e DTCG
tokens and n3xu5 themes. Briefed in turn.

### WC-12a: the site IR and shared parts (`crates/export`) · Sonnet (every line outside tests reviewed by the strongest model) · **done** (`881e231`)

`docs/design.md` §11.3: one intermediate form of the exported site that every target renders: the
HTML writer today, templates and components next (WC-12b, 12c). Export stops writing HTML text while
it walks the model; it builds the IR, and the HTML writer renders it. The golden files are the proof
that nothing changed.

**May change:** `crates/export/` (`src/lib.rs` split as needed: new `src/ir.rs` for the IR and
shared parts, `src/html.rs` for the HTML renderer; tests); `docs/design.md` §11.3 (a short
"As built" paragraph). Not the model, style, the golden files, or anything outside export.

**Read first:** `docs/design.md` §5 and §11; `crates/export/src/lib.rs` (`export_with_map`,
`PageOut` and how it writes elements and records the line map, `tag`, `href`, `Css` and the class
naming, `document_head`, `document`); `crates/export/tests/` (golden, map, classes, colours, sizes).

1. **The IR** (`export::ir`, public, no serde needed yet):
   - `SiteIr { lang, pages: Vec<PageIr>, parts: Vec<Part>, layout: Option<LayoutIr>, stylesheet:
     String, css_map: BTreeMap<String, Vec<Lines>> }`.
   - `PageIr { slug, title, file /* "about.html" */, body: Vec<Node> }`; `Node::Element(ElementIr)` and
     `Node::Text(String)` (raw text, not escaped: each target escapes for its own syntax);
     `ElementIr { tag: &'static str /* "header" */, attrs: Vec<(String, String)> /* raw values,
     in the order export writes them: class first, then the tag's own */, children: Vec<Node>,
     path: Vec<usize> /* the model path, for the map */, void: bool }`.
   - Built by the code that now writes HTML (`PageOut`'s walk, the class names from `Css`, links
     resolved by `href`), with every check and refusal it makes today, in the same order.
2. **The HTML renderer** (`export::html`): renders a `SiteIr` to exactly today's files and line map
   (`export` and `export_with_map` keep their signatures and results). Escaping stays craft-html's.
3. **Shared parts.** After the pages are built, the leading run of the body's top-level elements
   that is the same on **every** page (equal `ElementIr` trees, ignoring `path`), and likewise the
   trailing run, become `Part`s (`Part { name /* from the layer name, else the tag */, node }`) and a
   `LayoutIr { before: Vec<usize> /* part indices */, after: Vec<usize> }`; each `PageIr.body` keeps
   all its elements (the HTML renderer doesn't use parts), and `PageIr` gains `content: Range<usize>`,
   the part of `body` between the layout's runs. With one page, or nothing shared, `layout` is `None`
   and `content` is the whole body. On the test site: the header is shared (both pages start with
   it), the footer is not (only `index` has it).
4. **Tests:** the golden files and the line map unchanged (the existing tests, untouched); the IR of
   the test site: two pages, one part ("Site header"), `before = [0]`, `after = []`, each page's
   `content` starting after the header; shared runs at both ends; a site where the first elements
   differ on one page shares nothing; one page shares nothing; text and attribute values in the IR are
   raw (an `&` in text is `&`, the HTML file has `&amp;`). A property test: for generated sites
   (the import crate's round-trip strategy, if it can be reused without a dependency cycle; else a
   small one here), rendering the IR equals what export wrote before this change (compare against a
   copy of the old writer kept only in the test, or against the golden-style output of known sites:
   say which in the report).

**Don't:** change what export writes; add a target (WC-12b, 12c); share parts that differ in any
attribute or text; make parts out of elements in the middle of a page.

**Done when:** `cargo xtask ci` passes with the golden files untouched; the reviewer reads every
line outside tests and the IR of the test site.

### WC-12b: template targets (Eleventy, Hugo, Jekyll, Astro, askama) · Sonnet (reviewed by the strongest model) · **done** (`3c1be26`; built with all five real tools in `c76298d`, which fixed what they found)

`docs/design.md` §11.3: the site as a project for five template systems, from WC-12a's IR. Each is a
layout made of the shared parts with the page's own content in it, one partial per part, one page
file per page, the one stylesheet, and the smallest config that makes the build give the same
pages as WebCraft's plain export (`about.html`, not `about/`).

**May change:** `crates/export/` (new `src/targets/` with one module per target; the HTML renderer
in `src/html.rs` made reusable by them; tests and new `tests/golden/<target>/` folders, blessed and
read); `apps/webcraft-cli/` (`export --target`); `crates/ui/` (the Export dialog's format choice);
`README.md`, `docs/design.md` §11.3 ("As built"). Not the model, the IR's meaning, or the plain
export's output.

**Read first:** `docs/design.md` §11; `crates/export/src/ir.rs` and `html.rs` (WC-12a);
`apps/webcraft-cli/src/main.rs` (`export`); the Export flow in `crates/ui/src/app.rs`; for each
system, its own documentation of layouts, partials or components, page front matter, static files
and output paths (read online, read-only).

1. **One renderer, several syntaxes.** The HTML renderer becomes the one element writer, given a
   `Syntax` that says how to escape text and attribute values for the target: HTML escaping always,
   plus, for template languages, making their delimiters inert in text and attributes (`{{`, `{%`,
   `{#` for Nunjucks, Liquid and askama, as `{% raw %}…{% endraw %}` or the language's own escape;
   `{{` in Hugo partials; `{` and `}` in Astro). No target writes elements its own way.
2. **The targets** (`export::targets::{eleventy, hugo, jekyll, astro, askama}`), each a function
   `fn(&SiteIr) -> Vec<OutFile>`:
   - **Eleventy:** `_includes/layouts/base.njk` (head, the before parts, `{{ content | safe }}`, the
     after parts), `_includes/parts/<part>.njk` included by it, one `<slug>.html` per page with front
     matter (`layout`, `title`, `permalink: /<slug>.html`), `style.css` passed through by
     `eleventy.config.mjs` (a few lines: generated output, not app code).
   - **Hugo:** `hugo.toml` (`title`, `languageCode`, `uglyURLs = true`), `layouts/_default/baseof.html`
     with `{{ block "main" . }}`, `layouts/partials/<part>.html`, `layouts/_default/single.html` and
     `layouts/index.html` defining `main` as `{{ .Content }}`, pages as `content/_index.html` and
     `content/<slug>.html` with front matter, `static/style.css`.
   - **Jekyll:** `_config.yml`, `_layouts/default.html` with `{{ content }}`, `_includes/<part>.html`,
     `<slug>.html` per page with front matter (`layout: default`, `title`), `style.css`.
   - **Astro:** `src/layouts/Base.astro` with `<slot />`, `src/components/<Part>.astro`,
     `src/pages/<slug>.astro` using the layout, `public/style.css`, `astro.config.mjs` with
     `build.format: 'file'` and `package.json` naming `astro` as the one dependency.
   - **askama** (n3xu5's sites, `n3xu5-rs/docs/design/SITES.md`): `templates/base.html` with
     `{% block content %}{% endblock %}`, `templates/parts/<part>.html` included, one
     `templates/<slug>.html` per page that `{% extends "base.html" %}`, `static/style.css`, and a short
     `README.md` naming the struct each page template needs (the Rust is the site's own).
   - Part and file names from the part's name as export's class names are made (`class_stem`); a
     site with no layout (nothing shared) still gets a base layout, with the whole body as content.
3. **Choosing a target:** `webcraft-cli export --target html|eleventy|hugo|jekyll|astro|askama
   <site> <dir>` (`html` the default, as now); in the editor, the Export dialog asks the format first
   (a list with a sentence each), then the folder.
4. **Tests:**
   - Golden folders per target for the test site (`tests/golden/<target>/`), blessed with
     `WEBCRAFT_BLESS=1` and read before committing; the plain golden files unchanged.
   - Delimiters: a site whose text and link addresses hold `{{`, `{%`, `{#`, `{`, `}` and `&<>"`
     renders, per target, text that the target's engine would output literally (checked by the
     escaping rule's own unit tests, per syntax).
   - **Built for real where the tool exists:** an ignored-by-default test per target
     (`WEBCRAFT_BUILD_TARGETS=1`) that builds the generated project with the target's own tool if it
     is on the `PATH`, and compares each built page with the plain export, after normalising
     whitespace between tags. None of the tools is installed here; installing one is a download and
     needs Nova's go, so the reviewer runs whichever she allows.
5. **README:** "Exporting for a framework": each target, what it writes, how to build it.

**Don't:** add a dependency for a template engine (we write templates, we don't run them); write
JavaScript or TypeScript beyond the config files each target needs; change the plain export; let a
target write elements its own way.

**Done when:** `cargo xtask ci` passes with the plain golden files unchanged; the reviewer reads each
target's golden folder, and builds the ones whose tools Nova lets be installed.

### WC-12c: component targets (React, Vue, Svelte, Solid, Web Components) · Sonnet (reviewed by the strongest model) · **done** (`7e59681`; rendered for real by each framework). Solid's current major, 2 (released 2026-11-19), is kept, with `@solidjs/web` and `@solidjs/vite-plugin` beside `solid-js` (Nova, 11-20); the older `vite-plugin-solid` supports Solid 1 only

`docs/design.md` §11.3: the site as components for five ways of building interfaces, from WC-12a's
IR: a component per page and per shared part, a layout component around each page's content, the one
stylesheet, and a small project that shows them. People will mostly lift the components into their
own apps, so the components are the product; the project proves they work.

**May change:** `crates/export/` (the writer's `Syntax` grows what JSX and the others need; new
modules under `src/targets/`; tests and golden folders per target, blessed and read); the CLI's and
the Export dialog's target lists; `README.md`, `docs/design.md` §11.3 ("As built"). Not the plain
export or the template targets' output.

**Read first:** `docs/design.md` §11; `crates/export/src/html.rs` (`Syntax`, the one element writer)
and `src/targets/` (WC-12b, the pattern: one module per target, quoting, part names, golden
folders, the real-build tests and their isolation); craft-contrib's `standards/naming.md` (labels
name the format, the tool goes in the help sentence); each framework's own docs on its component
format, how it escapes `{` in text, attribute names, void elements, and its server renderer.

1. **One element writer, more syntaxes.** `Syntax` gains `Jsx` (React), `SolidJsx`, `Vue`, `Svelte`
   and `WebComponent`, and the writer asks it, beyond escaping, only these: an attribute's name
   (`class` → `className` for React; Solid keeps `class`), how a void element ends (`<img … />` in
   JSX, Vue and Svelte), and how text and attribute values are written:
   - JSX (both): text with `{` `}` as `{"{"}` `{"}"}` or as character references if the compiler
     decodes them (check, and say which), `&`, `<`, `>` as references; attribute values as
     double-quoted strings with `"` escaped as JSX allows.
   - Vue: each component's template root gets `v-pre`, so nothing in it is read as a Vue expression
     (one attribute, instead of escaping every `{{`); HTML escaping otherwise.
   - Svelte: `{` and `}` as character references (Svelte decodes them; check), HTML otherwise.
   - Web Components: the markup goes into a JavaScript template literal, so `` ` ``, `\` and `${`
     are escaped on top of HTML escaping.
2. **The targets** (one module each, files named from the parts' and pages' stems as WC-12b does,
   in each framework's own casing):
   - **React:** `src/components/<Part>.jsx`, `src/Layout.jsx` (the before parts, `{children}`, the
     after parts), `src/pages/<Page>.jsx`; a Vite project (`package.json` with `react`, `react-dom`,
     `vite`, `@vitejs/plugin-react`; `vite.config.js` building one HTML file per page:
     `index.html`, `about.html`, each mounting its page).
   - **Solid:** the same shape with `.jsx` for Solid, `solid-js` and `vite-plugin-solid`.
   - **Vue:** `.vue` single-file components (template only, no script beyond what the layout's slot
     needs), `vite` and `@vitejs/plugin-vue`, one HTML file per page.
   - **Svelte:** `.svelte` components, the layout with `<slot />` (or `{@render children()}` in the
     current Svelte, whichever its docs say), `vite` and `@sveltejs/vite-plugin-svelte`.
   - **Web Components:** no build at all: `components.js` defining a custom element per part and the
     layout (`customElements.define("site-header", …)`, light DOM so the one stylesheet applies), one
     HTML file per page using them with `<script type="module" src="components.js">`. Names follow
     the custom-element rule (a hyphen, lower case: `site-header`, a part named `header` becomes
     `wc-header`).
   - Every project's `package.json` pins the major versions current today (check them on npm and say
     which), has `"private": true`, and no other dependency.
3. **Choosing:** `--target react|solid|vue|svelte|web-components`, and in the Export dialog, labels
   by format ("JSX components (.jsx)", "Solid JSX components (.jsx)", "Vue single-file components
   (.vue)", "Svelte components (.svelte)", "Web Components (custom elements)"), with "Builds with
   React." and the like in the help sentence.
4. **Tests:**
   - Golden folders per target for the test site, read before committing; the plain and template
     golden files unchanged.
   - Escaping per syntax, unit-tested with hostile text (`{{ }}`, `{` `}`, `` ` ``, `${`, `\`,
     `&<>"`), and the hostile site through every target: nothing in a component that the framework
     would read as code.
   - **Rendered for real** (ignored tests, `WEBCRAFT_BUILD_TARGETS=1`, needing `npm`): for the test
     site and the hostile site, each target's page components are rendered to HTML by the
     framework's own server renderer (React's `react-dom/server`, Vue's `@vue/server-renderer`,
     Svelte's `svelte/server`, Solid's `renderToString` with its SSR compile; Web Components by
     loading `components.js` in a DOM, `happy-dom` or `jsdom`), from a small Node script the test
     writes, and each page's body is compared with the plain export's (normalised as WC-12b does,
     plus the framework's own harmless markers, such as Solid's hydration keys, which the test names
     one by one). Also `npm run build` succeeds for the four Vite projects.
5. **README:** the five targets under "Exporting for a framework", and how the render check runs.

**Don't:** add state, events, props beyond the layout's children, routing libraries, CSS-in-JS or
TypeScript; change the plain or template output; let a target write elements its own way; name a
framework in a label.

**Done when:** `cargo xtask ci` passes with the earlier golden files untouched; the reviewer reads
each target's golden folder and runs the render checks with the tools already installed
(`~/.cache/webcraft-tools`, npm).

### WC-12d: Tailwind classes, out and in · Sonnet (the table and the importer's side reviewed by the strongest model) · **done** (`3b1e54a`; computed styles equal in headless Chromium)

`docs/design.md` §11.3: any target can be written with Tailwind's utility classes instead of
WebCraft's semantic classes and stylesheet, and pages styled with Tailwind's classes open in
WebCraft. Tailwind's current major is 4 (4.3.5 on npm, 11-20): its configuration is CSS
(`@import "tailwindcss"`, `@theme`), which maps cleanly onto tokens and breakpoints.

**May change:** `crates/export/` (new `src/tailwind.rs`: the one table, both ways; a pass over the
site IR; the stylesheet and build files each target gains; tests and golden folders); `crates/import/`
(reading utility classes); the CLI (`--styles plain|tailwind`) and the Export dialog (a "Styles"
choice beside the format); `README.md`, `docs/design.md` §11.3 ("As built"). Not the plain output
or any existing golden file.

**Read first:** `docs/design.md` §9 (colours, tokens, dark mode) and §11; `crates/export/src/lib.rs`
(`css()`, `size_decl`, `padding_decl`, `gap_decl`, `align_value`, `initial()`, breakpoints, the base
rules), `src/ir.rs`, `src/targets/` (WC-12b, 12c); `crates/import/src/` (WC-08c: how declarations
are read through `read_decls`); Tailwind 4's own docs (theme variables, breakpoints and custom
ones, arbitrary values, the spacing scale, preflight, the CLI and the Vite plugin).

1. **One table, both ways** (`export::tailwind`): a declaration WebCraft writes ↔ a utility class.
   Exact utilities where Tailwind 4 has one that means the same (`flex`, `flex-col`, `flex-wrap`,
   `justify-between`, `items-center`, `grid`, `grid-cols-2` only for `repeat(2, minmax(0, 1fr))`,
   `w-full`, `flex-1` only if it equals `flex: 1 1 0` exactly, spacing utilities only when the px
   value is a whole step of the spacing scale); arbitrary values otherwise (`gap-[13px]`,
   `max-w-[640px]`, `grid-cols-[200px_minmax(0,1fr)]`, `flex-[0_1_100px]`, `text-[1.5rem]`, never a
   named font size, which also sets line height); colours as `bg-<token>` / `text-<token>` from
   `@theme` colours (`--color-<id>`), hex as `bg-[#1d2a3a]`. Breakpoints as variants named by the
   site's breakpoint ids (`wide:flex-row`), declared in `@theme` (`--breakpoint-wide: 768px`); the
   values `initial()` writes at a breakpoint have their utilities (`wide:max-w-none`, …). A
   declaration with no utility is reported, never dropped (the export's report, as the importer's).
   Property test: for every declaration form export writes, table there and back is the identity.
2. **Out:** `--styles tailwind` works with every target: a pass over the IR replaces each element's
   WebCraft class with its utilities (the class attribute only; nothing else in the IR changes), and
   the target's stylesheet becomes a `tailwind.css` input: `@import "tailwindcss";`, `@theme` with
   the tokens (light values) and breakpoints, the dark values in a `prefers-color-scheme: dark`
   block on `:root`, and WebCraft's base rules in `@layer base` after preflight (so headings and
   lists look as in the plain export). Each target gains its build: the plain and template targets a
   `package.json` with `tailwindcss` and `@tailwindcss/cli` and a script writing the target's
   `style.css`; the Vite targets `@tailwindcss/vite` in their config. Majors as on npm when written.
3. **In:** the importer reads utility classes it knows from the table as declarations (with the
   site's breakpoints from their variants, and Tailwind's default breakpoints `sm`…`2xl` when a page
   uses those), before its other styles; utilities it doesn't know are reported. A page exported
   with `--styles tailwind` imports to the same site, but for names (property test, as WC-08c's).
4. **Choosing:** `webcraft-cli export --target <t> --styles tailwind`; the Export dialog gets a
   "Styles" choice ("Semantic classes and a stylesheet" / "Utility classes"; the label
   names the format, Tailwind in the help sentence where the naming rule wants it).
5. **Checked for real** (ignored tests, `WEBCRAFT_BUILD_TARGETS=1`): for the test site and the
   hostile site, build the html target with `--styles tailwind` (`npm install`, the CLI), then open
   both it and the plain export in headless Chromium through `puppeteer-core` (installed in the
   test's folder; the system's `/usr/bin/chromium`, no browser download) and compare, element by
   element, the computed values of every property WebCraft writes (display, flex and grid
   properties, gap, padding, width, max-width, height, background-color, color, font-size, margin
   of the base rules) at the narrowest width and at each breakpoint, in light and dark mode. And one
   Vite target and one template target build with Tailwind.
6. **README:** "Utility classes": what `--styles tailwind` writes and how it builds.

**Don't:** use named Tailwind sizes that also set other properties; drop a declaration without
reporting it; change the plain output; add a CSS parser (the table reads class names, not CSS).

**Done when:** `cargo xtask ci` passes with every earlier golden file untouched; the computed-style
comparison passes for both sites at every width and in both modes; the reviewer runs it.

### WC-14: coming from, and staying with, other frameworks · designed (`docs/design.md` §12)

Nova's direction (11-20): solutions for people coming from other frameworks and for people who keep
using them. §12 has the plan: source import, code islands, export into an existing project, props
and slots, guides.

### WC-14a: export into an existing project, owning only what WebCraft writes · Sonnet (reviewed by the strongest model) · **done** (`73190e1`)

**May change:** `crates/export/` (a new `src/into.rs`: the manifest and the write rules, on top of
`write_target_to`); `apps/webcraft-cli/` (`export --into`); `crates/ui/` (the Export dialog: "Into an
existing project"; the report in Problems' "Not kept" style); `README.md`, `docs/design.md` §12.2
("As built"). Not what any target writes.

**Read first:** `docs/design.md` §11 and §12; `crates/export/src/lib.rs` (`write_to`,
`write_target_to`, `WriteError`) and `src/targets/` (the files each target writes); the editor's
Export flow (`crates/ui/src/app.rs`, `export_dialog.rs`, `files.rs`).

1. **The manifest:** `<project>/.webcraft/manifest.json`, `{ "format": "webcraft-manifest",
   "version": 1, "site": "<site name>", "target": "<id>", "styles": "<plain|tailwind>",
   "files": { "<path relative to the project>": "<sha-256 of what WebCraft wrote>" } }`. Paths only
   inside the project (no `..`, no absolute paths, no symbolic links followed out of it), checked
   before anything is written. A manifest that can't be read is an error, never a fresh start.
2. **The rules** (`export::into::plan(project, files, manifest) -> Plan` then `apply(plan)`, so the
   plan can be shown before anything is written):
   - a file WebCraft wrote before and nobody changed (its hash matches): rewritten;
   - a file WebCraft wrote before that has been changed: left alone, reported, and WebCraft's new
     version written beside it as `<name>.webcraft-new`;
   - a file WebCraft never wrote that already exists: left alone, reported, new version beside it;
   - a file that doesn't exist: written;
   - a file in the manifest that this export no longer writes: left where it is and reported ("no
     longer written by WebCraft; remove it yourself if you don't need it"), and dropped from the
     manifest only if unchanged; nothing is deleted;
   - the manifest is written last, with the hashes of what was written this time.
   Writes are temp file then rename, as `write_to` does.
3. **The CLI:** `webcraft-cli export --target <t> --into <project> <site>` prints the plan's report;
   `--dry-run` prints it without writing.
4. **The editor:** the Export dialog's second step offers "A new folder" or "Into an existing
   project"; for the latter it shows the plan (written, kept because changed, new beside) before
   writing, and the report afterwards in Problems' "Not kept" style.
5. **Tests:** each rule on its own; a second export after a developer edits one file keeps the edit
   and writes the `.webcraft-new` file; a file the project had before is never overwritten; paths
   escaping the project, a symbolic link out of it and a broken manifest are refused; `--dry-run`
   writes nothing; the editor's dialog by keyboard with the accessibility check on.

**Don't:** delete anything; overwrite a file whose hash doesn't match; write outside the project;
follow a symbolic link out of it.

**Done when:** `cargo xtask ci` passes; the reviewer exports the test site into a scratch Vite
project, edits one component, exports again, and sees the edit kept and the new version beside it.

### WC-14b1: code islands and page code in the core crates · Sonnet (every line outside tests reviewed by the strongest model) · **done** (`dabaf29`)

`docs/design.md` §12.5 in the model and every crate that reads it. The editor's side is WC-14b2.

**May change:** `crates/model/` (the types, the file reader's caps); `crates/edit/` (`SetIsland`,
`SetPageCode`, the content rules applied as now); `crates/model/src/content.rs` (where an island may
stand); `crates/style/` and `crates/preview/` (an island as a box); `crates/export/` (writing islands
and page code per target, the placeholder comment and its report, `check`'s two problems); the IR
(`Node::Island`); `crates/mcp/` (the schemas, re-blessed); `crates/import/` only to compile;
`crates/ui/` only to compile (match arms; the editor's work is WC-14b2); `docs/schema/`. Not the
golden files of sites without islands.

**Read first:** `docs/design.md` §12 (all of it, §12.5 most); `crates/model/src/lib.rs` (`Tag`,
`Element`, `Page`), `content.rs`, `file.rs`; `crates/export/src/ir.rs`, `html.rs` (`Syntax`), every
module in `src/targets/` (where each writes a page's markup); `crates/mcp/src/` (the schemas);
`crates/edit/src/apply.rs`.

1. **Model.** `Tag::Island { syntax: IslandSyntax, source: String }` (serde as the other tags:
   `{"type": "island", "value": {"syntax": "jsx", "source": "…"}}`); `IslandSyntax` with the nine
   values of §12.5; `Page.code: Option<PageCode { syntax, source }>` (`#[serde(default,
   skip_serializing_if)]`, so files without it are byte-for-byte as before). The file reader refuses
   an island with children or text, a source over 64 KiB, page code over 1 MiB, and page code without
   exactly one marker line for its syntax (`webcraft:content`), each with a sentence.
2. **Content rules:** an island may stand wherever any element may, except inside an image; nothing
   inside it is checked. `may_hold(parent, island)` says so; `content_ok` treats it as a leaf.
3. **Edit:** `Command::SetIsland { path, source }` (the element must be an island; the cap applies)
   and `Command::SetPageCode { page, code: Option<PageCode> }`; `Add`, `Delete`, `Move`, `Duplicate`
   work on islands as on any element. Tests in `commands.rs` and `refusals.rs`.
4. **Layout and preview:** an island resolves and lays out as a block (its width and height as set;
   48 px tall when its height is natural), so the canvas can draw its box.
5. **Export, per target:**
   - The IR gains `Node::Island { syntax, source, path }`; `ir::same` compares islands by syntax and
     source, so islands can be shared parts.
   - The element writer writes an island's source verbatim, re-indented to its depth, when the
     target's syntax is the island's (React target ↔ `Jsx`, Solid ↔ `SolidJsx`, Vue, Svelte, Astro,
     Eleventy ↔ `Nunjucks`, Jekyll ↔ `Liquid`, Hugo ↔ `GoTemplate`, askama ↔ `Jinja`), and otherwise
     `<!-- webcraft: <syntax> code kept in the site file -->` (the comment's text escaped for the
     target), reported in the export's report as the Tailwind pass reports unmapped declarations.
   - A page with code of the target's syntax is written by putting the page's markup at the marker;
     with code of another syntax, the target writes its usual page and reports the code as not used.
   - The plain export never writes island source; its golden files are unchanged.
6. **Check:** `Problem::Island { page, path }` once per island ("holds JSX code WebCraft can't
   check") and `Problem::CodeRuns { islands, pages }` once per site with any island or page code
   ("this site holds N pieces of code; they run when an exported project is built").
7. **Schemas:** the command and file schemas gain the island tag, `PageCode`, the two commands;
   re-blessed and read.
8. **Tests:** model round trip with islands and page code; each refusal; content rules; every
   command; for every target: a site with one island of each syntax and page code of the target's own
   syntax exports with the island verbatim in its own target and the placeholder plus a report entry
   elsewhere; a shared island part; the real-build and render checks (WC-12b, 12c) still pass, and a
   React project with a JSX island and page code (a `useState` counter, say) builds and renders.

**Don't:** parse island source; run it; change output for sites without islands; let a target write
islands its own way (the one writer writes them).

**Done when:** `cargo xtask ci` passes with every earlier golden file unchanged; the earlier real
checks pass; the reviewer reads every line outside tests and exports a site with islands to React and
to plain HTML.

### WC-14b2: islands in the editor, and the export's report shown · Sonnet (reviewed by the strongest model) · **done** (`0f2d1e7`)

`docs/design.md` §12.5, "Editing": the editor's side of what WC-14b1 put in the core crates. Also
two debts WC-14b1 left on purpose: the editor and the CLI word the two island problems with the
check's own English, and neither shows the export's report of code kept back.

**May change:** `crates/ui/` (canvas, properties, pages, problems, control, commands, export dialog,
files, layers, tags; `tests/`); `apps/webcraft/` (the real `Files` implementation);
`apps/webcraft-cli/` (export and export-into printing the report); `crates/export/` only to have
`write_styled_to` and `into::plan_site` return `targets::Report` instead of the unmapped list alone
(keep `export_styled` as is). Not the model, edit, the schemas or any golden file.

**Read first:** `docs/design.md` §12.5; `docs/editor.md` (the areas, Properties, Problems, the
Export dialog); `crates/ui/src/properties.rs` (`element_group`, `text_as_typed`), `canvas.rs`,
`pages.rs`, `problems.rs` (`sentence`), `control.rs` (the undo labels), `commands.rs` (`INSERT`,
`INSERT_BOX`, `fits`), `tags.rs`, `export_dialog.rs`, `files.rs`, `i18n.rs` and `tests/strings.rs`;
`crates/export/src/targets/mod.rs` (`Report`, `KeptCode`, `export_report`).

1. **Canvas.** An island draws as a box at its laid-out size (preview already gives it one, 48 px
   tall by default) with a label naming its syntax ("JSX code", "Vue template code", …; one
   `tr` string per syntax, in one function the whole editor uses) and nothing of its source. Its
   outline is distinct from a drawn box's dashed edge and keeps 3:1 contrast in both themes. Its
   AccessKit node has the role a canvas element has now and a name that starts with that label.
2. **Insert → "Code island…".** Asks the syntax in a dialog (a radio group of the nine, the
   default the open page's code syntax if it has one, else JSX), then adds an empty island where
   Insert adds anything, through `Command::Add`. Offered only where `fits` says an island may
   stand (not in an image). Esc closes the dialog and returns focus.
3. **Properties for an island.** The tag box shows "Code island" and can't change it: `tags::all`
   gets no island entry, so no element turns into an island or back (that would lose text or
   source). A read-only line names the syntax. The source is a multi-line monospace text field
   (`text_as_typed`, enough rows to read, wrapping off with a sideways scroll, since code lines
   matter), committing `SetIsland` the way text fields commit now; a refusal (over 64 KiB) shows
   its sentence beside the field and keeps what was typed. Layer name, width and height work as for
   any element; no text field, no layout group.
4. **Page code, in the page's own section** (the Pages area's properties for the open page): "Page
   code" with a syntax choice (none, or one of the nine) and the source field as in 3. Choosing a
   syntax with no code starts the source as that syntax's marker line alone; choosing none asks
   first if there is code, then sends `SetPageCode { code: None }`. A missing or doubled marker line
   is refused by edit; show its sentence and keep the text.
5. **Words.** `problems.rs` words `Problem::Island` ("{page}: holds {syntax label} WebCraft can't
   check.") and `Problem::CodeRuns` ("This site holds N pieces of code; they run when an exported
   project is built.", singular for one) through `tr`, and Island selects its element as other
   problems do. `control.rs` labels `SetIsland` "Changed the code of …" and `SetPageCode` "Changed
   the code of page …". Remove the two "WC-14b2" comments.
6. **The export's report, shown.** `write_styled_to` and `plan_site` return `Report`. The Export
   dialog's review step (export into a project) lists what stays behind: each kept island ("Home,
   element Hero: JSX code kept in the site file") and each unused page code, plus the Tailwind
   unmapped declarations, which are dropped today without a word (`apps/webcraft/src/desktop.rs`
   discards both). A plain export to a folder has no review step, so `Files::write_site` returns
   the report with the count, and the message `tell` gives after writing lists the same lines. The
   CLI prints each `KeptCode` on stderr as a warning beside the unmapped ones, for `export` and
   `export --into` both; exit codes don't change.
7. **Tests (kittest, keyboard-driven, accessibility check on):** insert an island by keyboard and
   find its canvas node by name; edit its source and undo; a refused over-cap source keeps the text
   and shows the sentence; no island in the tag box, and none offered inside an image; page code set,
   marker refused, set to none with the question; both problems' sentences and selecting from
   Problems; the Export dialog lists a kept island and an unmapped declaration; `strings.rs` passes
   with every new word through `tr`. CLI: a site with an island exported to plain HTML warns once
   per island; exported to React it doesn't.

**Don't:** parse, highlight or run island source; let island text reach the canvas; add a code
editor crate (the egui text field is the one way, rule 5); change export output.

**Done when:** `cargo xtask ci` passes with every golden file unchanged; the earlier real checks
pass; the reviewer runs the editor, inserts and edits an island and page code by keyboard, exports
to React and to plain HTML, and reads the accessibility tree for the new controls.

### WC-14c1: TSX as a code syntax · Sonnet (reviewed by the strongest model) · **done** (`0340016`)

Most React and Solid projects are TypeScript. Before WC-14c2 imports them, the model needs a place
for TSX code, and the React and Solid targets need to write it back, or a TypeScript project would
lose every island on its way out (`docs/design.md` §12.5, "TSX").

**May change:** `crates/model/src/code.rs` (two syntaxes); `crates/export/` (`Syntax`, the React and
Solid targets, `kept_code`); `crates/ui/` (the syntax lists and labels only); `crates/mcp/` and
`docs/schema/` (re-blessed); tests. Not the golden files of sites without TSX code.

**Read first:** `docs/design.md` §12.5; `crates/model/src/code.rs`; `crates/export/src/html.rs`
(`Syntax`, `island`, `island_placeholder`), `src/targets/mod.rs` (`kept_code`, `coded`),
`src/targets/react.rs`, `solid.rs`; `crates/export/tests/islands.rs`, `components.rs` (the real React
check with an island); `crates/ui/src/tags.rs` (`syntax_label`, `syntax_name`).

1. **Model.** `IslandSyntax` gains `Tsx` and `SolidTsx` (serde `tsx`, `solidTsx`), with the JSX
   marker line, the same caps, in `ALL` after their JSX twins.
2. **Which code a target writes as it is** becomes a set, not one syntax: replace
   `Syntax::island() -> Option<IslandSyntax>` with `Syntax::writes(self, IslandSyntax) -> bool`, used
   by the writer, `coded` and `kept_code` alike (one rule). Export's `Syntax` gains `Tsx` and
   `SolidTsx`, written exactly as `Jsx` and `SolidJsx` (same escaping, same attribute names); a `Tsx`
   writer writes `Jsx` and `Tsx` code verbatim (JSX is valid TSX), a `Jsx` writer only `Jsx`.
3. **The React and Solid targets choose their flavour from the site:** TypeScript when any island or
   page code is `Tsx` (React) or `SolidTsx` (Solid), else JavaScript as now, so every existing golden
   file is unchanged. In TypeScript every `.jsx` file is `.tsx` (`Layout.tsx`, the parts and the
   pages; `Stack::extension` in `react.rs`), every import names `.tsx`, the module script in each
   page's HTML entry included, and the project gains a `tsconfig.json` (strict, `jsx:
   "react-jsx"` or `"preserve"` with `jsxImportSource: "solid-js"`, `noEmit`, `moduleResolution:
   "bundler"`) and `typescript` in `devDependencies` (plus `@types/react` and `@types/react-dom` for
   React), each pinned to the current major on npm when you write it (check; don't recall). A `Jsx`
   island in a TypeScript project is written as it is; a `Tsx` island in a JavaScript project can't
   happen (it makes the project TypeScript). Every other target writes TSX code as the comment and
   reports it, as for any other syntax.
4. **Editor:** the Insert dialog and the page-code combo list the two new syntaxes ("TSX", "Solid
   TSX"), labels from `tags.rs` as the rest.
5. **Tests:** model round trip and marker for both; for React and Solid, a site with a `Tsx` island
   and `Tsx` page code exports `.tsx` files, a `tsconfig.json` and the dev dependencies, with both a
   `Jsx` and a `Tsx` island verbatim; plain HTML writes both as comments and reports them; a golden
   folder per flavour under `tests/golden/islands-tsx/`; and real checks: the React and the Solid
   TypeScript projects build with Vite and pass `tsc --noEmit` (an island holding a typed
   `useState<number>(0)` and a typed prop), and the React one renders.

**Don't:** strip or rewrite types; read the code; change the JavaScript projects' files.

**Done when:** `cargo xtask ci` passes with every earlier golden file unchanged, the earlier real
checks pass and the two new ones pass; the reviewer reads every line outside tests.

### WC-14c2: opening JSX and TSX projects · Sonnet (every line outside tests reviewed by the strongest model) · **done** (`9932d1d`)

`docs/design.md` §12.1 item 3, first bullet: a React, Preact or Solid project's source opens as a
site; what can be drawn becomes elements and styles through the HTML importer's own pipeline, and
what can't becomes islands and page code, so exporting it back to its own target loses nothing.

**May change:** `crates/import/` (a new module `jsx`, and `page.rs`/`lib.rs` only to take a tree
from it); the workspace `Cargo.toml` (`oxc_parser`, `oxc_ast`, `oxc_allocator`, `oxc_span` at the
current version, 0.160 when this was written; check crates.io first and take what is current; MIT;
`rust-version` up to what oxc needs, 1.98 for 0.160); `apps/webcraft-cli/` (`import` takes a
project); `crates/ui/` and `apps/webcraft/` only so Open Site Folder opens a project too (through the
same function); tests and fixtures. Not `crates/htmlread/` (it is shaped for craft-html, which has
no business knowing about islands), not the model, not export.

**Read first:** `docs/design.md` §12 all; `crates/import/src/lib.rs` (`import`), `page.rs` (`read`,
`map_element`), `folder.rs`, `tailwind.rs`, `report.rs`; `crates/htmlread/src/lib.rs` (`Tree`,
`Node`); `crates/export/src/targets/react.rs` and `solid.rs` (what WebCraft itself writes: the shape
a round trip must read); oxc's `oxc_parser` docs (`Parser::new(&allocator, source, SourceType)`).

1. **What a project is.** A folder with a `package.json` naming `react`, `preact` or `solid-js` in
   `dependencies` or `devDependencies`. Pages are the files, `.jsx`, `.tsx` or `.js` holding JSX,
   under `src/pages/`, `pages/` (both routed by file name: `index` is the home page, `about` and
   `about/index` are `about`, `blog/post` is `blog-post`, reported as flattened), and `app/` (the
   `page.jsx`/`page.tsx` of each folder; the root is `index`). A dynamic route (`[id]`, `[...all]`)
   isn't a page: skipped and reported. Solid when `solid-js` is a dependency, else React (Preact
   included). The stylesheet is the CSS the pages and their components import (`import
   "./style.css"`), in import order, each file once; with a Tailwind input (`@import
   "tailwindcss"`), the classes are read as WC-12d reads them. The caps of `read_folder` apply (files,
   bytes); `node_modules`, dot-folders and links are never read.
2. **Parsing.** Each file with oxc, its `SourceType` from its extension (`.tsx` TypeScript with
   JSX, `.jsx`/`.js` JavaScript with JSX). A file oxc can't parse is skipped and reported with oxc's
   first message. Before parsing, refuse a file nested deeper than 256 brackets (a cheap scan of
   `( [ { <`), so no input can exhaust the stack; oxc's parser recurses.
3. **A page's markup** is what its default export returns: a function declaration, arrow function
   or `export default` of a named function, with one `return` of JSX at its top level or a JSX
   arrow body. Fragments flatten. Anything else (no JSX returned, several returns) makes the file a
   page of one island holding the whole JSX it returns, or, with none, a skipped file, reported.
4. **JSX to elements.** Build an `htmlread::Tree` from the JSX and hand it to `page::read`, so tag
   mapping, content rules, classes and styles stay the HTML importer's (one way). Attributes:
   string literals, `{"…"}`, template literals without `${}` and numbers are text; `className` is
   `class`, `htmlFor` is `for`; JSX text follows JSX's whitespace rule (lines trimmed, line breaks
   dropped) with entities decoded. An island travels through the tree as an element whose name the
   HTML reader can never produce (`#island`, say) and an index into a table of sources; `page::read`
   turns it into `Tag::Island`. Nothing else in the tree differs from what `parse` gives.
5. **What becomes an island,** its `source` the exact text of the JSX node from the file (sliced by
   its span, never re-printed): an expression container (`{items.map(…)}`, `{ok && <p/>}`); an
   element with any attribute that isn't static text (an event handler, `style={{…}}`, a spread,
   `className={x}`) or with an expression among its children: the element as a whole; a component
   that can't be followed (below). Static text inside `{" "}` and `{"text"}` is text. Each island
   is reported once ("kept as code: …").
6. **Components.** A capitalised tag imported from a relative path inside the project is followed:
   its file is parsed and its returned JSX put where the tag stood. Its own `{children}` (or
   `{props.children}`) takes the tag's children; any other prop or JSX the component uses makes the
   tag an island instead (`<Card title="x" />`, verbatim). Imports from packages, namespaced tags and
   member tags (`<Foo.Bar>`) are islands. Bounded: 16 components deep, a cycle is an island, each file
   parsed once.
7. **Page code** is kept only when the page file holds anything beyond imports of components that
   were followed and the default export returning JSX: then `PageCode { syntax, source }`, the file
   with the returned JSX's span replaced by the marker line (indented as the JSX was), `Jsx`, `Tsx`,
   `SolidJsx` or `SolidTsx` by flavour and extension. Islands take the same syntax. So a project
   WebCraft wrote opens with no page code and no islands.
8. **Entry points:** `webcraft_import::project::read(dir, read_file) -> Result<(Site, ImportReport,
   Vec<Skipped>), FolderError>` and one `open_folder(dir, read_file)` that is the HTML folder reader
   for a folder without such a `package.json` and the project reader for one with it; the CLI's
   `import` and the editor's Open Site Folder both call `open_folder`.
9. **Tests:**
   - **Round trip, the bar:** every site in the export golden set and the islands golden set, written
     as React and as Solid (JavaScript, and TypeScript for the TSX set), opens and exports again
     byte for byte the same.
   - Hand-written fixtures (clean room, ours) under `crates/import/tests/projects/`: a Vite React TSX
     app with `useState`, a `map`, a condition, an event handler, a CSS import and a component with
     `children`; a Next-style `app/` folder; a Preact app; a Solid app. Each asserts the elements, the
     islands' exact sources, the page code and the report.
   - Each refusal and cap: a parse error, a 100,000-deep nesting (no crash, reported), a component
     cycle, a dynamic route, `node_modules` and a link never read, an over-size file.
   - A proptest feeding arbitrary text as a `.tsx` page: never panics.
   - Real check: the TSX fixture opens, exports to React, builds with Vite, passes `tsc --noEmit`,
     and renders the same text as the original built with Vite.

**Don't:** run, evaluate or rewrite code; print it back from the AST (slice spans); read
`node_modules`; add an importer path beside `page::read`.

**Done when:** `cargo xtask ci` passes with every golden file unchanged; the round trips and the
real check pass; the reviewer reads every line outside tests and opens the TSX fixture in the editor.

### WC-14d1: opening Vue and Svelte projects · Sonnet (every line outside tests reviewed by the strongest model) · **done** (`6e9c09e`; opened in the desktop editor 11-26)

`docs/design.md` §12.1 item 3, second bullet, for Vue single-file components and Svelte: a Vue or
Svelte project's source opens as a site the way WC-14c2 opens a React one, and exporting it back to
its own target loses nothing. Astro is WC-14d2, on the reader this brief builds.

**Decided (11-25), recorded in `docs/design.md` §12.1:** the markup of a `.vue` or `.svelte` file
is read by a new reader in `crates/import/`, not by `webcraft-htmlread`. htmlread lowercases tag
names, reads `<Card />` as an open `card` that swallows what follows, and keeps no offsets, and an
island's source must be the file's own text. It is also shaped for craft-html, which has no business
knowing about Vue. The new reader produces the intermediate tree that `jsx` already produces (`Jx`),
so component following, islands, caps and page code stay one way (`jsx::expand`, `project.rs`).
htmlread still reads what that tree becomes, through `page::read`, as before.

**May change:**
- `crates/import/`: a new module `template` (the reader); `project.rs` (more flavours, page roots,
  the loader); `jsx.rs`, only to share its types, `parse`, and the sized thread with the new reader.
  Renaming `Jx` and its variants to neutral names is fine if it is done everywhere.
- `crates/export/src/html.rs` and `targets/vue.rs`: the `v-pre` fix in step 7, and nothing else.
- `crates/export/tests/golden/islands/vue/`: changed by that fix only. The diff is read before the
  commit; no other golden file changes.
- Tests and fixtures.

Not `crates/htmlread/`, not the model, not the CLI or editor: they already call `open_folder`.

**Read first:**
- `docs/design.md` §12 all.
- `crates/import/src/project.rs` and `jsx.rs` (`Jx`, `Loader`, `expand`, `parse`, `MAX_PARSE_BYTES`,
  the sized thread).
- `crates/import/src/page.rs` (`ISLAND_TAG`, `read`).
- `crates/export/src/targets/vue.rs`, `svelte.rs`, `vite.rs` and `html.rs` (`Syntax::Vue`,
  `Syntax::Svelte`, `root_attribute`): the shape a round trip must read.
- `crates/export/tests/golden/{vue,svelte}/`, `golden/islands/{vue,svelte}/`.
- `crates/import/tests/projects.rs`, `project_roundtrip.rs`, `real_check.rs` (the WC-14c2 tests to
  copy).
- oxc's `Parser::parse_expression`.

1. **What a project is.** `open_folder` gains three flavours from `package.json`:
   - **Svelte:** `svelte`, or `@sveltejs/kit`.
   - **Vue:** `vue`, or `nuxt`.
   - React and Solid, as now.

   If the manifest names more than one, the first in that order wins (Astro will come before all of
   them in WC-14d2). The report names the others: their components are kept as code.

   Pages, routed by file name as WC-14c2 routes them:
   - `src/pages/` and `pages/`, for Nuxt as well: `.vue` or `.svelte` files.
   - SvelteKit's `src/routes/`: the `+page.svelte` of each folder; the root is `index`. A
     `(group)` folder drops out of the route, as SvelteKit does. `+layout.svelte` isn't read yet;
     the report says so once.
   - When no root holds a page, `src/App.<ext>` is the home page: Vite's starter shape. This holds
     for every flavour, so React's and Solid's `src/App.jsx` and `src/App.tsx` too.

   A dynamic route (`[id]`), the caps, `node_modules`, dot-folders and links work as WC-14c2 does.
   So do the pages' shell HTML files and their linked stylesheets.
2. **A component file's parts.**
   - **Vue:** the top-level `<template>`, `<script>` and `<script setup>` (`lang="ts"` reads as
     TypeScript), and `<style>` blocks. A `<template lang>` other than `html` (Pug, say), or no
     `<template>`, means the file is skipped and reported.
   - **Svelte:** the top-level `<script>` blocks (`module` or `context="module"` included,
     `lang="ts"` as above) and `<style>` blocks. Everything else is markup. If a block stands
     between two pieces of markup, the file is skipped and reported.
   - **Scripts:** each is parsed with `jsx::parse` on the sized thread, under the same 128 KiB cap
     for the whole file, for its imports and whether it holds anything else.
3. **The reader** turns markup into `Jx`. It must be iterative, keep offsets into the file, and
   keep the case of names.
   - `<X />` ends itself. Void elements end themselves. Any other element ends at its closing tag;
     a missing one is closed at the parent's end, and the report says so.
   - Comments are dropped. Text is read as HTML reads it: entities decoded, whitespace left for
     `page::read` to collapse.
   - Open elements are capped at `jsx::MAX_NESTING`; a deeper file is skipped and reported. No
     input can exhaust the stack or run long, and every loop advances.
   - Per syntax:
     - **Vue.** `{{ … }}` in text runs to the next `}}`, as Vue's own tokenizer reads it, and is
       an expression (`Jx::Island { expr: true }`). An unclosed `{{` is text.
       `{{ '…' }}` or `{{ "…" }}`, whose whole expression is one string literal, is that text, as
       `{"…"}` is in JSX.
       An element carrying any `v-` directive other than `v-pre`, or any `:x`, `@x` or `#x`
       attribute, is an island as a whole: that covers `<template v-if>`, `v-for`, `v-model`,
       `v-slot` and `v-bind="…"`. So is `<component>`, a `<slot>` with a name or props, and
       `<slot>` anywhere but in a component being followed.
       `v-pre` is dropped from the element. Inside it, everything is text and static markup:
       `{{` is text there, as Vue reads it.
     - **Svelte.** Text and attribute values hold `{…}` expressions. Find each one's end with a
       scanner that knows strings, template literals with nested `${}`, comments, and the usual
       places a regular expression may start. Then check the span with `parse_expression` on the
       sized thread. If it doesn't parse, the file is skipped and reported with oxc's first
       message, so a span the scanner got wrong is never read silently.
       - A text `{…}` is an expression island, except that a string literal is its text.
       - A block, `{#if}`…`{/if}`, `{#each}`, `{#await}`, `{#key}` or `{#snippet}`, with its
         `{:else}` parts, is one expression island from `{#` to the end of its `{/…}`. Blocks
         nest: match the closing one.
       - A tag `{@html}`, `{@const}`, `{@debug}` or `{@render x()}` is an expression island,
         except `{@render children()}` and `{@render children?.()}`, which are the slot in a
         component being followed.
       - An element with an attribute that isn't static text is an island as a whole. That covers
         `{x}` inside a value, shorthand `{name}`, `{...spread}`, `onclick={…}`, `bind:`, `class:`,
         `style:`, `use:`, `on:` and `transition:`. So is any `svelte:` element.
       - `<slot />` in a component being followed is the slot; elsewhere it is an island.
     - **Both.** A capitalised tag, or a kebab-case one matching an import's binding, is
       `Jx::Use`. A tag that matches no import is an island, which covers Vue's and Nuxt's
       built-ins and auto-imported components, and Svelte's components passed as props. An element
       whose children hold an expression follows `jsx::expand`'s rule as built: one expression on
       its own stays its own island, and text mixed with code makes the whole element one. Each
       island's syntax is `Vue` or `Svelte`.
4. **Components** are followed as in WC-14c2, from relative imports of the same language only. A
   `.jsx` file in a Vue project is an island. A component is followed only when it holds no code of
   its own:
   - **Vue:** a component with no script, or a `<script setup>` of imports of followed components
     and stylesheets.
   - **Svelte:** the same, plus exactly one `let { children } = $props();`.

   So the layouts WebCraft writes are followed: their `<slot />` and `{@render children?.()}` take
   the tag's children. Any prop makes the tag an island. Depth, cycles and the work cap work as now.
5. **Styles.** A `<style>` block (plain CSS, with no `lang` or `lang="css"`) is read into the
   stylesheet, after the CSS that file imports, each file once.
   - A `scoped` Vue block, or any Svelte block, is reported once per file: "its styles now apply to
     the whole site".
   - A block using `v-bind(`, `:global`, `:deep`, `::v-deep`, `:slotted` or `:root`, or with any
     other `lang`, isn't read. It stays in the page's code and is reported.

   Styles in a component file that isn't followed stay there.
6. **Page code** follows WC-14c2's rule. The file becomes page code unless it holds only the parts
   below:
   - its markup;
   - imports of followed components and stylesheets;
   - style blocks that were read.

   The page code is the file without those imports and read blocks, with the markup replaced by the
   marker, indented as the markup was. For Vue, the marker replaces what the `<template>` holds. A
   lone `div` with no attribute stays in the code and the marker replaces what it holds, as in
   JSX. The syntax is `Vue` or `Svelte`. A project WebCraft wrote opens with no page code and no
   islands.
7. **The export fix this needs.** Today the Vue target puts `v-pre` on every top-level element, even
   one holding a Vue island, so Vue never compiles that island
   (`golden/islands/vue/src/pages/Index.vue`: the `v-for` sits inside `<main v-pre>`).
   - `v-pre` goes on the topmost elements that hold no `Vue` island.
   - An element that holds one gets no `v-pre`, and the rule applies again to its children.
   - Text written outside any `v-pre` element has `{` and `}` written as `&#123;` and `&#125;`, as
     the Astro target writes them.

   Sites without Vue islands are written exactly as today. The real check below proves both: the
   island runs, and a text holding `{{` shows as written.
8. **Tests:**
   - **Round trip, the bar:** every site in the export golden set and the islands golden set,
     written as Vue and as Svelte, opens and exports again byte for byte the same. The exception is
     WC-14c2's, which reaches its fixed point after one round.
   - Hand-written fixtures (clean room, ours) under `crates/import/tests/projects/`, each asserting
     the elements, the islands' exact sources, the page code and the report:
     - a Vite Vue app with `<script setup lang="ts">`, `ref`, `v-for`, `v-if`, `@click`,
       `{{ }}`, a scoped style and a component with a `<slot />`;
     - a Nuxt-style `pages/` folder with an auto-imported component;
     - a Vite Svelte 5 app with `$state`, `{#each}`, `{#if}`, `onclick`, a style and a component
       with `{@render children?.()}`;
     - a SvelteKit `src/routes/` folder with a `(group)` and a `[slug]`;
     - a starter with only `src/App.vue`, and one with only `src/App.jsx`.
   - Refusals and caps:
     - unbalanced Svelte braces, and a brace inside a string, a template literal and a regular
       expression;
     - a Svelte expression oxc refuses;
     - a 20,000-deep nesting in each syntax: refused, no crash;
     - a block between two pieces of Svelte markup;
     - Pug;
     - a component cycle.
   - A proptest feeding arbitrary text as a `.vue` page and as a `.svelte` page: never panics.
   - The `v-pre` fix: a golden test, and an export unit test with `{{` in text next to an island.
   - **Real checks:** the Vue fixture and the Svelte fixture each open and export to their own
     target. The export builds with Vite and renders, with the framework's server renderer through
     Vite (`vue/server-renderer`, `svelte/server`), the same text as the original rendered that
     way. The Vue islands golden site builds, and its rendered text shows the `v-for`'s items and
     the literal `{{`.

**Don't:**
- run, evaluate or rewrite code;
- re-print code from a tree: slice spans;
- parse templates with htmlread;
- add a second path into `page::read`;
- change any golden file but `islands/vue`.

**Done when:**
- `cargo xtask ci` passes, and only `islands/vue` changed among the golden files.
- The round trips pass.
- The earlier real checks pass, and the new ones too.
- The reviewer has read every line outside tests and opened the Vue fixture in the editor.

### WC-14d2: opening Astro projects · Sonnet (every line outside tests reviewed by the strongest model) · **done** (`6e01d7e`; not yet opened in the desktop editor). **Follow-up:** a page that follows a layout and also has page code loses the layout's title and `<html>` shell on export (the model keeps them; the Astro target writes coded pages without a layout), a design call

`docs/design.md` §12.1 item 3, second bullet, for Astro, on WC-14d1's reader. Starts after WC-14d1
is merged.

**May change:** `crates/import/` (`template`, `project.rs`); tests and fixtures. Not htmlread, the
model, or export.

**Read first:**
- WC-14d1 as built.
- `crates/export/src/targets/astro.rs`; `golden/astro/` and `golden/islands/astro/`.
- `project.rs`: `shell_of` and `shell_into`, how a shell's title, language and stylesheets reach a
  page.

1. **What a project is:** `astro` in `package.json`, ahead of every other flavour. The report names
   the other frameworks the project uses; their components are islands.

   Pages are the `.astro` files under `src/pages/`, routed as before.
   - Files whose name starts with `_` are left out silently, as Astro does.
   - `.md`, `.mdx` and `.html` pages, and `.js` and `.ts` endpoints, are skipped and reported.
   - A `[param]` route is skipped and reported.
2. **A file:** front matter between a first line `---` and the next line `---`, parsed with
   `jsx::parse` as TypeScript. Then markup, read by WC-14d1's reader in an Astro mode:
   - **Expressions:** `{…}` in text and attributes is JavaScript with JSX inside. The scanner
     enters markup at a `<` where an expression may start, and inside that markup it ignores
     quotes in text and reads `{` as JavaScript again. Each span is checked with
     `parse_expression`, JSX and TypeScript on.
   - **Islands:** text `{…}` is an expression island, a string literal is text, and
     `{items.map(…)}` is one island. An element with an attribute that isn't static text is an
     island as a whole. That covers `attr={…}`, `{…spread}`, shorthand `{name}`, `class:list`,
     `set:html`, `set:text`, `define:vars` and `client:*`.
   - `is:raw` content is text. `<script>` is an island. `<style>` is read into the stylesheet as
     WC-14d1 reads Svelte's: scoped by default, reported, and `is:global` without the report.
3. **Layouts.** A component whose markup is a whole document (`<html>`) is a layout. It is followed
   when:
   - its own code is only imports of followed components and one `const { … } = Astro.props;`;
   - each prop it uses stands only as `{name}` inside `<title>`;
   - every prop the page gives it is a string literal, or a front-matter `const` bound to one.

   Its `<slot />` takes the tag's children, the `title` prop becomes the page's title, and its head
   (language, stylesheet links) is read as WC-14c2 reads a shell page.
   A stylesheet link resolves into `public/`: `style.css` and `/style.css` are `public/style.css`.

   Any other component with props is an island, until WC-14f.
4. **Page code** follows WC-14d1's rule. The front matter's imports of followed components and
   stylesheets don't count, and nor does a `const` that is only a prop given to the followed layout.
   Page code is the file with those dropped and the markup replaced by the marker, syntax `Astro`.
   A project WebCraft wrote opens with none.
5. **Tests:**
   - Round trip of the export golden set and the islands golden set written as Astro, byte for
     byte, with WC-14c2's exception.
   - Hand-written fixtures, each asserting elements, islands, page code and report:
     - an Astro app with a layout, a `{items.map(i => <li>{i}</li>)}`, a `<p>it's {x}</p>`, a
       `client:load` component, a scoped style and `[slug].astro`;
     - an Astro project that also uses React.
   - Refusals: an expression oxc refuses, unbalanced braces, deep nesting, no closing `---`.
   - A proptest feeding arbitrary text as an `.astro` page: never panics.
   - Real check: the fixture opens, exports to Astro, and `astro build` of the original and of the
     export give the same text in each page's HTML.

**Don't:** as WC-14d1.

**Done when:**
- `cargo xtask ci` passes with every golden file unchanged.
- The round trip and the real checks pass.
- The reviewer has read every line outside tests and opened the Astro fixture in the editor.

### WC-14e1: opening Eleventy and Jekyll sites (Nunjucks and Liquid) · Sonnet (every line outside tests reviewed by the strongest model) · **done** (`35c9b98`; hostile files timed; fixture opened through the CLI, not the desktop editor, which another window had focus in)

`docs/design.md` §12.1 item 3, third bullet, for the two template languages that come with front matter and
layouts: an Eleventy or Jekyll site's source opens as a site, and exporting it back to its own target loses
nothing. Hugo and askama are WC-14e2, on the reader this brief extends.

**Before you start:** re-read `tasks/QUEUE.md` in n3xu5-rs. If its row says another session has taken this,
stop. WC-14d1 and WC-14d2 were each built twice.

**May change:**
- `crates/import/`:
  - `template.rs`: the Nunjucks and Liquid dialects, in the existing scanner;
  - `project.rs`: the two site kinds, their pages, layouts and includes;
  - `jsx.rs` and `lib.rs`: only as needed to share what exists.
- `crates/export/src/targets/eleventy.rs`, for the fix in step 7, and the Eleventy golden files it changes.
- Tests and fixtures.

Not htmlread, the model, the editor or the CLI: they call `open_folder` already. No new crate: the front
matter needs a few scalar keys (step 2), not a YAML reader.

**Read first:**
- `docs/design.md` §12, all of it, with every "As built" paragraph.
- `crates/import/src/template.rs` and `project.rs` as they are: the Astro layout and shell handling is the
  model for this brief's layouts.
- `crates/export/src/targets/eleventy.rs` and `jekyll.rs`, `targets/mod.rs` (`coded`, `content`) and
  `html.rs` (`Syntax::Nunjucks`, `Syntax::Liquid`: text braces are written `&#123;` and `&#125;`).
- `crates/export/tests/golden/{eleventy,jekyll}/` and `golden/islands/{eleventy,jekyll}/`: what a round trip
  must read.
- The engines' own documentation for tag and block syntax (Nunjucks templating, Liquid tags, Jekyll
  layouts and includes, Eleventy layouts and template languages).

1. **What a site is.** `open_folder` checks for each kind in this order:
   1. **Eleventy:** a `package.json` naming `@11ty/eleventy`, after the frameworks that are there now.
      - Its pages are the template files outside `_includes/`, `_data/`, `_site/`, `node_modules` and
        dot folders. The kinds are `.njk` (Nunjucks), `.liquid` (Liquid) and `.html`.
      - An `.html` file is Liquid, Eleventy's default, unless an Eleventy config file
        (`eleventy.config.{js,mjs,cjs}` or `.eleventy.js`) holds the literal text
        `htmlTemplateEngine: "njk"` (or `'njk'`). The config is searched as text, never run. WebCraft's
        own export writes exactly that.
      - If the config sets `dir` or `layout` aliases, the report says once that they aren't read.
   2. **Jekyll:** a `_config.yml` or `_config.toml` at the top of the folder.
      - Its pages are the `.html` files that start with front matter, outside folders whose names start
        with `_`, `vendor`, `node_modules` and dot folders.
      - An `.html` file with no front matter is a page Jekyll copies as it is. It is read with no
        delimiters, so it gets no islands.
      - `_posts/` and other collections are reported once, not read.

   Then, as now, a framework project, else a folder of HTML.

   Page names follow the file path as the other projects route them: `index` is the home page, and
   `blog/post.html` is `blog-post`, reported as joined. A file that is `index.html` inside a folder takes
   the folder's name.

   In every kind:
   - Markdown, `.11ty.js`, `.webc`, `.pug`, `.hbs`, `.ejs` and other template languages are skipped,
     reported once per kind.
   - A page whose name contains `{{` or `{%`, or whose front matter has `pagination`, is a page that stands
     for many. It is skipped and reported.
   - The caps, skipped folders and links work as `read_project` does now.
2. **Front matter:** the text between a first line `---` and the next line `---`.
   - Only these top-level scalar keys are read: `title`, `layout`, and in Eleventy `permalink`. A value is
     `"…"` (with `\"` and `\\`), `'…'` (with `''`), or bare text to the end of the line.
   - `title` is the page's title, and `layout` names its layout (step 4).
   - A `permalink` of `/<the page's file name>` is WebCraft's own and is dropped. Any other permalink is
     reported, since export writes its own.
   - Every other key, and any value that isn't a scalar on one line, is reported as not kept, with its
     key. Export writes its own front matter, so these can't live in the page's code. A front matter that
     never closes means the file is skipped and reported.
3. **The dialects.** The existing scanner gains Nunjucks and Liquid: one markup reader, not a second.
   - **Delimited regions** are `{{ … }}`, `{% … %}`, and in Nunjucks `{# … #}`. Each has whitespace-control
     forms (`{{-`, `-}}`, `{%-`, `-%}`). A region ends at its closing delimiter outside a string literal
     (`"…"`, `'…'`), so `{% if a > b %}` holds a `>` and `{{ "}}" }}` holds a `}}`. A region is a unit: in
     text, a `<` inside it starts no tag, and inside a start tag, a `>` inside it doesn't end the tag. A
     region that never closes means the file is skipped and reported.
   - `{{ … }}` is an expression island, except one whose whole expression is a single string literal,
     which is that text. A filter on it (`{{ "a" | upcase }}`) makes it an island.
   - **Comments** (`{# #}`, Liquid's `{% comment %}…{% endcomment %}`) are dropped, as HTML comments are.
   - **Raw blocks** are `{% raw %}…{% endraw %}`, and `{% verbatim %}` in Nunjucks. Their inside is read as
     markup with no delimiters, and the raw tags are dropped. Text in it comes back with braces as
     references, which every engine shows as written.
   - **Blocks:** a tag that opens a block runs, with its middle tags, to its matching end tag. Middle tags
     are `else`, `elif`/`elsif`/`elseif`, `when`, `empty`.
     - The openers are a fixed list per dialect:
       - Nunjucks: `if`, `for`, `asyncEach`, `asyncAll`, `macro`, `call`, `filter`, `block`, and `set`
         with no `=`;
       - Liquid: `if`, `unless`, `case`, `for`, `tablerow`, `capture`, and Jekyll's `highlight`.
     - Any other tag `{% name … %}` opens a block when an `{% endname %}` closes it, which covers plugins.
       Find which tags close by matching on a stack, from an index of end tags built in one pass. Nothing
       may search the rest of the file once per tag.
     - A block is one expression island, from its opening tag to the end of its end tag.
     - If the elements inside a block don't balance, the block alone can't be a piece of the tree. A common
       example is `{% if a %}<div class="x">{% else %}<div class="y">{% endif %}…</div>`. Then the
       smallest element holding the block and the tags it leaves open or closes is an island as a whole.
       If that would be the page's whole markup, the markup is one island, and the report says so.
   - **Any other tag** (`{% include %}`, `{% set x = 1 %}`, `{% assign %}`, `{% liquid … %}`) is an
     expression island of its own.
   - An element with a delimited region anywhere in its start tag (`class="{{ c }}"`,
     `<p {% if a %}hidden{% endif %}>`) is an island as a whole.
   - Blocks and elements share the nesting cap (`MAX_NESTING`). A deeper file is skipped and reported. An
     end tag with no opener means the file is skipped and reported with the tag. Each island's syntax is
     `Nunjucks` or `Liquid`, from the file's dialect.
4. **Layouts and includes.** They are the shell and the parts, as an Astro layout is now.
   - **Finding a layout:** a page's `layout` resolves inside `_includes/` (Eleventy; `.njk`, `.liquid` or
     `.html` added when the name has no extension) or `_layouts/` (Jekyll).
   - **When it is followed:** a layout is followed when its markup is a whole document holding:
     - exactly one content slot, `{{ content | safe }}` or `{{ content }}`;
     - a title that is `{{ title }}` or `{{ page.title }}`, bare or with `| escape`;
     - includes of parts that can themselves be followed;
     - nothing else that is code.

     Its head (language, stylesheet links) is read as a shell is now. A stylesheet link resolves from the
     top of the folder.
   - **Layout chains:** a layout with front matter of its own (`layout: base`) is followed through that
     chain, bounded as components are (16 deep, cycles refused).
   - **Includes:** an include of a file in `_includes/` with no arguments is followed when the file holds
     no code: `{% include "parts/x.njk" %}` in Nunjucks, `{% include x.html %}` in Jekyll's Liquid. Its
     markup stands where the tag stood. Any other include is an island.
   - **When a layout can't be followed:** the page is its own markup, and the report names the layout and
     why. Export will write WebCraft's own layout for it.
5. **Page code.**
   - A page with no code of its own gets none. Its own code would be a tag outside its markup, or a block
     the markup doesn't hold. A page WebCraft wrote is front matter plus markup, and opens with no page
     code and no islands.
   - Otherwise the page code is the file after its front matter, with the markup replaced by the marker,
     indented as the markup was.
   - **Where the markup is:** for a Nunjucks page that `{% extends %}` a layout and fills
     `{% block content %}`, it is what that block holds, and the layout named in `extends` is followed as
     in step 4. A lone `div` with no attribute stays in the code, and the marker replaces what it holds, as
     in the other projects.
   - This is what export writes back: Eleventy writes `title` and `permalink` and then the code, and Jekyll
     writes `title` and then the code. So the code of a page in the islands golden set opens as the same
     code.
6. **Styles:** the CSS the shell links, each file once, in order, as now. A Tailwind input is read as
   WC-12d reads it.
7. **The export fix this needs.** The Eleventy target writes a page with code as
   `{% extends "layouts/base.njk" %}` plus `{% block content %}`. But `base.njk` has no such block, only
   `{{ content | safe }}`, so Eleventy builds that page with an empty body. Checked on 11-27: the islands
   golden site's `index.html` builds with only the header.
   - `base.njk` puts the content as `{% block content %}{{ content | safe }}{% endblock %}`, so both kinds
     of page work.
   - The Eleventy goldens change by that line only. Read the diff.
8. **Tests:**
   - **Round trip, the bar:** every site in the export golden set and the islands golden set, written as
     Eleventy and as Jekyll, opens and exports again byte for byte the same. The exception is the earlier
     one: page code with markup of its own settles after one round.
   - **Hand-written fixtures** (clean room, ours) under `crates/import/tests/projects/`. Each asserts the
     elements, the islands' exact sources, the page code and the report.
     - **Eleventy:** `.njk` pages, with a `for`, an `if` with unbalanced `<div>`s, a filter, an include,
       a layout chain, a `.liquid` page, a Markdown page and a paginated one.
     - **Jekyll:** a `default` layout over a `base` one, `{% include %}`, `{% assign %}`,
       `{% capture %}`, `{% raw %}` holding `{{`, a `highlight` block, `_posts/`, and a static `.html`
       file.
   - **Refusals and caps:**
     - a region that never closes, including one whose closing delimiter sits only inside a string;
     - an end tag with no opener;
     - nesting 20,000 deep, in blocks and in elements;
     - a front matter that never closes;
     - a layout cycle;
     - a file over the cap.
   - **Speed:** each of these files, 120 KiB, opens or is refused in under a second in release (time them;
     the reviewer will):
     - 40,000 `{{ a }}`;
     - 10,000 distinct tags `{% xN %}` that never close;
     - 10,000 `{% if %}` with one `{% endif %}`;
     - thousands of unclosed elements.
   - **A proptest** feeding arbitrary text as a page of each dialect: never panics.
   - **Real checks:**
     - The Eleventy fixture and the Jekyll fixture each build with their engine (`eleventy` and `jekyll`
       are in `~/.cache/webcraft-tools/bin`). Each then opens, exports to its own target and builds again.
       Each page's text must match the original build's.
     - The islands golden site exported to Eleventy builds, and its `index.html` shows "Island site": the
       step-7 fix.

**Don't:**
- run or evaluate templates;
- read a config file as code;
- re-print code from a tree: slice spans;
- parse templates with htmlread;
- add a second markup reader;
- change any golden file but the Eleventy ones, and those only by step 7.

**Done when:**
- `cargo xtask ci` passes.
- The round trips pass.
- The earlier real checks and the new ones pass.
- The reviewer has read every line outside tests, timed the hostile files, and opened the Eleventy fixture
  in the editor.

### WC-14e2: opening Hugo sites and askama templates (Go templates and Jinja) · Sonnet (every line outside tests reviewed by the strongest model) · **done** (`ea67405`; hostile files timed; fixture opened through the CLI, not the desktop editor). **Follow-up:** a coded Hugo page is written whole into its own template while the base still draws the shared parts, so they show twice (an export behaviour that predates this; the same layout-plus-code design call as WC-14d2's and Jekyll's)

The rest of §12.1 item 3's third bullet, on WC-14e1's dialects. It starts after WC-14e1 is merged. Before
you start, re-read the queue row.

**May change:**
- `crates/import/`: `template.rs` (two more dialects) and `project.rs`;
- `crates/export/src/targets/hugo.rs`, for step 5 only, and the Hugo golden files it changes;
- tests and fixtures.

**Read first:**
- WC-14e1 as built;
- `crates/export/src/targets/hugo.rs` and `askama.rs`;
- `golden/{hugo,askama}/` and `golden/islands/{hugo,askama}/`;
- Hugo's documentation on base templates, blocks, partials and its lookup order;
- askama's documentation on template syntax (inheritance, `match`, whitespace control).

1. **What a site is.** The checks follow WC-14e1's.
   - **Hugo:** a `hugo.toml`, `hugo.yaml`, `hugo.json`, or a `config.toml` beside a `content/` or
     `layouts/` folder.
     - Its pages are the `.html` files under `content/`. `_index.html` is its folder's page; the top one
       is `index`.
     - Markdown content is reported once.
     - Front matter is `+++` (TOML) or `---`, with the scalar keys `title` and `layout` read as in WC-14e1
       (TOML: `key = "…"`), and every other key reported.
   - **askama:** a `Cargo.toml` whose `[dependencies]` names `askama` (read as lines of text, never run),
     with a `templates/` folder (or the folder an `askama.toml` names as `dirs`, read the same way).
     - Its pages are the templates that `{% extends %}` another and that no template extends or includes.
       The rest are layouts and parts.
     - A page's name is its file's name.
2. **The dialects.**
   - **Go templates:** the actions are `{{ … }}`, with `{{-` and `-}}`. Strings are `"…"` with escapes,
     raw `` `…` ``, and `'c'`. Comments are `{{/* … */}}`, with trim markers, and are dropped.
     - The block openers are `if`, `range`, `with`, `define`, `block`; middle tags are `else` and
       `else if`/`else with`; `{{ end }}` closes any opener.
     - `{{ .Content }}`, `{{ partial "x.html" . }}` and `{{ template … }}` are islands outside a layout.
     - A string literal alone is text, as in WC-14e1.
   - **Jinja (askama):** WC-14e1's Nunjucks rules, plus:
     - whitespace forms `{%+`, `{%~`, `~%}` and the same on `{{` and `}}`;
     - `{% match %}`…`{% endmatch %}` with `{% when %}`;
     - `{% let %}` as a single tag;
     - `{% macro %}` and `{% call %}`.
     - Islands take `GoTemplate` or `Jinja`.
3. **Layouts.**
   - **Hugo** chooses a page's template: the page's own `layout` in `layouts/_default/<layout>.html`, else
     `layouts/index.html` for the home page and `layouts/_default/single.html` for the rest. That
     template's `{{ define "main" }}` is read:
     - `{{ .Content }}` alone means the page's markup is its content file;
     - anything else is the page's code (step 4).
     - The base is `layouts/_default/baseof.html`. It is followed when it is a whole document with one
       `{{ block "main" . }}{{ end }}`, a `{{ .Title }}` title and `{{ partial "x.html" . }}` parts that
       hold no code, read from `layouts/partials/`.
     - `hugo.toml`'s `languageCode` or `locale` is the language when the base has no `lang`.
     - Stylesheet links resolve into `static/`.
   - **askama:** the template a page extends is followed when it is a whole document with
     `{% block title %}{% endblock %}`, one `{% block content %}{% endblock %}`, and includes of parts
     that hold no code. The page's `{% block title %}` text is its title and `{% block content %}` holds
     its markup. Links resolve into `static/`.
4. **Page code.** The rule is WC-14e1's, shaped by what export writes back:
   - **Hugo:** a page whose template is its own (a `layout` in its front matter, or a home page whose
     `layouts/index.html` isn't WebCraft's one line) has that template as its page code. The markup is
     what `{{ define "main" }}` holds, and the content file's body must then be empty. A content file
     with a body as well as such a template keeps the template as an island-only page and is reported.
   - **askama:** a page that is more than `extends`, a title block and a content block is page code: the
     whole template with the content block's inside replaced by the marker.
5. **The export fix:** Hugo 0.158 and later deprecate `languageCode` in favour of `locale` (a real build,
   11-27). The Hugo target writes `locale`. Check the current Hugo first, and if `locale` isn't what it
   documents, say so instead. The Hugo goldens change by that line.
6. **Tests:**
   - The round trip of both golden sets as Hugo and as askama, with WC-14e1's exception.
   - Fixtures:
     - a Hugo site with `baseof`, partials, a `range`, a `with`, a page with its own `layout`, and
       Markdown content;
     - an askama crate with a base, parts, a `match`, `{% let %}` and a template that is only a part.
   - The refusals, caps, speed files and proptest of WC-14e1, for both dialects.
   - **Real checks:**
     - The Hugo fixture builds with `hugo` (in `~/.cache/webcraft-tools/bin`), opens, exports to Hugo,
       builds again, and shows the same text, with no deprecation warning from the export.
     - The askama fixture opens, exports to askama, and `cargo check` passes on a scratch crate with the
       README's structs, like the existing askama real check.

**Don't:** as WC-14e1.

**Done when:**
- `cargo xtask ci` passes.
- Only the Hugo goldens changed, by step 5.
- The round trips and the real checks pass.
- The reviewer has read every line outside tests, timed the hostile files, and opened the Hugo fixture in
  the editor.

### WC-14e3: pages with both a layout and code, in every template target · Sonnet (every line outside tests reviewed by the strongest model) · **done** (`f1be5cf`; built pages read: one header, title, stylesheet in Astro, Eleventy, Hugo and Jekyll)

**Why.** A page with code is exported as its code with the page's *whole* body at the marker, including the
shared parts, and with no layout around it. In the template targets that breaks pages that have both a
layout and code:
- **Astro** loses the layout and its `<html>` shell: no title, no stylesheet.
- **Jekyll** loses `layout:`, so the same happens.
- **Hugo** and **Eleventy** draw the shared parts twice: once from the body at the marker, once from the base
  template.
- **askama** draws them twice too when the page's code extends the base.

The importer was shaped around this. It reads an Eleventy or askama page that `{% extends %}`, and a Hugo
page with its own template, through the layout for the shell only, so that a round trip doesn't grow by a
header each time.

**Decided (11-28, recorded in `docs/design.md` §12.5):** at the marker, a template target writes what it
writes for a page without code. That is the page's own content (`content_in`), inside the target's own
layout, so the layout draws the parts once. Per target:

| Target | A page with code is written as |
|---|---|
| **Hugo** | its code (the page's own template) with the page's own content at the marker. The base template always wraps it. |
| **Jekyll** | front matter `layout: default` and `title`, then its code with the page's own content at the marker. |
| **Eleventy** | If the code holds an `{% extends %}` tag: front matter `title` and `permalink`, then the code with the page's own content at the marker. Otherwise front matter `layout: layouts/base.njk`, `title` and `permalink`, then the same. Eleventy would apply both a front-matter layout and `extends`. |
| **askama** | If the code holds an `{% extends %}` tag: the code with the page's own content at the marker. Otherwise as now: the code with the whole body. A template with no `extends` has no other way to have a layout. |
| **Astro** | The front matter of the code, with `import Base from '../layouts/Base.astro';` as its first line (front matter is added when the code has none). Then `<Base title="…">` (the title as a literal, escaped as attribute text), the code's markup with the page's own content at the marker, and `</Base>`. A layout must be outermost in Astro, so it wraps the code's markup, not the marker. A page whose code's markup holds an `<html>` element is a document of its own and is written as now. |
| **React, Solid, Vue, Svelte, Web Components, HTML** | Unchanged. The Vite targets mount each page alone, so the whole body is right, and the others write no code. |

- **Finding a tag** in code means scanning the code's text for `{%`, optional `-+~` and spaces, then the word
  `extends`. It is never parsed further.
- **The Astro layout** is always `src/layouts/Base.astro`: `Base` is a reserved name, never a page's or a
  part's. The import line is exactly the one pages without code get. The title is a literal attribute, not a
  `const`, so nothing new is named in the developer's own code.
- **A site with no shared parts** has the whole body as each page's own content, so its output doesn't
  change.

**May change:**
- `crates/export/src/targets/`: `mod.rs` (`coded` takes the markup to write, or a sibling does), and
  `astro.rs`, `jekyll.rs`, `eleventy.rs`, `hugo.rs`, `askama.rs`.
- The `islands` golden folders of those five targets: read the diff.
- `crates/import/src/project.rs` and `template.rs`, only for the import side below.
- `docs/design.md` §12.5.
- Tests.

Not the Vite targets or their goldens.

**Read first:**
- `docs/design.md` §12.1 (every "As built") and §12.5.
- `crates/export/src/targets/mod.rs` (`coded`, `content_in`, `framing`) and the five targets.
- `crates/import/src/project.rs`: `page_site`, `page_hugo`, the Astro layout path (`PageLayout`).
- `golden/islands/{astro,jekyll,eleventy,hugo,askama}/`.

1. **Export,** as the table says.
2. **Import, so the round trip holds.** A page with code is read through its layout's body as well as its
   shell, wherever export now puts the layout around the page's own content:
   - **Eleventy and askama pages that `{% extends %}`:** the layout's body is followed, as a front-matter
     layout's is. The marker still stands for what `{% block content %}` holds.
   - **A Hugo page whose own template is its code:** `baseof.html` is followed around it, as it is for every
     other page.
   - **An Astro page whose markup is its layout's tag, with code:**
     - The page code is the front matter (without the layout's import and the `const`s only the layout
       takes), then the layout tag's children, with the marker where the page's markup is. The lone `div`
       rule applies inside those children.
     - The layout tag itself isn't in the code. Export writes it.
   - **A Jekyll page with code** already follows its `layout:`. Check that it still does.
3. **Tests:**
   - **Round trip, the bar:** the islands golden site, and a site with shared parts and one page of code in
     each of the five targets' languages, opens and exports again byte for byte the same. The exception is
     the existing one: page code with markup of its own settles after one round. The Vite targets' round
     trips are unchanged.
   - **Export unit tests,** for each target:
     - a page with code and shared parts writes the parts once (in the layout) and the page's own content
       at the marker;
     - a site with no parts writes what it writes today;
     - Eleventy and askama, with and without `extends` in the code;
     - Astro, with and without front matter in the code, and with an `<html>` document as its markup.
   - **Real checks:** the islands golden site exported to Astro, Eleventy, Jekyll and Hugo builds with each
     engine. Its page with code then has exactly one shared header, a `<title>` holding the page's title,
     the stylesheet link, and the page's own heading.
     - Give that site's code islands content each engine can run. Hugo's `.Items` can't. Do that in the
       real-check test, not in the goldens.
     - For askama, `cargo check` passes, and a small `main` that renders each template prints the header
       once.

**Don't:**
- parse page code beyond finding the marker line and the `extends` tag;
- change what a page without code exports;
- change the Vite targets;
- reorder anything a developer wrote in the code, apart from the one Astro import line.

**Done when:**
- `cargo xtask ci` passes.
- Only the five islands goldens changed.
- The round trips and the real checks pass.
- The reviewer has read every line outside tests, and has looked at the built HTML of each coded page.

### WC-14f to WC-14g

Props and slots, then guides: briefed in turn (`docs/design.md` §12.3).

### WC-15: presets, and what Blueprint needs · design (the strongest model)

A preset is a `.webcraft` file under `presets/<name>/` with its exported `demo/`; the test
`crates/export/tests/presets.rs` opens each one, checks it (contrast in both modes) and keeps the
demo equal to what export writes. The first, Blueprint (2026-11-27), holds its colours, layout
and type sizes. Its README specifies the rest of the look, which the model can't hold yet. To
design, in this order, each as a decided section in `docs/design.md` and briefs here:

1. **Type:** **designed** (`docs/design.md` §13, 2026-11-28); briefs WC-15a to WC-15d below.
2. **Edges:** border (width, style, paint per side), radius, and a hard shadow (offset, paint, no
   blur first).
3. **Patterns:** a background that is a grid of lines or diagonal stripes in token paints, so the
   blueprint panels, the paper grid and the hazard stripe are data, not hand-written gradients.
4. **Decoration:** a small rotation, and marks drawn by the element itself (corner marks, rivets,
   a leading rule, a counter like "STEP 01") without wrapper elements or `position: absolute`.
5. **The light/dark override:** **done** with WC-15a (Nova's go, 11-28; `docs/design.md` §13).
6. **New from preset** in the editor and the CLI (`webcraft-cli new --preset blueprint`), the
   presets embedded in the binaries.

### WC-15a: fonts and text properties in the core crates · done by the strongest model on Nova's go (11-28), with the font files and the light/dark switch · **done** (see the commits after `2df445b`)

**Follow-ups found doing it:** the browser's own `button` background isn't reset by the base rules,
so a switch or button with no background of its own shows the browser's (light grey) behind the
text colour it inherits, and the contrast check, which assumes the parent's background, can't see
it; the Blueprint preset gives its switch one. Decide in WC-15b whether the base rules reset
`button` (background, border, font, colour) and the preview follows. The importer doesn't yet read a
switch back (`<button data-mode-switch>` with its two spans): WC-15c.

The brief as written:

**May change:** `crates/model/`; `crates/edit/`; `crates/style/` (only `default_weight`);
`crates/export/` including `tests/golden/` (blessed, and the diff read); `crates/mcp/` and
`docs/schema/` (blessed); `crates/ui/` and the apps only where changed types must compile. Not
preview, reflow, import or the Tailwind table (WC-15b, WC-15c).

**Read first:** `docs/design.md` §13 (the whole decision) and §9; WC-05a above and its commit
`888168e` (fonts follow the colour tokens' pattern at every step); `crates/model/src/colour.rs`
(`Token`, `Theme`, `tokens_ok`, `paints`); `crates/edit/src/error.rs` and `src/apply.rs` (the
token commands); `crates/export/src/lib.rs` (`style_decls`, the `:root` block) and `src/check.rs`.

1. **Model.** A new `crates/model/src/font.rs`: `Font`, `Generic` (serialised as its CSS keyword),
   `Case`, and `family_ok(&str) -> Result<(), String>` with the sentences of §13. `Site.fonts`,
   the five `Style` fields and the two `Theme` fields, each `#[serde(default,
   skip_serializing_if = "Option::is_none")]` (`fonts`: skip when empty). `type_ok(site)` checks
   font ids (page-name rule, unique across colours and fonts), families, a font reference naming a
   missing font, and every value's range (weight 1–1000, line height above 0 to 10, letter
   spacing −1 to 1, all finite); `file` applies it to every site it reads, as `tokens_ok`. A
   `Font::css(&self) -> String` writes the stack (`"Barlow Condensed", "Arial Narrow",
   sans-serif`), the one place that quotes.
2. **Edit.** `AddFont { font }`, `EditFont { id, font }` (a new id rewrites every reference in
   elements and the theme, one undo step), `RemoveFont { id }` (refused while used, naming the
   first user, as `TokenUsed`). `SetStyle` and `SetTheme` refuse a missing font and out-of-range
   values. Refusals reuse `BadTokenId`, `TokenExists`, `EmptyTokenName`; add `NoFont(id)` and
   `BadFamily(sentence)`; the shared messages say "a colour or font" where the id space is shared.
   Tests in `tests/commands.rs` and `tests/refusals.rs` as for colours.
3. **Export.** As §13 says: used fonts in `:root` after the colours, the theme's body
   declarations, the five element declarations after `font-size`. Numbers through the existing
   number writer (no trailing zeros). Bless the golden files: they don't change (nothing in the
   test site uses type). New tests: a used font is written once and referenced; an unused one
   isn't; family names are quoted and the generic isn't; each property's CSS; a missing font is
   refused; a site with fonts round-trips through `file` byte for byte.
4. **Check.** `webcraft_style::default_weight(&Tag) -> u16` (700 for headings and `th`, else
   400), inherited weight in the contrast walk, and large text at 24 px, or 18.66 px at weight
   700 and up. The refusal sentence says "3:1 for text of 24 px and up, or 18.66 px bold". Tests:
   20 px bold text at 3.5:1 isn't reported, 20 px at weight 400 is; an `h3` at 20 px with no
   weight counts as bold.
5. **Schema.** Bless `docs/schema/` (`WEBCRAFT_BLESS=1 cargo test -p webcraft-mcp`) and read the
   diff: the new commands, `Font`, the new optional fields.

**Don't:** let an element name a family directly; write `@font-face` or any font service link;
put text properties in breakpoint overrides; bump `file::VERSION`.

**Done when:** `cargo xtask ci` passes; the golden diff is empty; the schema diff is only the
additions; the reviewer has read every line outside tests and exported a site with a font, a
weight and upper case, and looked at it in a browser.

### WC-15b: type in the preview and the editor · Sonnet (reviewed by the strongest model)

**May change:** `crates/style/`, `crates/preview/`, `crates/ui/` (a fonts table beside the
colours, text fields in Properties, the canvas's text drawing), `apps/webcraft` only to compile.

**Read first:** `docs/design.md` §13 (Preview) and §9; WC-05b above (the colours table and paint
pickers are the pattern); `crates/preview/src/lib.rs` (`MeasureText`, `FixedMeasure`, how font
size is inherited); `crates/ui/src/colours.rs`, `site.rs`, `properties.rs`, `canvas.rs`.

1. **Preview.** `TextStyle` in `crates/style`, `MeasureText::measure(&self, text, &TextStyle,
   max_width)`, inherited down the tree as font size is; `Case::apply` once, in `style`, used
   to measure and to draw. `FixedMeasure`: characters `0.5 × size + letter_spacing × size` wide,
   lines `line_height × size` high. Tests: a 1.6 line height makes a two-line paragraph 3.2 × size
   high; upper case is measured upper; letter spacing widens a line by its count.
2. **Fonts in Site settings.** A Fonts table under Colours: Name, Id, Families (one field,
   comma-separated, each checked with `family_ok`), Generic (a combo box) and Remove; "Add font".
   One sentence under the table: "WebCraft doesn't copy font files yet: a font shows where it's
   installed, otherwise the next one in its list." Then Page font and Page line height beside
   Page background and Page text.
3. **Text in Properties.** Under Font size: Font (None, each font by name), Weight (a combo box
   of 100–900 by name, "Thin 100" … "Black 900", plus "Other…" with a number field), Line height
   and Letter spacing (number fields, refusals under them), Case (a combo box). Each change is one
   `SetStyle`.
4. **Canvas.** Draw text with the case applied, the line height and spacing from the preview,
   and egui's monospace font when the generic is monospace.
5. All strings through `tr()`.

**Tests** (`crates/ui/tests/type.rs`, harness, accessibility check on): adding a font in Site
settings and choosing it on a heading sends `AddFont` and `SetStyle`; a family with a `;` shows
the refusal under the field; removing a used font is refused with the sentence; Case "Upper" on a
paragraph draws it upper case while the model keeps it as typed; keyboard reaches every new field
in order.

**Done when:** `cargo xtask ci` passes; the reviewer, in the real editor, sets a heading in a
condensed font, bold, upper case, spaced 0.08 em, exports, and compares it in a browser.

### WC-15c: type in the Tailwind output and the importer · Sonnet (the importer's side reviewed line by line by the strongest model)

Type (`docs/design.md` §13, built in WC-15a) reaches the plain export but not the Tailwind output, where every font
declaration falls back to an arbitrary property and is reported in `Unmapped`, and the importer reads none of it, so
a site with type doesn't come back from its own HTML. This closes both.

**Before you start:**
- Re-read the queue row, and claim it if no one has.
- Read `docs/design.md` §11.3 (Tailwind) and §13 (type) in full, `crates/export/src/tailwind.rs` (the one table, both
  ways), `crates/import/src/sheet.rs` (how `:root` colours become tokens) and `page.rs` (how declarations become a
  `Style`), and `crates/model/src/font.rs`. Where this brief and the design differ, the design wins; say where in
  the commit.
- Never use `git stash`; set work aside as a commit on your branch. Check `df -h /` before a long build or the real
  Tailwind build; under 15G free, clean your own worktree's `target/` only.

**May change:** `crates/export/src/tailwind.rs` and the Tailwind output's base CSS, their tests and goldens;
`crates/import/` and its tests; the round-trip property test. Not the model, the plain export or the editor.

**Decided here:**
- **Tailwind out, fonts:** each font the site uses goes in `@theme` as `--font-<id>: "Family", "Other", generic;`
  (the same stack the plain export writes) and is used as `font-<id>`. An id Tailwind also reads as a weight
  (`thin`, `extralight`, `light`, `normal`, `medium`, `semibold`, `bold`, `extrabold`, `black`) is written
  `font-(family-name:--font-<id>)`, which only means a family, as `ambiguous` does for colours. Tailwind's own
  `sans`, `serif` and `mono` are families too, so a site font with one of those ids simply replaces Tailwind's.
  The theme's body font and line height go in the Tailwind output's base `body` rule as
  `font-family: var(--font-<id>)` and `line-height`. `@font-face` rules are written as the plain export writes them.
- **Tailwind out, the rest:** weights 100, 200, … 900 by Tailwind's names (`font-thin` … `font-black`), any other
  `font-[650]`; line height always `leading-[1.6]` (Tailwind 4's `leading-6` is a multiple of the spacing step, not
  of the font size, so it never means a WebCraft line height); letter spacing `tracking-[0.12em]` and, negative,
  `tracking-[-0.02em]`; case `uppercase`, `lowercase`, `capitalize`, and `normal-case` for `asWritten`. None of
  these is reported in `Unmapped` any more.
- **Every class is proven by Tailwind's own build,** not from memory: add type (two fonts, one with a weight id, a
  weight of 650, a negative letter spacing, each case, a theme body font and line height) to the site of the
  `#[ignore]`d real-build test, and its computed styles in headless Chromium must equal the plain export's, as
  WC-12d checks. If Tailwind 4 reads a class otherwise, change the table, not the test.
- **Importer, plain CSS in:**
  - a `:root` custom property whose value is a font stack (families, then a generic) becomes a font with that id;
  - `font-family: var(--x)` naming such a font sets `font`; a literal stack becomes a font named after its first
    family (its id from that name by the page-name rule, made unique), reused when an identical stack is seen again;
    a stack that doesn't end in a generic gets `sans-serif` and the report says so; a family the model refuses
    (§13's rule) is reported and the declaration dropped;
  - `font-weight`: numbers 1–1000, `normal` (400) and `bold` (700); `lighter`, `bolder` and the rest are reported;
  - `line-height`: unitless numbers only; `px`, `%`, `em` and `normal` are reported;
  - `letter-spacing`: `em` as it is; `px` divided by the element's computed font size (as `read_font_size`
    gives it, 16 px when none is set), rounded to 4 places; anything else, or out of −1 to 1, reported;
  - `text-transform`: `none`, `uppercase`, `lowercase`, `capitalize`; others reported;
  - the `body` rule's `font-family` and `line-height` set the theme's;
  - `@font-face` with a `src: url(...)` that is a path in the site's folder by §13's rule (`.woff2`, `.woff`,
    `.ttf`, `.otf`) becomes a face of the font whose families include its `font-family`; any other `@font-face`
    (a service's address, a `local()`, a family no font lists) is reported and not kept. The importer never
    fetches anything.
  - Nothing is ever silently dropped: each refusal is one line of the import report.
- **Importer, Tailwind in:** `@theme`'s `--font-*` become fonts as `:root`'s do, and the classes above come back
  through `declarations`, so the one table stays the one place both directions live.
- **The round trip:** the property test generates fonts, the five text properties and the theme's two, and a site
  exported (plain and Tailwind) and imported again is equal to the one written.

1. The Tailwind table's rows, both directions, with their unit tests.
2. The `@theme` fonts, the base `body` rule and `@font-face` in the Tailwind output; goldens re-blessed and read.
3. The importer: `:root` fonts, the five properties, the theme, `@font-face`; `@theme` fonts for Tailwind input.
4. The round-trip property test with type.
5. The real build: add type to its site and run it (`WEBCRAFT_BUILD_TARGETS=1 cargo test -p webcraft-export --test
   tailwind -- --ignored`), which installs Tailwind with npm as it already does; nothing else contacts the network.

**Don't:**
- change the model, the plain export, the preview or the editor;
- write `font-<id>` for an id Tailwind reads as a weight, or a named `leading-*`;
- fetch a font, or keep an `@font-face` whose `src` isn't a path in the site's folder;
- add a dependency.

**Done when:**
- `cargo xtask ci` passes, and the round trip holds with type.
- The real Tailwind build of the test site with type has equal computed styles in headless Chromium (say in the
  queue row that it ran, and on which Tailwind version).
- The Blueprint preset exported with Tailwind reports nothing in `Unmapped` for type, and imports back equal.
- The reviewer has read the importer's side line by line.

### WC-15d: the Blueprint preset uses type · any · after WC-15a · **done** with WC-15a (fonts with their files, type, the switch saving under `blueprint:theme`; `just preset-fonts` fetches the font files)

Add the four fonts of `presets/blueprint/README.md` to `blueprint.webcraft` (`head`: Barlow
Condensed, Arial Narrow, sans-serif; `body`: Barlow, system-ui; `mono`: IBM Plex Mono,
ui-monospace; `stencil`: Saira Stencil One, then Barlow Condensed, sans-serif), the theme's body
font and 1.6 line height, and the README's weights, spacing and case on headings, eyebrows, plate
numbers, stamps, buttons and the logo. Bless the demo (`WEBCRAFT_BLESS=1 cargo test -p
webcraft-export --test presets`), read the diff, and move those lines of the README from "needs"
to "holds".

### WC-16: review, handoff and keeping a site · designed (`docs/design.md` §14)

Nova's direction (11-28): the feedback layer of her parents' draft sites (`WebDev/p0rkch0p`) belongs in WebCraft.
WebCraft and the sites it hands over must also be workable by the clients' own Claude (Claude Desktop beside
WebCraft) as non-technical people. Drafts come first and the client approves; hosting starts with Cloudflare and
n3xu5 and grows to as many hosts as possible. §14.7 has the order. Each brief is written when the one before
lands.

### WC-16a: review marks and edit roles in the core crates · Sonnet (the model and `Document::apply` changes reviewed by the strongest model) · **done** (`f6b6134`)

`docs/design.md` §14.3 and §14.6, "Who may change what": the data everything else in WC-16 stands on. Nothing
here touches the editor beyond compiling, writes a review build, or publishes.

**May change:** `crates/model/` (marks and roles), `crates/edit/` (commands and their checks), `crates/export/`
(the check rules, and keeping marks out of live output), `crates/mcp/` and `docs/schema/` (re-blessed),
`crates/ui/` only to compile, and tests. Not the golden files: no site there has a mark, so no output changes.

**Read first:** `docs/design.md` §2, §11.2, §14; `crates/model/src/` (`Element`, `Page`, how `Tag::Island` was
added in WC-14b1, the model's version and migration); `crates/edit/src/command.rs` and `Document::apply`;
`crates/export/src/check.rs`; `crates/mcp/` (how the schemas are built and blessed).

1. **Marks:** `Element.review: Option<ReviewMark>`, where `ReviewMark` is one of:
   - `Fill { id, label }`;
   - `Ask { id, question }`;
   - `Note { label }`;
   - `Slot { id, label, ratio: Option<(u16, u16)> }`.

   Serde uses camelCase and the tag `kind`. An `id` is 1–64 characters of `a-z`, `0-9` and `-`. A `label` and a
   `question` are 1–500 characters of plain text. Rules, each a check error with a sentence:
   - an `id` is unique within its page;
   - a `Fill` sits on an element with text;
   - a `Slot` sits on an image or an element with no text;
   - an `Ask` element has no children (its question is its content);
   - a `Note` sits on a section-like element (`section`, `header`, `footer`, `main`, `article`, `aside`, `nav`,
     or a `div`).

   Invalid states stay unrepresentable where the types can do it; the rest are checked.
2. **Edit roles:** `Element.role: Role` and `Token.role: Role`, where `Role` is `Free` (the default, omitted in
   the file), `Content` or `Locked`. A site-level `handover: bool` (default false) turns them on.
   - With `handover` off, roles change nothing.
   - With `handover` on, `Document::apply` refuses a command that changes:
     - a `Locked` element or token in any way;
     - a `Content` element's anything but its text, an image's source and alt text, and a link's target.

     A refusal is an `ApplyError` carrying the reason in a plain sentence, such as "The layout of this section is
     part of the design; ask the designer to change it." The sentence names no technical term.
   - A command that sets roles or `handover` is refused while `handover` is on, unless it comes with the
     designer's flag. That flag is an argument of the command that the MCP server never sets: agents can't
     unlock a design.
3. **Commands:** `SetReviewMark { path, mark: Option<ReviewMark> }`, `SetRole { path, role }`,
   `SetTokenRole { name, role }` and `SetHandover { on, designer: bool }`. All are in the published schema with
   their limits.
4. **Export:** live output writes no mark and no role. An `Ask` element is left out of live output and listed in
   the export report ("a question for the client, not published"). Nothing else changes. Every golden is
   untouched.
5. **The file:** the format's version goes up one if adding the optional fields needs it (follow how WC-14b1
   did). An older file opens unchanged, and a file with marks or roles opens in this build.
6. **Tests:**
   - the round trip of every mark and role through the file;
   - each check rule;
   - with `handover` on, each command refused or allowed by role, including `SetHandover` without the designer
     flag;
   - live export of a site full of marks equal to the same site without them, apart from the Ask element;
   - the schema blessed and read back;
   - a proptest that a document with `handover` on never changes a `Locked` element whatever commands are applied.

**Don't:** write the review build, the feedback layer, notes, publishing, the editor UI or MCP tools beyond the
schema; add a crate.

**Done when:** `cargo xtask ci` passes with every golden unchanged, and the reviewer has read every line of the
model and `Document::apply` changes.

### WC-16b: the review build and the feedback layer · Sonnet (every line outside tests reviewed by the strongest model; the reviewer drives the draft in a browser) · **done** (`9a19323`; driven in the browser: gate, blank, answer, comment, upload, send and save, by keyboard; snapshots validate). **Follow-up:** the prototype's blanks are inline `span`s, which the model can't hold until it has inline content (§7), so they don't come back as marks

`docs/design.md` §14.3–§14.4: a site with review marks (WC-16a) exported as a **review draft**. The draft is
plain pages with the marks as hooks, a gate, and a feedback layer that sends notes to a host or saves them as a
file. Opening the prototype's drafts reads their hooks back as marks. Reading notes back into the document is
WC-16c, and publishing is WC-16d.

**Before you start:** re-read the queue row, and claim it if no one has.

**Decided here:**
- **The draft is plain HTML** whatever the site's final target: it is for reading and answering, not for building.
- **Marks are written as `data-` attributes,** never classes, so the designer's classes and rules stay as they are:
  - `data-review="fill" data-review-id data-review-label`;
  - `data-review="ask" data-review-id` on the element that holds the question;
  - `data-review-note="<label>"`;
  - `data-review="slot" data-review-id data-review-label data-review-ratio="4/5"`.
- **The layer:** `review/review.js` and `review/review.css`, linked from every page of the draft. All its classes
  are prefixed `wcr-`.
  - It is the prototype's `WebDev/p0rkch0p/public/shared/draft.js` and `draft.css`, rewritten to read these
    attributes. Nova wrote them and directed this move (11-28), so they take WebCraft's licence.
  - They are output files kept in `crates/export/assets/review/`, written as they are: they are output, not the
    app (§14.4).
  - No library, no build step, no network beyond the notes and uploads addresses.
- **The notes contract** is the prototype's, with two addresses the draft is built with, so each host chooses
  its own paths:
  - `PUT <uploads>?name=<file>&note=<text>` with the file as the body, answered with `{ "key": "…" }`;
  - `POST <notes>` with the snapshot as JSON, answered with `{ "ok": true }`;
  - both carry the header `X-Review-Key: <gate word>` when there is one.

  Hosts implement it: the Cloudflare provider in WC-16d, and n3xu5 in RS-118 to RS-124. n3xu5-rs
  `docs/design/MEMBER-SITES.md` §5.2 and §8 use `/_n3xu5/notes` and `/_n3xu5/uploads` and this contract
  exactly (aligned 11-28, n3xu5-rs `c87f8d1`).
- **The snapshot** is published as `docs/schema/review-notes.schema.json`:

  ```
  {
    "format": "webcraft-review-notes",
    "version": 1,
    "site": <slug>,
    "page": <slug>,
    "sentAt": <RFC 3339>,
    "name": <text>,
    "general": <text>,
    "fills": { <id>: <text> },
    "answers": { <id>: <text> },
    "notes": { <label>: <text> },
    "uploads": [ { "slot": <id>?, "name": <file name>, "note": <text>, "key": <text>? or "data": <data URL>? } ]
  }
  ```

  It carries every limit: text 20,000 characters each, 200 entries per map, 50 uploads. Notes are keyed by their
  label, so the check (step 5) warns when two notes on a page share one.
- **With no `notes` address,** the dock's button is "Save my notes". It downloads the snapshot as a file (uploads as
  data URLs, at most 25 MB together; anything beyond is listed by name, with "please email these too"), and the
  help text says to email the file to the designer.

1. **Export:** `export::review(site, &ReviewOptions { gate: Option<String>, notes: Option<String>, uploads: Option<String> })`
   returns the draft's files.
   - It is the plain HTML export plus the marks' attributes, an `Ask`'s element written in the place its mark
     holds (live export leaves it out), the two layer files, a `<link>` and a `<script defer>` on every page, and
     `data-review-site`, `data-review-notes`, `data-review-uploads` and `data-review-gate` on `<body>`.
   - Each address must be an `https:` URL, an `http://localhost` or `127.0.0.1` URL, or a path on the draft's
     own site (`/…`). Anything else is an `ExportError` with a sentence. `uploads` without `notes` is refused.
   - Label and question text goes through the writer's attribute escaping.
   - Live export is unchanged: every golden stays as it is.
2. **The layer.** As the prototype does, it gives:
   - a yellow click-to-type blank where the guess stays if untouched;
   - a question box with an answer field;
   - a comment button on each noted section;
   - a photo or video slot, with an upload progress bar;
   - a dock with Help, Preview (hides the layer), a count of notes and Send/Save;
   - the gate: a shared word, theatre and not security, and the help says so to the designer, not the client;
   - autosave in the browser, each send a full snapshot.

   **Accessibility** (house rules, WCAG 2.2 AA, as for the apps):
   - every control reachable and usable by keyboard, in reading order;
   - each blank, answer and comment field named by its label;
   - the dock a labelled landmark;
   - dialogs (help, send, comment) with `role="dialog"`, `aria-modal`, focus moved in, kept in, and returned on
     close, and Esc closing;
   - saving and sending announced through a polite live region;
   - contrast at least 4.5:1 for text and 3:1 for controls and focus, in light and dark (`prefers-color-scheme`);
   - no animation under `prefers-reduced-motion`;
   - slots that can be filled without dragging.

   Strings are in one object at the top of the script, in plain English, ready for translation.
3. **CLI:** `webcraft-cli export --review [--notes <url>] [--uploads <url>] [--gate <word>] <site> <dir>`. Draft folders are
   written as other exports are.
4. **Editor:** the Export dialog's target list gains "Review draft", with optional fields for the notes address, the uploads address and the shared word, through the same function. It gets a kittest by keyboard: roles, names, focus.
5. **Check:** two notes on one page with the same label is a warning ("Two sections on this page ask for
   comments with the same name; clients' answers would be mixed up.").
6. **Import:** the HTML importer reads hooks back as marks, in `page::read`'s element mapping (one way):
   - the prototype's hooks: `class="fill"`, `"ask"` and `"slot"` with `data-id`, `data-label` and
     `data-ratio`, and `data-note`;
   - this draft's `data-review*` attributes.

   The layer's own `<link>`, `<script>` and gate are dropped, the hooks' classes are not kept as classes, and a
   hook that breaks WC-16a's rules (a bad id, a duplicate) is reported and left out. A review draft opened again
   gives back the same site.
7. **Tests:**
   - a golden folder `crates/export/tests/golden/review/`: a marked copy of the slice site, with and without addresses;
   - export refusals: a bad address, uploads without notes, a label holding quotes and `<` escaped;
   - live export of the marked site equal to the unmarked one's, apart from the Ask;
   - the snapshot schema blessed, and a sample snapshot validated against it;
   - import round trip: the review draft opened gives back the marked site;
   - a clean-room fixture page under `crates/import/tests/` written with the prototype's hooks (ours, not copied
     from p0rkch0p's pages, which hold the family's own text) opens with its marks;
   - a proptest: any text as a label or question exports and imports back the same.

   **Real check** (ignored, `WEBCRAFT_BUILD_TARGETS=1`):
   - a test-only server (`std::net`, in the test file) serves the draft of the fixture and records `send` and
     `upload`;
   - the test checks the files it serves, and the reviewer opens it in a browser and fills a blank, answers a
     question, comments, uploads a photo and sends;
   - the test then validates the recorded snapshot against the schema;
   - the same with no addresses: "Save my notes" gives a file that validates.

**Don't:** read notes back into the document (WC-16c); publish (WC-16d); add a crate; add a JavaScript library
or build step; change live export or any existing golden; copy the family's page text into the repo.

**Done when:**
- `cargo xtask ci` passes, with only the new `golden/review/` added.
- The import round trip holds.
- The reviewer has read every line outside tests (the layer's JavaScript and CSS included), driven the draft in a
  browser by keyboard and by pointer, and the recorded and saved snapshots validate.

### WC-16c: notes coming back, as proposals · Sonnet (every line outside tests reviewed by the strongest model; the reviewer accepts notes in the real editor) · **done** (`d6d8a79`; in the real editor: opened a notes folder, accepted two blanks and two photos, dismissed the rest by keyboard, undid; an agent listed and accepted a photo through `webcraft-cli mcp`). **Follow-ups:** `accept_note` answers `noteId` where `review_notes` says `note_id`; the editor's menus don't take Home and End; an undone photo's file stays in `images/`

`docs/design.md` §14.4, "Reading notes back": the snapshots a review draft sends or saves (WC-16b's
`docs/schema/review-notes.schema.json`) open in the editor as a **Notes** list. Each blank and each photo is a
proposal the designer, or the client's Claude, accepts or dismisses. Every answer and comment is a note on its
element. Nothing is applied on its own. Notes from a host are WC-16d's.

**Before you start:** re-read the queue row, and claim it if no one has.

**Decided here:**
- **Notes aren't saved in the site file.** A snapshot stays the file it came as. Whether a proposal is done is
  read from the site itself:
  - a blank is done when its element already holds that text;
  - a photo is done when its slot already shows that file;
  - answers and comments are dismissed for the session.

  Opening the same snapshots again shows only what is still open. This adds no model state, and needs no
  bookkeeping to keep in step with the host.
- **Agents see only the notes a person opened.** "Open notes…" is a person's action in the window. The MCP tools
  list, accept and dismiss what is open, and never open a file by path, which waits for `confine` (WC-11c) as
  every file tool does. Accepting goes through `Document::apply`, so a handed-over site's roles (WC-16a) hold for
  notes too.
- **Placing a photo is the one place WebCraft writes an image file:** the client sent it, and the designer (or
  Claude, in the window the person watches) accepted it. The file is saved into the site's folder under
  `images/`, with a safe, unique name, never over an existing file. The site must have been saved, so it has a
  folder; otherwise the action says so. A video is saved the same way but not placed, since the model has no
  video element, and its note says so.

1. **Reading snapshots:** `webcraft_edit::notes` (or a new module of `edit`: one place) reads a snapshot.
   - It is refused when the file is over 40 MB, isn't JSON, isn't `webcraft-review-notes` version 1, or breaks any
     limit of the schema. Each refusal is a sentence.
   - Data URLs are decoded with the size cap (35 MB of text), and kept as bytes.
   - A file's kind comes from its first bytes, never its name or the type it claims: PNG, JPEG, GIF, WebP and
     AVIF are pictures, MP4 and WebM are video, anything else is a file that isn't placed.
   - Base64: use craft-libs' decoder if it has one; otherwise the `base64` crate (current major, MIT or
     Apache-2.0), with its reason in the commit. No hand-written decoder.
   - Several snapshots, or a folder of them, are read together. For each page and sender name the newest
     (`sentAt`) wins, since each send is a whole snapshot.
2. **Matching to the site:** for each snapshot's page (by slug):
   - a fill matches the element with that `Fill` id; an answer, the `Ask` with that id; a comment, the `Note`
     with that label (the first, with the duplicate warning WC-16b added); a photo, the `Slot` with that id;
   - an id or label that is no longer on the page is listed as "no longer on the page", with its text, so
     nothing is lost;
   - a file with no slot, and the general comments and the sender's name, are listed on the page as a whole.
3. **Proposals as commands:**
   - a fill proposes `SetText` on its element;
   - a photo on an `img` slot proposes saving the file and then `SetTag` (the image's source, and its alt text
     set from the slot's label unless the image already has alt text);
   - a photo on a box slot proposes saving the file and adding an `img` child as its first child, with that alt
     text;
   - accepting applies them as one undo group.

   Answers and comments have no proposal: they are read, and dismissed when handled. A photo uploaded to a host
   (with a `key`, not `data`) is listed with its name and "waiting for the host" until WC-16d can fetch it.
4. **The editor:**
   - **File → Open notes…** (a file dialog for one or more `.json` files, or a folder) opens notes.
   - **A Notes panel** beside Problems, as a list grouped by page. Each item shows:
     - what it is: a blank, an answer, a comment, a photo, a file, or general;
     - the element's layer name, which selects the element when chosen;
     - the client's words, or the file's name and size;
     - Accept and Dismiss for proposals, Dismiss for the rest.
   - **The keyboard model** is the house rules' list pattern. The item says its kind and state in its name,
     Accept and Dismiss are reachable by keyboard, and accepting or dismissing announces through the live
     region and moves focus to the next item.
   - **A refusal** (a handed-over site that won't take the change) shows its sentence on the item and is
     announced.
   - The panel shows "No notes open" when empty, and a count in its tab.
5. **MCP tools** (in the window's tool list, WC-11b):
   - `review_notes` lists what is open, each item with a stable `note_id`, its kind, page, element path and
     layer name, the client's words, and whether it has a proposal;
   - `accept_note { note_id }` and `dismiss_note { note_id }`.

   Results carry a sentence for the person ("Changed the headline to 'Pages you keep'."). There is no tool to open
   notes from a path.
6. **Tests:**
   - reading: every refusal; the newest-wins rule; a folder of mixed files (a non-JSON file is skipped and said);
     a data URL over the cap; a PNG claiming to be a JPEG read as PNG; a `.png` that is really an HTML file not
     placed;
   - matching: each kind; ids and labels no longer on the page; the duplicate-label case;
   - proposals: accept a fill (text changes, one undo restores it); accept a photo on an `img` slot and on a box
     slot (the file is written under `images/` with a unique name, the source and alt text are set, one undo
     group; with a test fake `Files`, no real disk); a video saved and not placed; a done proposal not listed
     again; a handed-over site refusing a fill on a locked element, with its sentence;
   - a kittest of the Notes panel by keyboard: roles, names, accept, dismiss, focus moving on, announcements;
   - the MCP tools through the window's control, including a refused accept;
   - a proptest: any snapshot within the schema's limits reads without panic, and any outside them is refused.

**Don't:**
- save notes in the site file;
- let an agent open a file by path;
- fetch from a host (WC-16d);
- write any file but the accepted image or video, and never over an existing one;
- place a video;
- apply anything without Accept.

**Done when:**
- `cargo xtask ci` passes, with every golden unchanged.
- The reviewer has read every line outside tests.
- In the real editor, the reviewer has opened a saved snapshot of a review draft and accepted a blank and a
  photo, dismissed a comment, and undone a step.
- The reviewer has also asked an agent through MCP to list and accept a note.

### WC-16d: publishing (drafts, approval, versions), with a folder and a Cloudflare provider · Sonnet (the `Host` interface, the credential handling and the Cloudflare provider reviewed by the strongest model) · **done** (`fd72c81`; review fix: a folder host writes only to a folder Connect marked as its own. the real-window folder run done after WC-16d1 (`4d0c25a`): connect, draft, make live, a second draft live, put version 1 back, get notes; still waiting: the real Cloudflare check (Nova's go and token)). **Small follow-ups:** the folder test says "0 draft or versions"; the Publish area's "Published to the folder <path>" line is justified, so a long path spreads its words letter by letter. **Fixed in WC-16x:** both ("0 drafts or versions"; the line is left-aligned, not justified). **Follow-up (WC-16d1, done):** a keychain that doesn't answer (locked, no prompt shown) left "Testing the connection…" waiting for ever; every keychain call now has a 15-second limit and a plain sentence, and a folder host with no shared word makes no keychain call

`docs/design.md` §14.5: a site goes out as a **draft** (a private link with the review layer, WC-16b), a person
**promotes** it, every promoted version is kept, and any can be **restored**. Notes the draft collects come
back through the host (closing WC-16c's "waiting for the host"). The first two providers are a folder (any
host that syncs a folder) and Cloudflare. n3xu5 is WC-16g; the client's simple mode and MCP tools are WC-16e.

**Before you start:** re-read the queue row, and claim it if no one has.

**Decided here:**
- **A new crate,** `crates/publish` (`webcraft-publish`), because publishing does network and keychain work that
  `export` and `edit` must never do.
  - It holds the `Host` trait, the providers, and the Cloudflare notes Worker (a JavaScript file written as an
    output asset, as the review layer is).
  - **HTTP is `ureq` 3,** with the features craft-libs' `update` crate uses: rustls, no other TLS, no async
    runtime.
  - **Secrets go through `craft-suite-account`'s `TokenStore`:** `Keychain` in the app and `Memory` in tests, with
    `Secret`, which is zeroized. Each is under the handle `webcraft-host:<site id>:<provider>:<what>`, so it lands
    in the suite's one keychain service, one place to revoke.
  - Each crate's reason goes in the commit (rule 16: shared libraries first; craft-libs has no HTTP client crate
    of its own).
- **The trait** (names as you like, the shape as here):
  - `Host::capabilities() -> Can { draft, promote, versions, restore, notes }`;
  - `draft(files) -> Draft { id, url }`;
  - `promote(draft_id)`;
  - `versions() -> Vec<Version { id, when, live }>`;
  - `restore(version_id)`;
  - `notes(since) -> Vec<(note_id, snapshot JSON)>` and `upload(key) -> bytes`;
  - every call returns a plain-sentence error.

  A provider says what it can do, and the editor offers only that.
- **Only a person promotes or restores.** `promote` and `restore` are reached from a button in the editor window,
  after a confirmation that names what goes live ("Make draft 4 of Chair Co. the live site?"), and from nowhere
  else.
  - No CLI command and no MCP tool calls them. In WC-16e an agent may *ask*, which shows that same confirmation
    to the person.
  - `draft`, `versions` and `notes` are open to the CLI (and to agents in WC-16e).
- **What goes out:**
  - A live version is the plain HTML export (other targets need their own build: not here).
  - A draft is the review build (WC-16b) with `notes = /_webcraft/notes` and `uploads = /_webcraft/uploads`, the
    draft's own origin. The provider serves those addresses. The gate word is the site's draft word, kept in
    the keychain beside the provider's credentials.
- **Production rule:** a real deploy to a real Cloudflare account is a production change on Nova's machine
  (`AGENTS.md` rule 3).
  - Tests use a stand-in HTTP server (`std::net`, test-only) that speaks the Cloudflare API calls the provider
    makes and records them.
  - The one real check against Cloudflare is `#[ignore]`d. It needs `WEBCRAFT_CF_ACCOUNT` and a token given by
    Nova for a throwaway Worker name. Nobody runs it without her go.

1. **The folder provider:** a folder chosen once.
   - A draft goes to `drafts/<n>/` and promoting copies it to `live/`.
   - Each promote keeps `versions/<n>/` and a `versions.json` (id, time, which is live). Restore copies a version
     to `live/`.
   - Notes are snapshot files dropped into `notes/`, by the designer, or by whatever the folder's host does.
   - Every write is a temporary file renamed into place (`craft-atomic`). Nothing outside the folder is
     touched; links are refused.
   - With no `notes` address, the draft's layer saves a notes file (WC-16b), and the help says to email it.
2. **The Cloudflare provider,** one Worker per site, on the account the token can reach.
   - **Calls:** check Cloudflare's current documentation before writing each call; don't recall it.
     - the static-assets upload session (a manifest of hashes, then only the missing files);
     - uploading a Worker **version** without deploying it (its preview URL is the draft link);
     - **deployments** to promote a version and to restore an earlier one;
     - the **versions** list;
     - one **R2** bucket per site for notes and uploads, created when first needed;
     - a Worker **secret** holding a random read key WebCraft makes and keeps in the keychain.
   - **The Worker** (`crates/publish/assets/cloudflare/worker.js`) serves the assets and implements the WC-16b
     contract:
     - `PUT /_webcraft/uploads?name&note` answers `{"key"}`;
     - `POST /_webcraft/notes` answers `{"ok": true}`, with the schema's limits checked;
     - with the read key: `GET /_webcraft/notes?since=` lists snapshots, and `GET /_webcraft/uploads/<key>` gives
       a file.

     No email (the prototype's was Nova's own address), and no admin page: WebCraft is the admin. It is
     reviewed like the review layer.
   - **The token:** the person makes it in Cloudflare with the permissions listed in a help text WebCraft shows
     (Workers Scripts edit, R2 edit, Account read). Its value is typed into a password field and goes straight to
     the keychain. It is never shown again, logged, put in the site file, an error, a report or an agent's view.
     An error that might quote a request redacts the `Authorization` header and any secret.
   - **Addresses:** the live site is on the account's workers.dev address, or on a custom domain the person
     already set up in Cloudflare (WebCraft shows how, and touches no DNS).
3. **The editor:**
   - **A Publish area** with:
     - "Connect a host…" (a dialog: folder or Cloudflare, with the fields each needs and a "test the
       connection" button);
     - "Make a draft" (shows the link, with Copy);
     - the versions list, the live one marked, with "Make live" on a draft and "Put back" on an older version,
       both behind the confirmation;
     - "Get notes" (reads the host's snapshots into WC-16c's Notes and fetches the uploads its items were
       waiting for);
     - "Disconnect" (removes the keychain entries, after a confirmation).
   - **Where the connection lives:** the site file holds which provider and its non-secret settings (account
     id, Worker name, folder path) under `Site.host: Option<HostRef>`. That is model data, in the schema, with a
     migration if needed, as WC-16a did. Never a secret.
   - **Accessibility:** every control keyboard-reachable and named; the dialogs take and return focus; progress
     and results announced; kittests by keyboard.
4. **CLI:** `webcraft-cli publish draft|versions|notes <site>`, using the site's `host` and the keychain. With no
   keychain (a headless machine) it says so and stops; it never takes a token on the command line or from the
   environment, except the ignored real check's.
5. **Tests:**
   - **The folder provider end to end:** draft, promote, versions, restore, notes. Writes are atomic, links are
     refused, and nothing is written outside the folder.
   - **The Cloudflare provider against the stand-in server:**
     - the calls and bodies it sends;
     - only missing files uploaded on a second draft;
     - errors from the API become sentences;
     - a recorded request never holds the token in anything but `Authorization`;
     - an error message never holds it at all.
   - **The Worker,** run with Node against a fake R2 in a test, if Node is there (it is on this machine). If not,
     the test is ignored: the contract's requests and answers, the schema's limits enforced, and the read
     endpoints refused without the key.
   - **Keychain use through `Memory`:** connect, use, disconnect removes the entries, and a missing keychain is
     said plainly.
   - **The editor:** kittests of the Publish area and its dialogs by keyboard, including the promote
     confirmation, and a test that no MCP tool or CLI command reaches `promote` or `restore`.
   - The `.webcraft` round trip with `host`, and an older file opening.

**Don't:**
- deploy to a real Cloudflare account, or run the ignored real check, without Nova's go;
- touch DNS;
- let any path but the window's confirmed button promote or restore;
- print, log or store a secret anywhere but the keychain;
- build targets other than plain HTML;
- add an async runtime.

**Done when:**
- `cargo xtask ci` passes, with every golden unchanged.
- The reviewer has read every line of `crates/publish`, the Worker and the credential paths.
- In the real editor, the reviewer has published a site through the folder provider: draft, make live, put an
  older version back, and get notes.
- The stand-in Cloudflare tests pass. The real Cloudflare check waits for Nova's go and a token she gives.

### WC-16e: handing over, simple mode, and the client's Claude · Sonnet (the agent tools and anything near `designer` or promote reviewed by the strongest model; the reviewer drives simple mode and an agent in the real editor) · **done** (`cadbaf7`; in the real editor: locked Hero, handed over, read SITE-GUIDE.md, simple mode; an agent through `webcraft-cli mcp` changed words, was refused on Hero and on every unlock attempt, made a draft and asked to publish, approved by a click). **Small follow-ups:** "1 versions", "make the draft 1" and "Chair Co.." in sayings; the guide's "the language tagged en" (fixed in WC-16x: plurals, "make draft N the live site", no second stop after a name, and the language said in words)

`docs/design.md` §14.6: the designer hands a site over, and the client keeps it up with their own Claude (Claude
Desktop with WebCraft beside it, `webcraft-cli mcp` to the open window, WC-11b). WC-16a built roles and handover in
the core crates only; this is their editor side, simple mode, the site guide, and tools an agent uses in the
client's words.

**Before you start:** re-read the queue row, and claim it if no one has.

**Decided here:**
- **The designer's side** is in the editor:
  - **Roles:** Properties gains "Who may change this", with the choices "Anyone", "Words and pictures only" and
    "Locked" (`SetRole` with `designer: true`). Colours (and fonts, where they have a role) get the same choice.
  - **Handing over:** **Site → Hand over…** turns handover on. It shows what the client will be able to change,
    then writes the guide (below) beside the site file.
  - **Taking back:** **Site → Take back the design** turns it off.
  - **The designer's flag:** both are built by the window's own code, the only code that may set `designer`.
    Neither is reachable by MCP or the CLI (WC-16a's rule holds, and is tested again here).
- **Two optional, plain-text site fields,** in the schema:
  - `Site.designer: Option<String>`, who to ask, as the designer wants it said ("Nova, nova@…"), up to 300
    characters;
  - `Site.handover_note: Option<String>`, the designer's own words to the client, up to 4,000 characters.

  Agents may read both and never write either; the commands that set them carry the `designer` flag.
- **The site guide, `SITE-GUIDE.md`,** is generated from the site, so it never goes stale:
  - what the site is (name, pages and their titles);
  - what may be changed, page by page, in words ("the words and pictures of the Hero section");
  - what is locked;
  - the brand's colours (name and value) and fonts;
  - who to ask (`designer`);
  - the designer's note;
  - how to publish (the connected host, in words, and "you approve every change before it goes live");
  - a short section addressed to the client's Claude: use WebCraft's tools, change only what the guide allows,
    always make a draft and ask the person, never try to unlock anything.

  "Hand over…" writes it. The MCP server serves it as the resource `webcraft://site-guide` (the first MCP
  resource), and the tool `site_guide` returns it too, for clients without resources.
- **Simple mode** is a View setting, kept per computer. It turns on by itself when a handed-over site opens, and
  can be turned off.
  - **What it shows:** Pages, the canvas, a Properties area cut to the element's words, picture (with alt text)
    and link, Notes, and Publish.
  - **Draft and approval:** Publish keeps "Make a draft" and the approval of drafts.
  - **What it hides:** Layers, Code, Problems, layout, size and style properties, Insert, and the designer's
    menus. View → Simple mode turns it off.
  - **What it says:** a line at the top: "You can change words, pictures and links. The design stays as
    <designer> made it."
- **Agent tools in the client's terms** (window tools, WC-11b), alongside the existing ones:
  - `pages`: the pages, and on each one the sections and their elements, as visible text, a layer name, a path,
    what kind of thing it is (heading, paragraph, picture, link, button) and whether it may be changed;
  - `find { text }`: elements whose visible text contains `text`, case-insensitive, on any page;
  - `change_text { path, text }`: the element's words (`SetText`); for a link, `{ path, text?, href? }`;
  - `replace_picture { path }`: opens a picture chooser **for the person** in the window, then sets the image's
    source and keeps its alt text, or asks for new alt text in the same dialog. An agent never names a file,
    which stays WC-11c's.
  - `add_section_like { path }`: copies a section (`Duplicate`) and selects the copy;
  - `make_draft`: as the Publish button does; it returns the link;
  - `ask_to_publish { draft? }`: shows the person the same confirmation the Make live button does, prefixed
    "Claude asks:", and returns at once with `asked`. `publish_status` then says `waiting`, `approved` or
    `declined`.
  - `ask_to_put_back { version }`: the same for an older version;
  - `versions`;
  - `site_guide`.

  Every result carries a plain sentence for the person. Every change goes through `Document::apply` with
  `designer: false`, so a locked part refuses with WC-16a's sentence. No tool promotes, restores, sets a role,
  hands over or takes back.

1. **The model and schema:** `designer` and `handover_note`, their commands with the `designer` flag, limits and
   tests, and the schema re-blessed.
2. **The designer's UI:** the role choice in Properties for elements and colours, Hand over… and Take back the
   design, as above.
   - **Hand over…** is a dialog that lists what stays changeable and what is locked, with fields for "who to ask"
     and the note.
   - **The locks' look:** a locked element shows a small padlock on the canvas when simple mode is on, and its
     properties are greyed out with the reason.
3. **The site guide:** a generator in `crates/edit` (or a module beside handover), as Markdown, from the site
   alone. It has a golden test for a sample handed-over site. "Hand over…" writes it beside the `.webcraft` file
   through `Files`, never over a file of another name, and replaces only its own `SITE-GUIDE.md`.
4. **Simple mode:** a View toggle, with the preference and the automatic switch-on. Kittests by keyboard: what
   is shown and hidden, the top line, and F6 visiting only the shown areas.
5. **Agent tools:** as above, in `control.rs`'s tool list, with their schemas in `crates/mcp`, and the resource
   in `webcraft-cli mcp`.
   - `ask_to_publish` and `ask_to_put_back` raise the existing confirmation, with "Claude asks:", focus on
     Cancel, and Esc declining. They never change anything themselves.
   - While a confirmation is open, a second ask is refused: "The person is still deciding about the last one."
6. **A guide for people, `docs/guides/claude-desktop.md`:** plain, numbered steps for adding WebCraft to the
   Claude desktop app (the connector's command, and where Claude Desktop keeps its settings on Windows, macOS and
   Linux), turning on "Let agents use this window" in WebCraft's Preferences, and what to say to Claude first
   ("Read the site guide and help me change the opening hours"). No secret or personal detail.
   - Check Claude Desktop's current documentation for how local MCP servers are added; don't recall it.
7. **Tests:**
   - the model fields and their limits;
   - each new command refused without `designer`;
   - the guide's golden;
   - simple mode kittests;
   - **each agent tool through `App::control`:** changes, refusals on locked parts with the sentence, `find`
     across pages, `replace_picture` opening the chooser (with the test fake), and `ask_to_publish` raising the
     confirmation and reporting `approved` after a keyboard Enter on the confirm button and `declined` after Esc;
   - **a sweep** proving no tool or argument reaches promote, restore, `SetRole`, handover or the designer
     fields;
   - the MCP resource read through `webcraft-cli mcp`.

**Don't:**
- let any agent path set `designer`, promote, restore, or name a file;
- add a second way to apply changes (every tool goes through `Document::apply`);
- write the guide anywhere but beside the site file;
- change what designers see when simple mode is off;
- change any export golden.

**Done when:**
- `cargo xtask ci` passes.
- The reviewer has read every line of the agent tools and the designer paths.
- In the real editor, the reviewer has locked a section, handed the site over and read `SITE-GUIDE.md`, then had
  an agent through `webcraft-cli mcp` find and change some words, be refused on the locked section, make a draft
  and ask to publish, then approved it with a click.
- Agent control is turned back off afterwards.

### WC-16f1: more hosts that hold files: SFTP, WebDAV and S3-style buckets, on one shared layout · Sonnet (the `Store` layout, the SFTP command handling and the S3 signing reviewed by the strongest model) · **done** (`045b122`; the real-sftp check against a local sftp-server passed; the folder provider, rebuilt on `FilesHost`, made a draft live in the real editor; WebDAV and S3 tested against stand-ins only (no local WebDAV server or MinIO here)). **Follow-ups:** in the Publish area, Enter on a version row didn't open the confirmation for me ("Cancelled."), check the keyboard path; the empty Publish line still says "a folder, or Cloudflare"; the folder's help says drafts get a random name, which only non-folder hosts and live-at-top folders do; **Fixed in WC-16x** (all but the `rusty-s3` duplicate): a click on a version row had opened the confirmation at once, so the next Enter pressed Cancel (now a click only chooses the row and keeps the keyboard on it); the empty line names every host kind; the folder help says what is true of the choice made; `rusty-s3` brings a second sha2/hmac (0.11 beside 0.10)

`docs/design.md` §14.5, "then as many as can be added": Nova wants the widest range of hosts. Most hosts just hold
files, so they share the folder provider's way of working, under one interface.

**Before you start:** re-read the queue row, and claim it if no one has.

**Decided here:**
- **One layout, many stores.** `crates/publish` gains a `Store` trait: `list(prefix)`, `get(path)`,
  `put(path, bytes)` (atomic where the store allows), `delete(path)`, `exists(path)`, all on `/`-separated relative
  paths that are checked as WebCraft checks every path (no `..`, no leading `/`, no control characters).
  - **One `FilesHost<S: Store>`** implements `Host` (and `Approve`) once, with today's folder rules: the
    `.webcraft-host` marker, `drafts/`, `staged/`, `versions/`, `versions.json`, `notes/`, and replacing live
    content without touching anything that isn't WebCraft's.
  - **The folder provider becomes `FilesHost<LocalDir>`,** with its behaviour and tests unchanged. That is the
    proof the move is safe.
- **Where the live site sits:** a host chooses one of two layouts, `live_at_top: bool`, kept in its `HostRef`.
  - **`live/` under the base (the folder default):** the web server serves `<base>/live`.
  - **Live at the base itself,** for hosts that serve the top of a bucket or a web root: the other parts go under
    `<base>/_webcraft/`. Replacing the live site never touches `_webcraft/`, nor any file it didn't write itself
    (`versions.json` lists them).
  - The Connect dialog says, in words, which address shows the site and which shows drafts.
- **Draft privacy:** on these hosts a draft is only as private as its address. Its folder name is a random
  12-character token (`drafts/<n>-<token>/`), the draft has the shared word, and the help says plainly that
  anyone given the link can see it.
- **Notes:** none of these hosts runs code, so drafts save a notes file, as the folder's do (WC-16b). Get notes
  reads any snapshot files a person or tool put in the host's `notes/`.
- **SFTP uses the computer's own `sftp` program, in batch mode, with the person's own SSH keys and settings:**
  - Batch mode is `sftp -b - -o BatchMode=yes`.
  - The settings are `~/.ssh/config`, the agent and `known_hosts`.
  - WebCraft holds no SSH secret, adds no SSH library, and needs no async runtime.
  - Host, user and port are validated (no leading `-`, no spaces or control characters, a port 1–65535) and
    passed as separate arguments, never through a shell.
  - Paths inside the batch script are quoted by sftp's own rules (double quotes, with `"` and `\` escaped), and a
    path that can't be quoted safely is refused.
  - An unknown host key is refused by `StrictHostKeyChecking`'s own default, with a sentence telling the person
    to connect once in a terminal (an exact, copyable `ssh user@host` line).
  - Windows 10 and later, macOS and Linux all ship `sftp`. When it's missing, the dialog says so.
- **WebDAV over `ureq` 3:** `PROPFIND` (answers read with craft-libs' `craft-dav`, rule 16), `GET`, `PUT`, `DELETE`
  and `MKCOL`. Basic authentication only over `https`; the user name is in `HostRef` and the password in the
  keychain.
- **S3-compatible buckets** (AWS S3, Cloudflare R2, Backblaze B2, MinIO and others) over `ureq` 3 with Signature
  Version 4:
  - endpoint, region, bucket, an optional key prefix and path-style or virtual-host addressing in `HostRef`;
  - the access key id and secret in the keychain;
  - signing through `rusty-s3` if its licence is on the allowlist (check its Cargo.toml and LICENSE; note it in the
    commit), otherwise `hmac` (RustCrypto, beside the `sha2` already in use) with a hand-written signer tested
    against AWS's published SigV4 test vectors. Say which, and why, in the commit.
- **Credentials** go through WC-16d1's `Timed` keychain, under handles as before. A host that needs no secret (SFTP
  with keys) never touches the keychain.

1. **`Store` and `FilesHost`:** the trait, the shared host, and the folder rewritten on top. All of WC-16d's and
   WC-16d1's folder tests pass unchanged; changes to their setup are allowed, their assertions aren't.
2. **The three stores,** as above, each with its own module, limits (a response cap, timeouts, at most 2,000 files a
   site, at most 25 MB a file) and plain-sentence errors with secrets redacted (`secrets::redact`).
3. **`HostRef`:**
   - `Sftp { id, host, user, port, path, live_at_top }`;
   - `WebDav { id, url, user, live_at_top }`;
   - `S3 { id, endpoint, region, bucket, prefix, path_style, live_at_top }`;
   - `live_at_top` also on `Folder`;
   - every field validated on file open (`site_host_ok`), every new field in the schema (re-blessed), and older
     files opening unchanged.
4. **The editor:** the Connect dialog lists the five kinds, with the fields each needs, a line of plain help, and
   "Test the connection" (a list, then a write and delete of a small test file under `_webcraft/` or the base).
   Kittests by keyboard for each kind.
5. **Tests:**
   - the shared layout against an in-memory `Store` (draft, promote, restore, versions, notes; never deleting a
     file that isn't WebCraft's; refusing an unmarked base);
   - SFTP against a fake `sftp` program on `PATH`, written by the test, that records its batch script and
     arguments: quoting, the refusals, a missing `sftp`, an unknown host;
   - WebDAV and S3 against stand-in servers (`std::net`, test-only): the requests and signatures (S3's against the
     test vectors), redaction, and errors as sentences;
   - real checks, `#[ignore]`d:
     - WebDAV against a local server if one can be started in the test without new dependencies (otherwise say
       so);
     - S3 against MinIO only if it is installed (otherwise say so);
     - SFTP against `localhost` only if the machine accepts an SSH key login there.

     None is ever run against a real third-party host without Nova's go.

**Don't:**
- add an SSH library or an async runtime;
- run anything through a shell;
- hold an SSH key or password;
- send a secret anywhere but the store it belongs to;
- touch a file on a host that WebCraft didn't write;
- change WC-16d's tested folder behaviour.

**Done when:**
- `cargo xtask ci` passes.
- The folder tests pass unchanged.
- The reviewer has read every line of the store layout, the SFTP command building and the signer.
- In the real editor, the reviewer has published through the folder (still working) and one other store against a
  local stand-in (SFTP to `localhost` or a local WebDAV), if one is available on this machine.

### WC-16f2: git pages and deploy APIs · Sonnet (the git stores, the deploy host and the token handling reviewed by the strongest model) · **done** (`4a16113`; stand-in tests only; the three real checks wait for Nova's go and tokens). **Open points from the first real run:** GitHub's status for a refused non-fast-forward; Netlify's `title` on a file-digest deploy and restore publishing a draft deploy; Forgejo's `permissions.push` for a repository-scoped token. **Follow-ups:** a draft or going live makes 3–4 commits on a branch (one Pages build each), worth folding into one; a draft that fails part-way blocks its number until moved; a Netlify draft is two deploys (review and plain), halving the draft rate

The rest of §14.5's hosts, after WC-16f1:
- sites served from a git branch: GitHub Pages, and Forgejo or Gitea Pages (Codeberg, or Nova's own Gitea);
- hosts with their own deploys: Netlify, and others shaped like it.

**Before you start:** re-read the queue row, and claim it if no one has.

**Decided here:**
- **A git branch is a `Store`** (WC-16f1), so git pages reuse `FilesHost` as they are, with the site at the top
  (`live_at_top`) and WebCraft's own files under `_webcraft/`.
  - **Writes:** `put_many` and `delete_many` make **one commit** each, with a message WebCraft writes ("WebCraft:
    draft 3", "WebCraft: make draft 3 live"). Nothing is pushed file by file.
  - **Reads:** `get` and `list` read the branch's current tree.
  - **Concurrency:** a commit that would not fast-forward (someone else pushed meanwhile) is refused with a
    sentence, and WebCraft reads the branch again before trying anything else. It never force-pushes.
  - **Owned files only:** `live_at_top` already keeps WebCraft away from files it didn't write. A repository with
    a README or a `CNAME` keeps them.
  - **Drafts** sit under `_webcraft/drafts/<n>-<token>/` on the same branch, so they are served by the same pages
    site. Anyone with the link can see them, and anyone with read access to the repository can find them. The
    Connect dialog says this in plain words, and suggests a private repository where the host allows private
    pages.
- **GitHub:** its REST git data API: create blobs, a tree on top of the branch's tree, a commit, then move the ref,
  without force. Owner, repository, branch and an optional folder are kept in `HostRef`.
  - **The token** is a fine-grained personal access token with "Contents: read and write" on that one repository
    and nothing else. The dialog says exactly that, with the steps to make one. It is kept in the keychain.
  - **Turning on Pages** for the repository is the person's job, in GitHub's settings. WebCraft shows the steps,
    and doesn't do it.
- **Forgejo and Gitea:** their API that changes several files in one commit (`POST /repos/{owner}/{repo}/contents`
  with a list of files; check the current Forgejo and Gitea API documentation for the exact call and its version,
  and say which you used).
  - The base address, owner, repository and branch are in `HostRef`, and the token, scoped to repositories, is in
    the keychain.
  - The same `Store` serves Codeberg and any Gitea or Forgejo.
- **Netlify is a `Host` of its own,** not a store, because its deploys already are versions:
  - a draft is a deploy made with `draft: true`, which has its own address;
  - Make live publishes that deploy, by restoring it;
  - Put back restores an older one;
  - versions are the site's deploys.

  **Upload:** a file-digest deploy. Send the manifest, then upload only the files Netlify asks for.
  **The token** is a personal access token in the keychain. Netlify's tokens can't be scoped, so the dialog says
  so plainly and suggests a separate Netlify account for the site.
- **Documentation:** read each service's current API documentation before writing each call, and cite the page in a
  comment above the call. Don't recall it.
- **Errors and limits:**
  - Rate limits and errors become sentences, with secrets redacted.
  - Response caps, timeouts and the 25 MB-a-file and 2,000-files-a-site limits apply as in WC-16f1.
  - A 404 on a private repository is explained as "not found, or the token can't see it".

1. **The two git stores,** behind one `GitStore` trait or module if they share enough. They are `HostRef::GitHub {
   id, owner, repo, branch, folder, gate }` and `HostRef::Forgejo { id, base, owner, repo, branch, folder, gate }`,
   validated on file open (owner and repo as each service allows, branch names as git allows, with no `..`, no
   leading `-` and no control characters), and in the re-blessed schema.
2. **The Netlify host:** `HostRef::Netlify { id, site, gate }`, with `site` a site id or name as Netlify accepts it.
3. **The Connect dialog** gains the three, each with its fields, the steps to make its token and to turn pages on,
   the plain privacy line about drafts, and "Test the connection". Test reads the branch or site and, for git, makes
   no commit.
4. **Tests:**
   - each against a stand-in server (`std::net`, test-only): the calls and their order; one commit per batch; a
     refused non-fast-forward; a README and a `CNAME` kept; Netlify uploading only the files asked for, and draft,
     publish and restore;
   - redaction: the token appears only in `Authorization`;
   - plain sentences for 401, 403, 404, 409 and 422 and the rate limits;
   - kittests of the dialog by keyboard;
   - the `HostRef` round trip, with older files opening;
   - **real checks,** `#[ignore]`d. Each needs a token Nova gives and her go: GitHub against a throwaway
     repository, Forgejo or Gitea against a throwaway repository on her Gitea (`git.n3xu5.art`) or on Codeberg,
     and Netlify against a throwaway site. None is run without her go.

**Don't:**
- force-push;
- touch a file WebCraft didn't write;
- turn on pages or change any repository setting;
- run a real check without Nova's go;
- add a git library or shell out to `git` (the APIs are enough);
- add an async runtime.

**Done when:**
- `cargo xtask ci` passes.
- The reviewer has read every line of the stores, the Netlify host and the token paths.
- The stand-in tests pass.
- The real checks are written and wait for Nova's go and tokens.

### WC-16g: n3xu5 member sites as a host · Sonnet (the sign-in, the token handling and the change to `Approve` reviewed line by line by the strongest model; the reviewer publishes through a local n3xu5d) · **done** (`c41c7e4`; reviewed line by line, and the five browser checks passed on 2026-12-02 against a local n3xu5d on `*.localhost` names, n3xu5-rs `c388cf3`: the browser pane signed in as a seeded account and made the site; a draft's link showed the review layer; a section comment with a photo came back through `notes`; going live and putting version 2 back were each `Asked`, approved on the local n3xu5 page, and read back as `Approved`. The requests went through `work::perform`, the editor's own path, from a scratch driver: no tool here clicks the native window, whose part the kittests cover. A local n3xu5d listening only on `[::1]` needs an IPv4 forward, because `ureq` tries `127.0.0.1` for a `.localhost` name)

`docs/design.md` §14.5 put n3xu5 first beside Cloudflare. n3xu5 builds the other side: member sites, D-53,
designed in n3xu5-rs `docs/design/MEMBER-SITES.md` (§11 maps WebCraft's `Host` onto it), and built in RS-118 to
RS-123.

**Before you start:**
- Re-read the queue row, and claim it if no one has.
- **This waits on RS-118 to RS-123 being built and merged in n3xu5-rs** (queue rows 40 and 41). It doesn't wait on
  RS-124 (production): all of it runs against a local n3xu5d. If those rows aren't done, stop and say so.
- Read `MEMBER-SITES.md` in full, and n3xu5-rs `docs/SSO.md`, "Native apps and games". Where this brief and those
  differ, n3xu5's documents win; say where in the commit.

**Decided here:**
- **Sign-in is n3xu5's ordinary native flow** (SSO.md, RFC 8252). WebCraft is the public client `webcraft`:
  - **The flow:** the system browser opens at the authorize URL; PKCE uses S256; `state` is random; the redirect is
    a loopback listener on `http://127.0.0.1:<any free port>/callback` (`std::net`, the IP literal, never
    `localhost`); the code is redeemed with the verifier and no secret.
  - **The listener:** it takes one request whose `state` matches, answers it with a short plain page ("You can
    close this tab and go back to WebCraft"), and stops. It gives up after five minutes, with a sentence.
  - **The issuer is configurable**, `https://sso.n3xu5.art` by default. Endpoints come from its discovery
    document, read with `ureq` as every other call is.
  - **No ID token check and no new crate.** WebCraft uses only the access token, which the API checks. It doesn't
    use n3xu5's `oidc-rp` crate, which brings `reqwest` (a second HTTP client). PKCE is `sha2` and `getrandom`,
    already in the workspace.
  - **Opening the browser:** use craft-libs' `craft-update` `process::open` if it's public and adds nothing new
    to the tree. Otherwise run the same openers directly (`explorer.exe` on Windows, `open` on macOS, `xdg-open`
    or `flatpak-spawn --host xdg-open` elsewhere), as separate arguments with no shell. Say which in the commit.
- **Scopes:** Connect asks for `site:pick`, so the person chooses or makes the site on n3xu5's own page. The token
  response's `scope` names `site:<id>`. Later sign-ins ask for that `site:<id>`. A token carries one site.
- **The token** goes in the keychain through `Timed`, under `webcraft-host:<site id>:n3xu5:token`, with its expiry
  beside it. There's no refresh token.
  - **When it expires:** the window opens the browser again (one redirect while the n3xu5 sign-in lasts).
  - **The CLI and agent tools never open the browser.** They answer "Sign in to n3xu5 again from WebCraft's
    window", and the agent passes that on.
  - **The token is sent only in `Authorization: Bearer`,** and every error passes through `secrets::redact`, as
    in WC-16f2.
- **`HostRef::N3xu5 { id, issuer, api, site, name }`:**
  - `api` is the co-op origin (`https://n3xu5.art`);
  - `site` is n3xu5's site number;
  - `name` is the site's name, for people to read.

  `issuer` and `api` must be `https`, except `127.0.0.1`, `[::1]` and names ending `.test` for local testing. They
  are validated on file open and added to the re-blessed schema; older files open unchanged.
- **The draft is one version with two layers** (MEMBER-SITES §6, amended 11-30 for this brief):
  - `files` is the plain build (`DraftBuild::live`), which is what goes live;
  - `review` is the review build (`DraftBuild::review`), which the draft host serves first.

  `draft` posts the manifest (path, SHA-256, size, for both), `PUT`s only the blobs the reply calls missing, then
  `finish`. Its `Draft` is `{ id: v, label, url }`, where `url` is the draft link, shown once.
- **`addresses()`** gives `/_n3xu5/notes` and `/_n3xu5/uploads`, which are relative, on the draft's own host
  (§5.2). The review layer sends there, and `X-Review-Key` is harmless.
- **Going live is asked for, not done.** n3xu5 makes a version live only from a person's freshly signed-in browser
  session (§9), never from a token. So `Approve` changes, for every provider:
  - **`promote` and `restore` return `Outcome`:**
    - `Live` for every host so far;
    - `Asked { approve: String, request: String }` for n3xu5, after `POST golive`.
  - **On `Asked`:** the window opens `approve` in the browser and says "n3xu5 opened a page in your browser.
    Make it live there." While that line is showing, it checks `GET golive/{r}` every 5 seconds, at most 10
    minutes, and reports `approved`, `declined`, `superseded` or `expired` in words.
  - **`publish_status`** then gives the agent `waiting`, `approved` or `declined` from that check, as today.
  - **The window's own confirmation stays.** For n3xu5 it says what happens next: "WebCraft will ask n3xu5. An
    owner makes it live on n3xu5.art".
  - **`Approve` is still named only in `webcraft-ui`.** No CLI or agent path reaches `golive`.
- **`versions()`:** page through `GET versions` (100 a page, at most 50 pages) into `Version`:
  - `live` from `kind == "live"`;
  - `was_live` from `live_from`;
  - `when` from Unix seconds, through the existing RFC 3339 conversion.
- **`notes(since)`:** page through `GET notes` (50 a page, at most 100 pages), keeping those received after
  `since`. The `NoteFile` id is the note number. `upload(key)` is `GET uploads/{key}`. Marking a note handled on
  n3xu5 (`POST notes/{n}/done`) when it's accepted or dismissed is a follow-up, not this brief.
- **`test()`:** `GET /api/sites/{id}`. Say the site's name, live address, the person's role and the quota left.
  If the role is `editor`, add: "You can make drafts and ask an owner to make them live."
- **Errors become sentences:**
  - `401`: "Your n3xu5 sign-in has ended. Sign in again from WebCraft's window."
  - `403`: n3xu5's fixed text, said as it came.
  - `413` or a quota refusal: the quota left, in words.
  - `451`: "n3xu5 is holding this site. Nothing can be changed until that's resolved."
  - `429`: the wait, in words.
  - A type or path n3xu5 refuses: the path it named.
- **Limits:** WebCraft's own (2,000 files, 25 MB a file) and n3xu5's (`GET /api/sites/{id}`'s limits), whichever
  is lower, checked before anything is sent.

1. **`n3xu5.rs` in `crates/publish`:** the sign-in (`oidc.rs` beside it, if it's bigger than a screen), the host,
   and `Approve` with `Outcome`. Update the existing providers to return `Live`; their tests change only where
   they now match on `Outcome`.
2. **`HostRef::N3xu5`** with its validation and schema.
3. **The editor:**
   - Connect gains **n3xu5**: an issuer field, pre-filled and folded under "Advanced", and **Sign in with
     n3xu5**, which opens the browser and comes back with the chosen site. A line of plain help says a draft's
     link is private to whoever has it, and that going live is approved on n3xu5.art by an owner.
   - The Publish area handles `Asked` as above.
   - Kittests by keyboard.
4. **Tests:**
   - **A stand-in n3xu5** (`std::net`, test-only) with discovery, token and §5.1's routes:
     - the sign-in, with the test acting as the browser on the loopback callback; a wrong `state` refused; a
       timeout;
     - one draft sends both layers' manifests and only the missing blobs;
     - `golive` returns `Asked` and changes nothing; the check reads `approved` and `declined`;
     - versions and notes paging; an upload by key;
     - each error status as its sentence;
     - the token only in `Authorization`, and never in an error.
   - **The existing providers** still pass with `Outcome::Live`.
   - **A sweep:** no CLI or MCP path reaches `golive`, and none opens a browser.
   - **The `HostRef` round trip,** with older files opening.
   - **A real check, `#[ignore]`d,** against a local n3xu5d (`n3xu5d.test-deploy.toml` in n3xu5-rs), with a seeded
     test account and its session as `~/DevOps/WORKFLOW.md` §6 describes. Never a real password, and never
     `n3xu5.art` itself.

**Don't:**
- send the token anywhere but `Authorization` to the configured `api` and the issuer's token endpoint;
- let any agent or CLI path call `golive`, open a browser, or read the token;
- add an HTTP client, an OIDC crate or an async runtime;
- run anything against production n3xu5. That needs RS-124 and Nova's go.

**Done when:**
- `cargo xtask ci` passes.
- The reviewer has read every line of the sign-in, the token handling and the `Approve` change.
- In the real editor, against a local n3xu5d, the reviewer has done all of these:
  - signed in through the browser pane with the seeded account and picked a site;
  - made a draft and opened its link (the review layer shows);
  - left a note with a photo, and got the notes back;
  - asked to make it live, approved it on the local n3xu5 page, and seen WebCraft report it;
  - put the earlier version back the same way.

### WC-17: rated building blocks · designed (`docs/design.md` §15; the notation decided 2026-12-01)

A catalogue of standard elements, widgets and third-party features, each carrying an accessibility and security
rating written like an IP code (`AS42-JD`), decided only by checks a machine runs, and the tests that prove it.
WebCraft shows the rating where a designer picks an entry, and a third-party feature can't be added until it's
rated. Three briefs: WC-17a (the catalogue and the rating run), WC-17b (widgets, and the rating in the editor and
for agents), WC-17c (third-party features). The levels, the letters and the worked examples are §15.2 and §15.6;
this brief doesn't repeat them.

### WC-17a: the catalogue and the rating run · Sonnet (the S-level checks and the CSP serving reviewed line by line by the strongest model; the reviewer runs the rating and reads two records) · **done** (`bea9918`; 26 elements `AS54`; the light/dark switch `AS52-JD` before, `AS53-JD` after its script moved to `mode.js`; review: "needs script" is observed, not assumed, and S2's "names where it goes" is decided by machine)

**Before you start:**
- Re-read the queue row, and claim it if no one has.
- Read `docs/design.md` §15 in full, and the Vault's `00-ecosystem/20-n3xu5/00-core/standards/accessibility.md`
  (rules AX-01 to AX-20) if the Vault is on the machine. Where this brief and §15 differ, §15 wins; say where in
  the commit.
- Read `crates/export/tests/tailwind.rs` (how the browser runs today: `puppeteer-core`, `/usr/bin/chromium`,
  `WEBCRAFT_BUILD_TARGETS`) and `crates/export/src/check.rs`.
- If Nova has answered §15.7's first point differently (another prefix, another ladder), use her answer and say
  so in the commit.

**Decided here:**
- **The catalogue** is `catalogue/<id>/` at the repository root, with `entry.json`, `fragment.webcraft`,
  `script.json` and `rating.json` as §15.3 says. `entry.json` and `script.json` get JSON Schemas beside the
  existing published ones, re-blessed. Ids are 1–64 of `a-z 0-9 -`.
- **This brief's entries are the elements only:** one per `Tag` that export writes as an element (islands
  excluded: they're `X` by definition). Each fragment is the element with the attributes a designer must give it
  (an image's alt, a link's address). Each script is at least "Tab to it if it's operable, read its role and
  name"; the mode switch's also presses Enter and reads the label change in both modes.
- **The fixture page:** the fragment inside a page with `lang`, a title, a sticky `header`, a `main` with an `h1`,
  in the Blueprint preset, exported in light and dark (and high contrast if the preset has it by then). Plain HTML
  target only.
- **The script driver** is one fixed piece of JavaScript inside a Rust test helper (`xtask` or a test-only module),
  as `tailwind.rs` has. It reads `script.json`'s steps, never an entry's code. Steps: `press <key>`,
  `click <visible text>`, `expect focus <name>`, `expect role <role>`, `expect name <text>`,
  `expect state <name> <value>`, `expect origin <host>`, `expect no-origin`, `scripts off`, `reduced motion`,
  `forced colours`, `width <px>`, `text-zoom <percent>`. An unknown step is an error, not a skip.
- **The server** is `std::net`, test-only, on `127.0.0.1`, serving the fixture with n3xu5's `PAGE_CSP` copied
  verbatim (with a comment naming n3xu5-rs `crates/site/src/headers.rs` as its source and the date copied), and a
  second time with `script-src 'none'`. A CSP violation is caught with a `securitypolicyviolation` listener the
  driver adds and with the browser's console.
- **Each level is a list of named checks** (in `xtask`, or a crate of its own if it's bigger than a screen),
  exactly as §15.2's tables say. A check returns `pass`, `fail` or `undecided`; `undecided` stops the ladder as
  `fail` does, and says why in the record.
- **Level 1 extends `check`.** Each `Problem` the A1 level needs gains the AX rule it decides (`Problem::ax()`
  returning `Option<&'static str>`). Missing rules among AX-08 to AX-14 and AX-17 that the model can decide are
  added to `check`, as `Problem`s with sentences like the existing ones. Don't add a second checker.
- **The record** (`rating.json`): the code, each check's id, result and sentence, the date (`chrono`), WebCraft's
  commit, the browser's version, a SHA-256 of the fixture's exported files, the origins and storage keys seen, and
  a `manual` list (empty). Written by the run only, with sorted keys so a re-run with no change is no diff.
- **`cargo xtask rate [id…]`** runs the browser levels; with no browser it says what's missing and stops (exit 2),
  as the tailwind test skips. **`cargo xtask ci`** gains a step that, without a browser, re-exports each entry,
  compares the hash, re-runs level 1, and fails with "re-rate this entry: `cargo xtask rate <id>`" on a
  mismatch.
- **The cross-check with the standard's own checker:** a test, skipped unless `N3XU5_STANDARDS` points at the
  Vault's `00-core/checks/`, runs `check_accessibility.py` on every fixture and fails where it and level 1
  disagree. It runs only that file, which is stdlib Python and does no network for a file argument.
- **The mode switch, before and after:** rate it as it is and commit that record. Then move its script out of the
  page into `mode.js` (the same fixed text, linked with `<script src="mode.js">` at the same place, Astro's as
  `is:inline` still, every target), update the goldens, re-rate, and commit the new record in its own commit.
  The commit message gives both codes.

1. **The catalogue format** and its schemas, with the element entries.
2. **The driver, the server and the checks,** in the order of §15.2's tables.
3. **`check`'s AX ids** and any missing level-1 rules.
4. **`xtask rate` and the CI step.**
5. **The ratings:** run it, commit every element's record; then the switch's change and its new record.
6. **Tests:**
   - each check on a fixture made to pass it and one made to fail it (for S: an unescaped field, an inline
     handler, a request to an undeclared origin, an inline script under `PAGE_CSP`; for A: a missing label, 2:1
     text, a focus style removed, a `tabindex="3"`, an animation that ignores reduced motion, a 16 px target);
   - an `undecided` check stops the ladder;
   - the record is byte-identical on a re-run with no change;
   - the CI step fails when a fragment changes and passes after `xtask rate`;
   - `script.json` with an unknown step is refused.

**Don't:**
- write a rating by hand, or let any path but the run write `rating.json`;
- add a browser automation crate, an async runtime or an HTTP client (the driver is the existing `puppeteer-core`
  set-up; the server is `std::net`);
- contact any origin but `127.0.0.1` in this brief's runs;
- change n3xu5-rs, or the Vault's standard or checker. Proposals go to Nova (§15.7).

**Done when:**
- `cargo xtask ci` passes, and `cargo xtask rate` passes on a machine with Chromium.
- Every element has a committed record, and the switch has two (before and after) in separate commits.
- The reviewer has read every S-level check and the server's CSP line by line, and has read two records against
  the checks that made them: the switch's, and one that fails a level.
- The queue row says which elements reached which codes, and which checks came back `undecided` most often.

### WC-17b: widgets, and the rating in the editor and for agents · Sonnet (the new tags, the `entry` field, the structural signature and the plain-element rule reviewed line by line by the strongest model; the reviewer uses Insert → Widget… by keyboard in the real editor) · **done** (`5cf2048`; the three widgets and `details`/`summary` rate AS54 after review taught the live-region check the disclosure and article patterns; Insert → Widget… covered by kittests, not yet driven in a real window)

WC-17a rated every element. This brief adds the first widgets, and shows ratings where a designer or an agent
picks something: `docs/design.md` §15.4 (amended 12-01: the structural signature and how plain elements rate) and
§15.5.

**Before you start:**
- Re-read the queue row, and claim it if no one has.
- Read `docs/design.md` §15 in full, `crates/rate/` (the catalogue, the record, `xtask rate`), `crates/export/src/check.rs`,
  and how Insert, Properties, Problems and the MCP tools are built today (`crates/ui/src/layers.rs`
  `insert_element`, `island.rs` for a dialog, `listbox.rs`, `problems.rs`, `properties.rs`, `crates/mcp/src/tools.rs`).
  Where this brief and §15 differ, §15 wins; say where in the commit.
- Don't work in a tree another session is building in, and never use `git stash`: set work aside as a commit on your
  branch.

**Decided here:**
- **Two new tags, for the first widget that needs them:** `Tag::Details` (`<details>`) and `Tag::Summary`
  (`<summary>`). The model's rules: a `details` starts with exactly one `summary`, and a `summary` stands only there
  (refused by `Document::apply` and by file open, like the other content rules, with a sentence). Export writes them
  in every target; the importer reads them back (the round-trip property test covers them); `check` treats a
  `summary` with no text as an empty control (a new `Problem`, AX-13's sense: a control needs a name). Each gets an
  element entry in the catalogue, rated.
- **Three widgets**, each a `catalogue/<id>/` entry of kind `widget` with a fragment, a script and a record:
  - `navigation-bar`: a `nav` holding a `ul` of three `li`s, each a link to a page of the fixture site;
  - `card`: an `article` holding an image with alt text, an `h2` whose text is a link, and a paragraph (no "read
    more" link: the heading is the link, so link text says where it goes, AX-14);
  - `questions`: a `section` with an `h2` and three `details`, each a `summary` and a paragraph. Its script opens
    and closes one by keyboard and reads `expanded` in the tree, and again with scripts off (it needs none).

  Each widget's script must reach A3 or its record must say which check stopped it. Rate them with `cargo xtask
  rate` and commit the records. The review layer is not in this brief (it isn't placed by Insert, and rating it
  needs the review build as its fixture): a follow-up.
- **Shipping the catalogue to the editor:** a small crate, `webcraft-catalogue` (say why in the commit: the editor,
  the CLI and the MCP server need the entries and records, and must not depend on the rating run's browser code).
  It holds the entry and record types (moved from `webcraft-rate`, which then depends on it) and the entries
  themselves, embedded at build time by a `build.rs` that reads `catalogue/*/` and writes `include_str!`s. A record
  embedded is a record read at run time through the same parser, so the editor shows exactly what was committed.
- **`Element.entry: Option<EntryRef { id, hash }>`** (`#[serde(default, skip_serializing_if = "Option::is_none")]`),
  set on the outermost element when a widget is placed; schema re-blessed; older files open unchanged.
- **The structural signature** (`webcraft-catalogue`, one function): SHA-256 over a canonical form of the subtree
  with the words left out as §15.4 says (text, layer names, link addresses, image sources, alt text) and every
  other field kept, colours set through a theme token kept as the token's name. The catalogue computes each
  widget's signature from its fragment at build time; `EntryRef.hash` is that value. It is compared when a rating
  is shown; nothing watches edits. Setting `entry` by hand on a copy of identical structure is allowed: it is the
  same structure, and it was rated.
- **Ratings of what's on a page** (`webcraft-catalogue::rate_page`, `rate_site`):
  - an element with an intact `entry`: the widget's rating, for its whole subtree;
  - otherwise each element rates as a plain element (§15.4): its tag's element entry, lowered by `check`'s
    problems on it, capped at `A2` when operable;
  - the new `Problem::TooWide { page, path, px }`: a fixed width over 320 px at the smallest screen with no
    breakpoint override (it can't reflow; caps a plain element at `A3`);
  - an island or page code makes the page `X` on both axes;
  - a page is the weakest of its parts per axis, letters joined; the site is its weakest page. Each digit carries
    the part that set it.
- **The meaning in words:** one function turns a code into a sentence, one clause per digit and one per letter
  (§15.5's example), through `tr`. The same words everywhere: Insert, Properties, Problems, the agent tools.
- **Insert → Widget…** (a dialog, as Code island… is): a listbox of the `widget` entries (third-party ones come in
  WC-17c), each row its name, its code and the meaning in words. The code is never conveyed by colour alone.
  "Details" opens a view of every check, grouped by axis and level: result in words, its sentence, the AX rule it
  cites, the record's date, "measured in the Blueprint preset", and each letter spelled out. Insert places the
  widget's fragment with `entry` set, through `insert_element`. Follows the WAI-ARIA listbox and dialog patterns:
  arrows move, Enter inserts, Esc closes and returns focus to where the dialog was opened from.
- **Properties:** for a selected element inside a placed widget, a read-only line "Rating: AS53-JD, …" with the
  meaning, or "Changed since it was rated: it now rates as plain elements, AS2… ." For any other element, its
  plain-element rating.
- **Problems:** one line at the top for the site ("This site rates AS24 because of the link Home on About" naming
  the part that sets each digit), and `TooWide` in the list like any problem.
- **Agents (MCP and CLI):**
  - `list_widgets { min?: "AS32" }` → each widget's id, name, code, meaning and record date, filtered to those at
    or above `min` on both axes (`X` is below everything);
  - `insert_widget { id, path? }` → places it as Insert does, through the same `Command::Add` so
    `Document::apply` judges it (roles and handover apply as to any add);
  - `site_rating` → the site's code, meaning, and the parts that set each digit;
  - in simple mode, the same words as the window. An entry of kind `third-party` is refused with "Third-party
    features are added in WebCraft's window" (WC-17c adds the confirmation).

1. **The tags** in the model, edit, export (every target), import and check, with their goldens and element
   entries.
2. **`webcraft-catalogue`**, with the types moved, `build.rs`, the signature and `rate_page`/`rate_site`.
3. **`Element.entry`** and the schema.
4. **The three widgets**, rated and committed.
5. **The editor:** Insert → Widget…, the details view, Properties' line, Problems' line.
6. **The agent tools** and the CLI (`webcraft-cli rating` printing the site's code and parts).
7. **Tests:**
   - the content rules for `details`/`summary`, refused with sentences; export and import round trips;
   - the signature: unchanged by words and token colours, changed by a tag, an added child, a layout or a size;
   - `rate_page`: an intact widget, a changed one (plain elements), an operable plain element capped at `A2`,
     `TooWide` at `A3`, low contrast at `A1`, an island making `X`, letters joined;
   - the meaning sentence for every digit and letter;
   - `list_widgets` with and without `min`; `insert_widget` judged by `Document::apply` (refused on a locked part
     when handed over); a `third-party` entry refused;
   - kittests by keyboard: Widget… opens, arrows move, Enter inserts and says so, Details opens and Esc returns
     focus; Properties' and Problems' lines are in the tree with their words.

**Don't:**
- let any rating be computed from anything but committed records and live `check` results;
- show a rating without its words, or by colour alone;
- add a browser, network or async dependency to the editor, the CLI or `webcraft-catalogue`;
- touch the rating run's checks except to move the types.

**Done when:**
- `cargo xtask ci` passes, and `cargo xtask rate` has rated the new elements and widgets.
- The reviewer has read the new tags' rules, the `entry` field, the signature and `rate_page` line by line.
- In the real editor, by keyboard only, the reviewer has opened Insert → Widget…, read a widget's details, inserted
  the questions widget, seen its rating in Properties, changed a word (rating kept) and a padding (it says
  "changed since it was rated"), and read the site's line in Problems; and an agent through `webcraft-cli mcp` has
  listed widgets with a minimum and inserted one.

### WC-17c: third-party features · Sonnet (the new tag's export and its URL building, the designer-only gate, `video.js` and the confirmation reviewed line by line by the strongest model; the reviewer adds a video through the confirmation in the real editor) · **done** (`c4f3bef`; `youtube-player` AS11-JTD, `youtube-poster-first` AS12-JTD after §15.2's 12-02 amendment; what the runs found is `docs/design.md` §15.7b; the confirmation covered by kittests, not yet driven in a real window)

The first feature that brings another party in: a YouTube video, both ways, rated, and added only after the designer
confirms what it sends. `docs/design.md` §15.6 is the design, and its worked example predicts the codes.

**Before you start:**
- Re-read the queue row, and claim it if no one has.
- Read `docs/design.md` §15 in full (with §15.7a, as built), `crates/catalogue/`, `crates/rate/` (the checks, the
  driver, `xtask rate`), the `designer` flag in `crates/edit/src/command.rs` (`SetRole`), the export report
  (`crates/export/src/targets/mod.rs`, `Report`) and how the light/dark switch writes `mode.js`. Where this brief and
  §15 differ, §15 wins; say where in the commit.
- Never use `git stash`; set work aside as a commit on your branch.

**Decided here:**
- **The model: `Tag::Video { host: VideoHost, id: String, title: String, poster: Option<String>, load: VideoLoad }`.**
  - `VideoHost::YouTube` is the only host for now; the enum is there so others (PeerTube first, as n3xu5's own
    option beside the mainstream one) can follow, each a catalogue entry of its own.
  - `id` is YouTube's video id: exactly 11 of `A-Z a-z 0-9 - _`. Anything else is refused, so the id can never
    carry a path, a query or markup.
  - `title` is the video's title, 1–200 characters, required: it names the player (`title`) and the link.
  - `poster` is a path inside the site's folder, by the same rules as an image's `src` (no scheme, no `//`, no
    leading `/`, no `..`; `.jpg`, `.jpeg`, `.png`, `.webp` or `.avif`). WebCraft never fetches a poster from YouTube.
  - `load` is `Player` (the plain embed) or `PosterFirst`.
  - Content rules: a video stands where an image may, holds no children and no text of its own, and can't be inside
    a link or a button. Schema re-blessed; older files open unchanged.
- **Export, every target, through the one element writer:**
  - **`Player`:** `<iframe src="https://www.youtube-nocookie.com/embed/{id}" title="{title}" loading="lazy"
    referrerpolicy="strict-origin-when-cross-origin" allow="encrypted-media; picture-in-picture; fullscreen"
    allowfullscreen></iframe>`. The URL is built from fixed text and the validated `id`, never from a string a
    person typed whole.
  - **`PosterFirst`:** a `figure` with `data-video="{id}"` holding the poster (`<img src="{poster}" alt="">`, the
    words being in the link) when there is one; a link `<a href="https://www.youtube.com/watch?v={id}">Watch
    “{title}” on YouTube</a>`; and `<button type="button" data-video-play hidden>Play here (loads YouTube)</button>`.
    Nothing in it contacts another origin.
  - **`video.js`**, written once per site when any page has a poster-first video, linked at the end of `<head>` as
    `mode.js` is (Astro's as `is:inline`): fixed text, never the designer's. It un-hides each play button; on a
    click it replaces the figure's poster and button with the same `iframe` as `Player`, keeps the link, and moves
    focus to the `iframe`. With scripts off the button stays hidden and the link works.
  - **The report:** export's `Report` gains `third_party: Vec<ThirdParty { page, path, entry, origins, csp }>`, one
    per video, and the CSP additions the site needs in one line (`frame-src https://www.youtube-nocookie.com`).
    The export dialog shows them; `webcraft-cli export` prints them.
  - **The importer** reads back what export writes (both forms), and nothing else as a video: an `iframe` WebCraft
    didn't write stays what it is today (reported, not kept).
- **Only the designer adds another party** (the same rule as roles, §14.6):
  - a new command `AddThirdParty { parent, index, element, #[serde(skip)] designer: bool }`, refused without
    `designer`, which is never read from JSON;
  - `Document::apply` refuses **any** other command (`Add`, `Duplicate`, `SetTag`, a paste, a proposal accepted
    from notes) whose result holds more third-party elements than the site held before, with "Third-party
    features are added in WebCraft's window". Agents, the CLI and files can't add one; removing one is always
    allowed;
  - a site file that already holds videos opens as it is (the designer's own file), and Problems lists each:
    "This site loads YouTube on About (a video)".
- **The catalogue:** two `third-party` entries, `youtube-player` and `youtube-poster-first`, with `provider:
  "YouTube"`, `terms`, `csp`, and `origins`, each origin with what it receives. List the origins the rating run
  sees, every one, each with what the reader's browser sends it (at least the IP address, and the page's origin
  where the referrer policy lets it through). An origin the run sees that the entry doesn't list fails S1, so the
  list can't be short.
- **Rating them:** `cargo xtask rate --third-party [id…]`, `#[ignore]`d in CI and run by hand. It is the only run
  that contacts anything but `127.0.0.1`: from its own empty browser profile, with a fixed public test video id
  (choose one whose uploader is YouTube's own channel, and name it in the commit). Record what it finds, whatever
  it is: §15.6 predicts `AS11-JTD` and `AS12-JTD`, and a different code is a finding, not a failure. CI keeps
  checking the fixture hash and level 1 of third-party entries, as for every entry, without the network.
- **Ageing:** a third-party record's date is shown as "rated N days ago"; past 90 days the details view and the
  confirmation add "it may have changed since; re-rate it". Records of other kinds don't age.
- **Insert → Widget…** lists third-party entries in a group of their own after the widgets ("From another
  party"), each row with its code and words as now. Choosing one opens **the confirmation** (a dialog, WAI-ARIA
  alertdialog), which names: the provider; each origin and what it receives; what is stored on the reader's
  device; the rating, its words and how many days ago it was rated; the CSP additions a host will need; and a link
  to the provider's terms. Then the video's fields (the video's address or id, read into the id; the title; the
  poster, chosen from the site's folder; the way it loads, poster-first chosen first). "Add" runs `AddThirdParty`
  with `designer` set; Cancel and Esc change nothing and return focus. Duplicating a video in the window asks the
  same confirmation.
- **Properties** of a video: its fields, editable by the designer (`SetVideo`, designer-only like
  `AddThirdParty`), and its rating line, as for widgets.
- **Agents:** `list_widgets` lists third-party entries too, with `kind`; `insert_widget` and every other path
  still refuse them with the sentence above; `site_rating` names a video when it sets a digit.

1. **`Tag::Video`** in the model, its content rules and the schema.
2. **The designer-only gate** in `crates/edit`: `AddThirdParty`, `SetVideo`, and the count check in `apply`.
3. **Export** of both forms in every target, `video.js`, the report; **import** of both forms; goldens.
4. **The catalogue entries** and `--third-party` in `xtask rate`; rate both and commit the records.
5. **The editor:** the group in Insert → Widget…, the confirmation and the fields, Properties, Problems' line.
6. **Tests:**
   - the id, title and poster rules refused with sentences; a video inside a link refused;
   - every command path that would add a video without `designer` refused (`Add`, `Duplicate`, `SetTag`, a paste,
     an accepted note, MCP `apply`, `webcraft-cli apply`), and removing one allowed;
   - export of both forms in every target, with a hostile title (quotes, a tag, template braces) escaped;
     `video.js` linked once; the report's origins and CSP line; import round trips;
   - with scripts off (the existing browser harness), the poster-first figure's link works and the button stays
     hidden; with scripts on, a click puts the player in and focus on it;
   - the ageing words at 89 and 91 days;
   - kittests by keyboard: the group, the confirmation's words, Cancel returning focus, Add placing the video.

**Don't:**
- contact YouTube, or any origin but `127.0.0.1`, outside `cargo xtask rate --third-party`;
- fetch a poster or anything else from YouTube in the editor or at export;
- build an embed URL from a string a person typed, or let the designer's words reach `video.js`;
- let any path but the window's confirmation add a third-party element;
- add a dependency.

**Done when:**
- `cargo xtask ci` passes, and both entries have records from a `--third-party` run, committed.
- The reviewer has read the tag's validation, the URL building, the gate in `apply`, `video.js` and the
  confirmation line by line.
- In the real editor, by keyboard, the reviewer (or the implementer, if a display is free; say which) has added a
  poster-first video through the confirmation, exported, opened the export in a browser with scripts off (the link
  works) and on (Play here puts the player in), and seen an agent refused when it tries to add one.
- The queue row records both codes and every origin the run saw.

### WC-18 to WC-21: from the artcraft#2220 comments of 11-24 to 11-30 · sorted 2026-12-02 (the strongest model)

Six comments after ours of 11-18; no maintainer reply yet. What was asked, and where it goes:

- **A mobile app** (asked twice). WebCraft runs only on the desktop. The web build (`docs/editor.md` §9) comes
  first, since it is also what live-site editing (the 11-18 ask, `docs/design.md` §7) stands on; a narrow, touch
  layout of the editor follows it. → **WC-18a** the web build, **WC-18b** narrow and touch.
- **A file and FTP manager**, as Dreamweaver's Files panel: the site's own files beside the canvas, and the remote
  side of a host. The hosts that hold files exist (WC-16f1: folder, SFTP, WebDAV, S3; WC-16f2: git); nothing lists
  them as files. → **WC-19** a Files area: local tree, the host's tree read through `FilesHost`, put and get of
  single files, with what would be overwritten said first.
- **Editing in the live preview** (WYSIWYG "Live View", and switching code and visual). The code view (WC-07h) and
  the preview (WC-07c) exist; text can't be changed in the rendered page. The review layer (WC-16b) already runs
  in a real browser and posts back to the editor, so an edit layer on the same path is the likely route, with
  edits coming back as commands, not as HTML. → **WC-20** design first (the strongest model), then briefs.
- **Choosing an AI, or none, on first run** (from a community fork adding MCP to an open editor). WebCraft has its
  MCP server (WC-11b) and the client's agent (WC-16e), and nothing asks. → **WC-21** first run asks: no agent (the
  default), or which agent may connect; the choice is a setting, changeable later, and with "none" the control
  channel doesn't open.
- **Already there:** clicking components to add them (Insert → Widget…, WC-17b), drag and drop on the canvas
  (WC-07g, WC-07k), the code view, SFTP publishing (WC-16f1).
- **Later:** a community catalogue of parts and plugins, as Open Element had: WC-17's ratings are its ground (a
  shared part gets rated before it can be added); nothing to brief until WC-17 has been used.
- **Noted, not taken:** links to listmonk and two other SaaS alternatives (outside WebCraft); Servo, as an engine
  for the preview, is worth a look once WC-20 is designed.

### WC-18a1: the core crates build for the browser · Sonnet (reviewed by the strongest model) · brief (C, 2026-12-03)

First half of the web build (`docs/editor.md` §9; asked on artcraft#2220 for mobile and live-site editing).
**Goal:** `cargo check --target wasm32-unknown-unknown` passes for `webcraft-model`, `-style`, `-reflow`,
`-edit`, `-preview`, `-export`, `-import` and `-ui`, with behaviour on the desktop unchanged.
1. Run the check crate by crate and list each blocker (file system, threads, processes, a dependency
   that doesn't build for wasm32) in this section before changing anything.
2. Move file-system work behind what already exists: `ui` goes through its `Files` trait
   (`crates/ui/src/files.rs`); `export`'s `write_to`/`into` (`std::fs`, `lib.rs:319`) stay, behind
   `#[cfg(not(target_arch = "wasm32"))]`, with the in-memory `Vec<File>` API as the one both use.
3. Crates that can't come (`publish`: keychain and `ureq`; `mcp`: `craft-control`) stay out of the web
   graph: `ui` takes them through features the desktop app turns on, default on, so nothing changes there.
4. `just check` gains `check-wasm` running step 1's command, so the web build can't silently break.
**Done when:** `just check` (with `check-wasm`) passes; the desktop app and every kittest unchanged.
No new crates.

**Step 1 result (2026-12-03, `cargo check --target wasm32-unknown-unknown --locked -p webcraft-<crate>`):**
- `model`, `style`, `reflow`, `edit`, `preview`, `import`: build as they are. No blocker.
- `export`: builds (`std::fs` compiles for wasm32 and only fails when called), but `write_to` (`lib.rs:319`) and the
  `into` module (`into.rs`, symlink checks, `File::open`, `create_dir_all`) would fail at run time in a browser.
  Blocker is semantic, not a build error: put them behind `cfg(not(target_arch = "wasm32"))`.
- `ui`: does not build. The one build error is `webcraft-publish` (a dependency of `ui`: `app.rs`, `files.rs`,
  `publish.rs`, `lib.rs`) pulling `ureq` -> `rustls` -> `ring 0.17` (its build script refuses wasm32-unknown-unknown),
  and `getrandom 0.2` without its `js` feature. Neither can be fixed from here without a new crate or feature, so the
  whole `publish` crate stays out of the web graph (step 3).
- `craft-control` (`ui`'s agent tools and Preferences): builds for wasm32 (checked inside `ui` once `publish` was out), so it stays.
- No `std::thread` or `std::process` use in these crates. `Instant::now` (`ui/src/publish.rs`) is inside the
  publish module that leaves; `SystemTime::now` (`ui/src/third_party.rs:64`) panics at run time on wasm32 (compiles).

**What was changed (WC-18a1):** `export`'s `write_to`, `write_target_to`, `write_styled_to`, `write_review_to` and `into`'s
file-system functions (`plan`, `plan_project`, `plan_site`, `apply`, `read_manifest` and their helpers) are
`#[cfg(not(target_arch = "wasm32"))]`; `ui` has a default-on `publish` feature (`webcraft-publish` optional), and without it
`publish_off.rs` stands in for the Publish area ("Publishing isn't available here."); `cargo xtask ci` (so `just check`) and
`just check-wasm` run the wasm32 check. Left for WC-18a2: `ui/src/third_party.rs` `today()` uses `SystemTime::now`, which
panics in a browser (it needs the host's clock).

### WC-18a2: the web app on the host bridge · Sonnet (the bridge and packaging reviewed by the strongest model) · after WC-18a1

`apps/webcraft-web`: eframe's web runner, the same `ui` as the desktop, `craft-web-host` (craft-libs, the
pinned rev) for files, as every Craft web build does now (storytold/craft-libs#358).
1. A web `Files`: `open` asks the host (`webcraft:ready`, then the host's `open` gives the bytes of a
   `.webcraft` file); Save sends `webcraft:save` with an `id` and clears dirty on `saved`; `dirty` is posted
   when unsaved changes appear or go. Anything else (folders, export, review drafts, publishing, agents)
   answers with the trait's existing "isn't available here" sentences.
2. Running unframed (no host), a small built-in page lets a person open a `.webcraft` file from disk and
   download it again, so the build is usable on its own.
3. Packaging the way storytold's apps do: `packaging/web/package.sh` writing `webcraft-web-<ver>.zip` with
   `index.html`, the hashed `.js`/`.wasm`, `HOSTING.md` (the contract version, `?host=parent` and
   `data-host="page"`, what's not available on the web), the licences, and `SHA256SUMS.txt`. Copy FigCraft's
   layout (`static/office/figcraft/0.19.0/` in n3xu5-rs shows the result).
**Done when:** the zip builds; opened locally it draws with no console errors; a page host opens a
`.webcraft` file into it and gets the save back (a test page under `apps/webcraft-web/test/`); the
desktop is unchanged.

**What was changed (WC-18a2):** `apps/webcraft-web` (eframe's web runner around `webcraft-ui`, `default-features = false` so no
publishing). `files.rs` is the web `Files` over a small `Surface` (so the logic is tested natively); `browser.rs` is the browser side
(`craft-web-host`, a picker and a download, all through `web-sys`); `web.rs` starts the runner and listens for `open` and `saved`. Hosted:
`webcraft:ready` after start-up, the host's `open` opens the site, Save and Save As post `webcraft:save` with an `id` (Save As with
`saveAs: true`), and `webcraft:dirty` stays true until `saved`, though the editor marks the site saved at once (the host's dirty is
`edited or a save unconfirmed`; File, Open in the menu says the host opens files, as there is no message to ask for one). Unframed: File,
Open is the browser's picker and Save a download. Unsaved changes are saved, not asked about, before New or Open (no dialog to ask with).
Folders, export, review drafts, pictures, publishing and agents answer "isn't available here"; preferences and recent files aren't kept.
`webcraft_ui::set_clock` gives `third_party::today()` the browser's clock (the system clock panics on wasm32). `just check-wasm` and
`just check` also check `webcraft-web` for wasm32. `packaging/web/package.sh` writes `dist/release/webcraft-web-<ver>.zip` (`index.html`,
hashed `.js` and `.wasm`, `HOSTING.md`, licences, `SHA256SUMS.txt`); build with Trunk (`cargo install trunk --locked`, and the
`wasm-bindgen-cli` version the lockfile names). Wasm-opt is off (`data-wasm-opt="0"`): Trunk downloads Binaryen for it, which wasn't
possible here; the unoptimised `.wasm` is about 13 MiB, under the 24 MiB the script allows. (By 2026-12-24 it had grown to 34 MiB, so the
package builds with the `web` profile and Wasm-opt is on, `data-wasm-opt="z"`.) `apps/webcraft-web/test/` is a test page host
(`serve.sh`, then `http://127.0.0.1:8772/test/?sample`); its few lines of JavaScript are the host's, not the app's, and aren't packaged.

### WC-18b: narrow and touch · **designed** (2026-12-30, `docs/editor.md` §13) · after WC-18a2 (complete)
The editor at phone width and by touch: which panels collapse, how the canvas takes a finger. Five parts, in this sequence. Each one is
complete alone. The desktop layout (720 by 480 points or more) does not change in any of them.

### WC-18b1: one area at a time, and a finger that scrolls · C · **done** (2026-12-30)
`docs/editor.md` §13.1, §13.2, §13.3 (tap, drag, press then drag), §13.5 and §13.6.
1. `App::ui` draws the narrow layout when the window is less than 720 points wide or less than 480 points high: the menus, the one area that has the
   keyboard (the canvas at the start), the status line and the area bar. The sizes of the desktop areas stay as they were.
2. The area bar is a tab list with one tab for each visible area. It scrolls to the side, and the open tab scrolls into view.
3. In the narrow layout the controls are 44 points high, from the spacing of the style.
4. On the canvas, a drag with a finger scrolls. A long touch, then a drag, does what a drag with the mouse does. A mouse does not change.
**Tests:** kittests at 375 by 667, at 844 by 390 and at 720 by 480: which areas are in the accessibility tree; the bar by tap and by keyboard; F6; a
command that opens an area; the sizes of the controls; the round trip narrow, wide, narrow; a finger drag scrolls and changes nothing in the
site; a long touch and a drag moves the element; a mouse drag moves it as before. **Done when:** the gate passes, and pictures of the web build at phone width are in the PR.

**What was changed (WC-18b1):** `crates/ui/src/narrow.rs` has the limits, the sizes for a finger, the area bar and the one area. The rows of tabs of
the bar and of the Publish area are one function now (`tabs.rs`). `App::ui` draws `narrow_area` or `wide_areas`; the second one is the old code, moved.
On the canvas, a drag with a finger goes to the scroll area of egui, so the page continues to move after the finger lifts. A long touch starts what
a drag with the mouse starts. A defect is corrected on the way: a browser sends "the pointer is gone" together with the end of a touch, so an
element or a box that a finger moved went back to its old place. A browser also sends no "the button is up" when the phone takes a touch away, so the
canvas remembers that the press came from a finger. A separate review found that text in a field was lost when another area opened; this is
corrected and has tests. Tests: `crates/ui/tests/narrow.rs`.
**Seen in a browser** (Chromium with touch, 375 by 667 and 844 by 390): open a sample, select, scroll, move with a long touch, edit a text with
two taps, and all of the areas. **Not tried:** a real phone, and a phone keyboard.
**Left:** a drop-down and a menu row are 30 points high (WC-18b3). A long touch near the edge of the page does not scroll it (WC-18b4). The rows in dialogs are
low (WC-18b3). The two panes of the Code area stand side by side, which is narrow on a phone (WC-18b3).

### WC-18b2: text with the phone keyboard · C · **done** (2026-12-30)
`docs/editor.md` §13.4. Done and Cancel above the page while a text is open on the canvas; the edited line scrolls to the visible part;
the web build knows the height of the phone keyboard (`visualViewport`, and `interactive-widget` in `index.html`) and the height limit of the narrow
layout does not use it. **Tests:** kittests for Done, Cancel and the scroll position with a height that becomes smaller. A browser without a phone
keyboard cannot prove this part, so it also needs a try on a real Android phone and a real iPhone, or the PR says that nobody did it.

**What was changed (WC-18b2):** Done and Cancel stand in the place of the toolbar of the canvas while a text is open. They are drawn before the text
field, because the field ends the edit when a person presses a different control. `keep_field_in_view` in `narrow.rs` scrolls the line with the caret into view when the
room becomes smaller, on the canvas, in Properties and in the inspector of the Backend area. `apps/webcraft-web/src/keyboard.rs` reads
`visualViewport`, gives the page the visible part and tells the editor the size without the keyboard, so a tablet keeps its layout. The area bar does not show
while the keyboard is open on a phone. Tests: `crates/ui/tests/narrow.rs` and `keyboard.rs`.
**Seen in a browser** (Chromium with touch, and a `visualViewport` that a script makes smaller). **Not tried:** a real phone. These points need one: does the keyboard of an iPhone open at the
second tap, or only at a third one; does autocorrect change the correct word; does the page stay in place when Safari moves it.
A separate review found that the line came into view one frame late, that a tablet lost its open text when the keyboard closed, and that a tablet on its
side had no room for the page. These are corrected and have tests that look at the first frame.
**Left:** the fields in dialogs (WC-18b3). A page that shows the editor in a frame must make the frame smaller itself, because a frame does not hear of the keyboard.

### WC-18b3: dialogs and menus on a phone · C · **done** (2026-12-30)
`docs/editor.md` §13.2 and §13.5. Each dialog fits in 320 by 568 points: its contents scroll, its fields are not wider than the window, and its buttons
stay visible. Undo and Redo are one tap away, not two. The panes of the Code area stand one above the other. The note above the web build, which
takes 75 of the 667 points, gets a way to close it that a screen reader can use. The rows of the menus are 44 points high in the narrow layout; the menu bar is craft-libs' own (`craft-ui`), so a missing setting
is an upstream request, not a copy. **Tests:** one kittest that opens each dialog at 320 by 568 and checks that each control is in the window or
in a scroll area.

**What was changed (WC-18b3):** all 25 dialogs use `crate::dialog::show`, with `last_row` for the buttons that answer, and `list` and `row` where a part is
different on a phone. In a window with room this is egui's own box, as before. The menus needed no upstream request: craft-ui lets an app set its sizes, and
`crates/ui/src/sizes.json` makes the controls of the larger density 44 points high. Undo and Redo have buttons. The panes of the Code area stand one above the other. The
note of the web build has a Close button. **Tests:** `fits_a_phone` in `crates/ui/tests/common/mod.rs` looks at a dialog at 320 by 568, at the same
size with a keyboard of 250 points, and at 568 by 320. The tests that open each dialog call it. `crates/ui/tests/narrow.rs` has the menus, Undo and Redo and the Code area.
**Seen in a browser** (Chromium with touch): the samples, Export, Insert, the menus, the Code area and the note. **Not tried:** a real phone.
A separate review found that a last row of two lines grew without end, that a long list went back to its active row when the finger lifted, that a dialog
kept its phone width in a larger window, and that the answer to a button, or the control that Tab goes to, could be out of view. These are corrected and have tests in
`crates/ui/src/dialog.rs` and `narrow.rs`. A list now shows its active row only when that row changes, at each window size.
**Left:** the three columns of the Backend area are narrow on a phone (§13.7 of the design keeps them so).

### WC-18b4: zoom, and handles for a finger · C · **done** (2026-12-30)
`docs/editor.md` §13.3 and §13.5. Pinch and two fingers on the canvas; Zoom in, Zoom out and Fit in the toolbar; the page scrolls in the two directions
when it is zoomed, and also when an element is moved to its edge; a size handle accepts a finger in an area of 44 points, and the nearer handle takes it. Zoom is not in the file and does not
change the width of the page. **Tests:** kittests with two touches; a zoomed page selects the correct element; each zoom command without a gesture.

**What was changed (WC-18b4):** `crates/ui/src/canvas/zoom.rs` has the zoom, the three buttons and the scroll at the edge. `crates/ui/src/canvas/sizing.rs`
gives each handle its area for a finger. **Tests:** in `crates/ui/tests/narrow.rs`, and in `apps/webcraft-web/src/touches.rs` for the second finger in a browser. **Not tried:** a real phone.
A separate review found 12 points. The most important: the page went out of view while a finger held an element at its edge, a second finger in a browser
dropped the element, and a zoom that started on a handle changed the size. All are corrected.
**Left:** the handle at the right of the page is not 44 points in a phone's width (§13.5 says why). Ctrl and the wheel do not zoom the page, and the View menu has no zoom.

**What was changed (the page of the browser version, 2026-12-30):** the note on the page lists what the browser version can't do, and the browser asks
before unsaved changes, or words in a field, are lost (`leaving.rs`). The menu bar was cut off on a phone until the first tap: the editor drew no other
frame after the bar became higher (`menu_high`).

### WC-18b5: a run on real phones · a person · after WC-18b1 to WC-18b4
A person who did not build it opens the web build on an Android phone and on an iPhone, does the tour, and writes
down each problem in `docs/dogfood/`. This part needs a person and two phones. No emulator can do it.
Look also at these: two taps on a slow phone (egui measures their time when it draws, so a slow phone can miss the second one), a palm that touches the
screen while a finger moves an element, and a zoom that starts at the edge of the screen.
The web build can go on GitHub Pages for this (`.github/workflows/web-page.yml`, `packaging/web/HOSTING.md`). Nova turned Pages on, on 2026-12-30.

### WC-21: first run asks whether an AI agent may use WebCraft · any · brief (C, 2026-12-03) · issue #4

**Why:** craft-libs' `AgentSettings::default()` has `allow_agent_control: true`, so today a fresh install lets
any local agent connect until the person turns it off in Edit → Preferences → Agents. Asked on
storytold/artcraft#2220: "on setup it asks which AI you want to use or none".
1. WebCraft's own default becomes **off** (app policy, kept local; craft-libs' default is unchanged): a fresh
   preferences file has `allow_agent_control: false`. An existing file keeps what it says.
2. **First run** (no preferences file yet, or one without a new `agents_asked: true` flag in WebCraft's own
   prefs, `apps/webcraft/src/prefs.rs`): a dialog over the empty editor, "Let AI agents use WebCraft?", with
   *No* (default, focused) and *Yes, on this computer only*, and one line saying agents connect only from this
   computer and can be changed in Preferences. The answer sets `allow_agent_control` through the same path
   Preferences uses (`take_agent_settings_change`), and sets `agents_asked`.
3. With No, nothing listens: `serve_agents` already starts and stops listening from the settings; check that
   `webcraft-cli mcp` gets a plain refusal, not a hang.
4. The web build (no agents there) never shows it.
**Tests:** kittests: the dialog appears on a fresh start and not again; Enter takes No; Yes then No round-trips
through Preferences; with No the control server isn't listening. Accessibility per AGENTS.md (dialog takes and
returns focus, Esc is No). **Done when:** `just check` passes.

### WC-19: a Files area for the site's own files and a host's · Sonnet (the host side reviewed by the strongest model) · brief (C, 2026-12-03) · issue #2

**Why:** Dreamweaver's Files panel, asked for on artcraft#2220. Every host that holds files already speaks
`webcraft_publish::store::Store` (`list`, `get`, `put`, `delete`, `exists`; folder, SFTP, WebDAV, S3, git).
1. A **Files** area (`crates/ui`, beside Pages and Layers): two lists, *This site* (what an export would write,
   from `webcraft_export`, plus the site file's `images/`) and *On the host* (the connected host's `list("")`,
   read through the Publish area's existing connection and credentials, never a second way to sign in).
2. Per file: **Get** (host → the site's folder, desktop only) and **Put** (site → host), one file at a time.
   Before either writes, it says what would be replaced ("Replaces index.html on the host, changed …") and
   asks. Nothing deletes on the host from here.
3. The host side runs through the same worker thread and `Files::publish`-style request/answer the Publish
   area uses, so the window never blocks; errors read as the Publish area's do.
4. Not on the web build, and not for the n3xu5 host (its files are versions, not a folder).
**Tests:** against the folder store and the existing stand-ins (as `crates/publish/tests` do): list both sides,
put asks before replacing, get writes beside the site; a kittest drives the area by keyboard.
**Done when:** `just check` passes; the real-window check (connect a folder host, put one file, see it listed)
is in the PR.

**Built (branch `wc-19-files`):** View, Files (no shortcut; hidden in simple mode and absent from the web build, where it says so). The area
works on the host's *live site*: the files under `live/`, or the folder itself when the live site is at the top, with the marker and
`_webcraft/` never listed or touched. This is a choice the brief left open (it says `list("")`): a file put at the base of a host that keeps
its live site under `live/` would not be on the website. Get and Put always ask, and say whether the file replaces one; a Put's request
carries `replace` only when the person confirmed it, and the host side refuses to write over a file it finds that the person wasn't asked about.
`Request::HostFiles`, `HostGet` and `HostPut` run on the Publish area's worker thread. n3xu5, Cloudflare and Netlify say they hold no files.
**Known limit, shown in the area:** a host that keeps its live site under `live/` replaces everything in it on the next "make live", so a file
put by hand there (a picture, since a draft carries no `images/`) is removed by it; with the live site at the top, WebCraft only removes what it wrote.

### WC-23a: editing text on the canvas · Sonnet (reviewed by the strongest model) · brief (C, 2026-12-03)

`docs/design.md` §16.1. On a selected element that holds text (headings, paragraphs, list items, links,
buttons, captions, labels), **double-click or Enter** opens an editor in place on the canvas: the text drawn
where the layout put it (`crates/preview`'s `Placed` box), a caret, typing, Backspace/Delete, arrows, Home/End,
Shift+arrows to select, Ctrl/Cmd+A, copy and paste as plain text. **Enter** finishes (Shift+Enter is a line
break only where the element allows one), **Esc** cancels, clicking elsewhere finishes. A finished edit is one
`SetText` command (the one Properties sends): one undo step, nothing written when the text didn't change.
The layout follows as you type (re-laid out per change, as the canvas already does per revision). The layer
tree and Properties show the new text at once.
**Accessibility:** the editor is a text-input node with the element's name, the caret and selection exposed
(AGENTS.md accessibility rule 3, "editable surfaces reported editable"); focus returns to the canvas
selection after. **Tests:** kittests driving it by keyboard only (open with Enter, type, finish with Enter;
Esc leaves the text unchanged; undo restores; an element without text doesn't open). **Not:** rich text
inside a paragraph (the model has no inline content yet), editing in the web build's live preview (WC-20).
**Done when:** `just check` passes and the PR says how it was tried in the real window.

### WC-13a: forms in the model, export and import · Sonnet (the model and export changes reviewed by the strongest model) · **built, awaiting review** (branch `wc-13a-forms`)

`docs/design.md` §11.4 and §16.2. **Model:** tags `form`, `label`, `input` with a `type` (text, email, url,
tel, number, date, checkbox, radio, hidden), `textarea`, `select` with `option` children, and a submit
`button`; attributes as typed fields (`name`, `required`, `placeholder`, `value`, `min`/`max` where they apply,
a label's `for` as a reference to the control, never free text). **Content rules (WC-10):** every control has
a label (its own `label`, or a wrapping one); no `form` inside a `form`; `option` only in `select`; radios with
one `name` form a group. Invalid states unrepresentable where the model can make them so, a Problem otherwise.
**Export:** plain HTML that posts without script, to the form's `action` (a path, or empty for "not set": the
check says so). **Import:** the importer reads them back; the round-trip property test covers them. **Editor:**
Insert › Element offers them; Properties edits their fields. **Catalogue:** a `contact-form` entry, rated.
**Tests:** golden files for the export; the content rules; import round trip; a kittest inserting a form by
keyboard. **Not:** endpoints and storing submissions (WC-13b, WC-13c). **Done when:** `just check` passes.

**As built.** Tags `form` (`action`), `label` (`for`), `input` (`kind`, `name`, `id`, `required`, `placeholder`, `value`, `min`,
`max`), `textarea`, `select`, `option` and `submit`, with `crates/model/src/form.rs` judging fields and the references between
elements (`forms_ok`, run by file open, every edit command and export). Refused by the content rules: a field, label or submit
button outside a form, a form in a form, a control in a link or button, an option outside a select, a second control in a label.
Refused by `forms_ok`: bad names and ids, a `for` that names no control of its form (so a referenced control can't be deleted until
the label is changed), an id twice on a page, fields that don't belong to their kind, a name two controls may not share. Reported as
Problems: an unlabelled control, an empty label, an empty select, a form with no action, a form with no send button. The file
format version stays 1: the tags are new variants, so no existing file reads differently. The `contact-form` widget and seven
element entries are rated AS50: the security digit waits on a run that fuzzes what a reader types (`s1-escaped`, undecided by design).

### WC-22a: `webcraft-cli check <url>`, a live site's health · Sonnet · brief (C, 2026-12-03)

`docs/design.md` §16.3. Given a site's address: find its pages (its `sitemap.xml`, else by following its own
links on its own origin, at most 500 pages), and for each report the status code, time to first byte and
total, size, broken links and images (on the same origin; other origins only with `--external`), whether the
page has a `main` landmark and a `title`, and the certificate's expiry for the origin. Output as readable text
and, with `--json`, as a JSON document whose schema is published in `docs/schema/` like the others. Politeness:
one request at a time, a `User-Agent` that names WebCraft and its version, `robots.txt` honoured, a 10-second
timeout per request. **HTTP:** the crate the publishing hosts already use (`ureq`, `crates/publish`); no new
HTTP crate. **Tests:** against a small local server started in the test (as `crates/publish/tests` do for
hosts): a good site, a broken link, a missing image, a redirect, a 500, `robots.txt` refusing a path; the JSON
validates against its schema. **Not:** ratings of live pages (later, with the catalogue's rater), the Status
tab and the client page (WC-22b, WC-22c), schedules. **Done when:** `just check` passes.

### WC-22c: a status page for the client · Sonnet (reviewed by the strongest model) · brief (C, 2026-12-03)

`docs/design.md` §16.3 (the client's depth: "a plain summary they can read and the controls they hold: approve a draft,
put the last version back. Nothing else.") and §14.4 to §14.6. **First slice:** the review build gains a status page,
`review/status.html`, in the review layer's own folder (on Cloudflare that is `/_draft/review/status.html`), written when
the draft is made from what the publishing side knows then, in plain words, with no script, no form, nothing that tracks
the reader and nothing from another site. It says: the site's name; "This is draft N, made <date>" (where a host only
learns the number after it has uploaded, "This is a draft, made <date>"); which version is live and since when, or
"Nothing is live yet", or, when the host could not say, that the page does not know; how many notes the draft has had so far
(0 at creation, and that notes appear on the designer's side); and the client's two controls, each in the words of the
host: how to approve this draft and how to put the last version back (there is no link, because approval is the Publish
area's own confirmed button, or on n3xu5 an owner's approval on n3xu5's go-live page). The layer's bar gets a **Status**
link to it, only when the draft has one. **Export:** `webcraft_export::review_with_status` and `StatusFacts`, values escaped
with `craft-html`, styled by the layer's `review.css` in both themes at 4.5:1 or better, landmarks (`nav`, `main`), one
`h1`, a list. **Publish:** `make_draft` reads the host's versions, builds the facts and the per-host words
(`webcraft_publish::approval_words`), and a host that knows the number when it writes (the hosts of files, which is folder,
SFTP, WebDAV, S3, GitHub and Forgejo; and Netlify) numbers the page. **Tests:** golden files for a draft with nothing live
and with a live version; a draft made with nothing live and one made beside a live version through a real files host; the
words for every kind of host; escaping; no script or outside address in the page; the bar's link only when the page exists;
contrast of the page's colours in both themes. **Not:** the live "your site is up, last checked" line and the count of notes
that arrive later (they need the page to change after the draft is made: WC-22b's checks and a host that serves a
changing page), the gate's shared word on this page (the page holds only plain facts the client already knows), the Status
tab for the designer (WC-22b), and the operator's machine-readable status. **Done when:** `just check` passes.

### WC-13b1: the backend model, commands and exports · Sonnet (every line outside tests reviewed by the strongest model) · brief (C, 2026-12-03)

`docs/design.md` §18 (decided; implement it as written) and §17 for why. Part of issue #25, on top of the forms branch (#38).
**Model (`crates/model`, `backend.rs`):** `Site.backend` with `collections` (a name and fields of §18.1's kinds: text, long
text, email, url, number, bool, date, date and time, choice, ref, list; `required`) and `flows` (a trigger: a form sent, a
request at a method and path, a schedule, a message; the first node; and nodes, each with an `id`, a `kind` from §18.3's
library, data `inputs` wired `{node, output}` or written as a literal, and its exits by port: `next`, or `then` and `else`,
or `each` and `done`). Left out of the file when empty, so a site without a backend is written as before. A form may name
a flow (`form.flow`); the flow's trigger fields are the form's controls. **Load checks (§18.4):** 64 collections, 128
fields, 256 flows, 512 nodes; names `[a-z][a-z0-9_]{0,31}`; names unique; `next` acyclic except through a `forEach`'s
`each`; every wire's kinds match (a literal is a value of its kind); unknown node, trigger and field kinds are refused with
the version the file says. **Commands (`crates/edit`):** add, rename and remove a collection and a field (a rename reaches
every reference), add and remove a flow, add, remove and wire a node, set `next` and the start; each judged by the same
checks after it is made, so a refused command changes nothing and undo works; the JSON command schema re-blessed.
**Exports (`crates/export`):** `openapi.json` (OpenAPI 3.1) for request and form triggers, `schemas/<collection>.schema.json`
(JSON Schema 2020-12) per collection, `migrations/0001_init.sql` (SQLite), written beside the pages, in every target, only
when the site has a backend. **Not:** the editor (WC-13b2), `serve` (WC-13c), the node and block views (WC-13d), `ALTER`
migrations (they need a record of what was last written), a Problem for an input left unwired. **Tests:** each check shown
refused, each command and its refusals, golden files for one example site (`docs/examples/wc13b1/contact.webcraft`: a
contact form flow, Validate, Store, Notify, Respond); the generated schemas are validated with the mcp tests' validator.
**Done when:** `cargo xtask ci` passes.

**As built.** The file format version stays 1: `backend` and a form's `flow` are optional and left out when empty. Choices
the brief left open: a `Validate` node's inputs accept anything it can check into the field (a form sends text; an email
field takes a text), every other input needs a kind that fits (`assignable`: a text fits a text at least as long, a number a
number whose range holds it, a choice one with more options); a `Ref` is the id of a row, so `Store`'s `id` output fits a
`Ref` of its collection and nothing else; an `If` compares two values of one class, and orders only numbers, days and
moments. A removed field or collection is refused while something uses it (the sentence names what), as a colour is.
While the site is handed over the backend commands are refused as code is: the backend is the designer's.

### WC-23b: moving elements on the canvas · Sonnet (reviewed by the strongest model) · brief (C, 2026-12-03)

`docs/design.md` §16.1 and §17.1 (the feel of an image editor), `docs/editor.md` §3. Moving is reordering in the
flow (§2-§3): no absolute positions, no new styles, and no change to `crates/edit` or the model (`Move` expresses
every move here).
1. **Drag.** Press on the selected element (or on what is inside it, but not inside a drawing, whose boxes are drawn and dragged as WC-07k does) and drag. Where it would land is found from the preview's `Placed`
   boxes and shown: a **drop line** between siblings (horizontal in a column, vertical where siblings sit side by
   side), and an outline round the **container** it would go into (an empty container shows the outline alone).
   The deepest box under the pointer that may hold the element (not too near its edge, which means "beside it") takes
   it; otherwise the box around it, at last the page. Only places the content rules (WC-10) allow are offered. Release
   sends one `Move`: one undo step. **Esc** while dragging cancels (the selection stays). A drag shorter than 8 CSS px
   is a click. A drag of a drawn box stays the drawing's (WC-07k).
2. **Keyboard, the same moves (house rule: nothing is drag-only).** With an element selected on the canvas,
   **Alt+Up/Down** moves it before/after its previous/next sibling, **Alt+Left** out of its container (after the
   container), **Alt+Right** into the previous sibling as its last child, if that may hold it. These are the layer
   tree's moves (one function, `shift_command`). A refused move says why in the status line, a polite live region.
3. The canvas lays out again and keeps the element selected; the layer tree follows.
**Tests:** kittests for every keyboard move and each refusal, a drag simulated with pointer events (into a
container, below a sibling), Esc cancelling, a too-short drag being a click, a drop nothing takes, one undo step;
unit tests for where the line goes. **Not:** sizes and spacing handles (WC-23c), insert by placing (WC-23d).
**Done when:** `just check` passes and the PR says how it was tried in the real window.

### WC-22b: the Status tab · Sonnet (reviewed by the strongest model) · brief (C, 2026-12-03)

`docs/design.md` §16.3 and §17.4; GitHub issue #26. The designer's view of the live site: a **Status** tab in
the Publish area, beside the existing Publish view, that runs WC-22a's `webcraft_check` against the live
address and shows what it found. **The tab:** two tabs (Publish, Status) once a host is connected; with no host
the area is as it was. Left and Right move between the tabs, Enter or Space chooses one. **The address:** the one
the Publish area already knows for the connected host (today a GitHub Pages branch's address, and any address a
host reports later); with none, the tab says in a sentence that nothing is live yet, and Check now stays off.
**Check now** sends a new `Request::Check { address }` to the Publish worker (`Files::publish`, the same
thread and answers as drafts and versions; never the UI thread). While it runs the window keeps drawing, the
status line says "Checking the site…", and the button and the other Publish buttons are off. The report stays on
screen until the next check, and a failed check says why in the status line. **Shown:** one summary line first
("Your site is up. 12 pages, all loaded. 1 broken link."; "3 pages didn't load. 9 of 12 loaded."); a **Pages**
list, one row per page with its status and time; a **Problems** list, one row per broken link, broken image,
page that didn't load, page without a `main` landmark and page without a title; the time it was checked; the
certificate as `webcraft-check` reports it (a plain sentence, "not available" included); and one line saying
which version is live, from the versions list the area already holds ("Version 4 is live, made 2 Dec."; a
sentence pointing at Refresh versions when the list is empty). **Accessibility:** a tab list with tabs that
carry their selected state; each list a list box whose rows are reached by keyboard; names start with their
visible labels; a finished check is said in the status line, which is a live region. **Not:** the web build
(the publish feature is off there, `just check`'s wasm32 check stays green); schedules (a later slice); the
client's status page (WC-22c); anything that tracks visitors; the rating of live pages. **No new crates:**
`webcraft-publish` now depends on `webcraft-check`, both already in the workspace. **Tests:** kittests driving
the tab by keyboard against a local server (copied from `crates/check`'s tests): nothing live, a good site, a
broken link, a page that fails, the Check now button off while a check runs. **Done when:** `just check`
passes.

### WC-22b2: each host knows its public address · Sonnet · brief (C, 2026-12-03)

Follow-up to WC-22b: the Status tab knew a live address only for GitHub Pages. **The model:** `HostRef` gains an optional
`public` (an `https://` or `http://` address, checked by `webcraft_model::public_address_ok` and by `host_ref_ok`: no user
name or password, no spaces, `?` or `#`); a file without it opens unchanged and one with none writes none, so no version
bump. `HostRef::public_address()` is the stored address, else what the settings alone give (a GitHub Pages branch, a
Codeberg pages branch). **Where the provider knows it, Connect fills it in and shows it, read-only unless the person
chooses "Use another address":** GitHub and Forgejo pages from the settings (as before), Netlify from the site record the
deploy API already returns (`ssl_url`, else `url`), n3xu5 from the member site's address n3xu5 reports, Cloudflare as the
Worker's `workers.dev` address (all the token can know; a custom domain is typed). **Where it can't (folder, SFTP, WebDAV,
S3):** Connect has an optional **Public address** field and a sentence saying what it is for. **Status** uses it and the
hidden `set_live_address` hook is gone. **Editing later:** Publish area, **Host details…**, the same field. **No new
crates.** **Tests:** each provider's address source, the validation, an old file, the Status tab checking an address typed
in the host details. **Done when:** `just check` passes.

### WC-13b2: the Backend area, its list and inspector · Sonnet (reviewed by the strongest model) · brief (C, 2026-12-03)

`docs/design.md` §18 (the backend model), §19.1 (this area) and §19.5 (kinds as colours and shapes); GitHub issue #51, on top of
WC-13b1 (the model and its 13 commands). **No block or node view** (WC-13d1, WC-13d2).
1. **A Backend area** (View › Backend: a region like Pages and Layers, in F6 order), hidden in simple mode, present in the web
   build (it edits data and uses no network).
2. **The list:** a tree, Collections › fields and Flows › nodes (in `next` order from the start; the nodes no exit reaches come
   after, marked "not reached"). Keyboard as Layers: arrows move, Enter selects and moves the keyboard to the inspector, F2 renames,
   Delete removes (refused while something uses it, the reason in the status line), Insert adds (a collection, a field, a flow, or a
   node of a chosen kind, asking its name). Each kind shows its §19.5 colour **and** shape, and says its kind in words in the row.
3. **The inspector** for the selection: a collection's name; a field's name, kind (and the kind's settings: longest, smallest,
   largest, whole, options, the collection it refers to, what a list is of) and whether it is required; a flow's trigger (kind and
   its settings) and where it starts; a node's settings, its inputs (each: a value written there, or "from <node>.<output>" chosen
   from the outputs that fit, found with `assignable` and `checkable`) and its exits (`next`, `then` and `else`, `each` and `done`)
   chosen from the flow's nodes. Every change goes through the backend's commands: one undo step each, refusals in the status line.
4. **Commands that were missing, added with tests (the brief said to say so):** `setField` (replace a field's kind and
   `required`), `setTrigger` (replace a flow's trigger) and `setNodeKind` (replace a node's settings with others of the same
   kind; the inputs the new settings no longer have go in the same step). Without them the inspector could not change a field's
   kind, a trigger or a node's settings in one undo step. They are the designer's, like the other backend commands, and the
   command schema is re-blessed.
**Tests:** `crates/ui/tests/backend.rs` builds the contact flow by keyboard (the `messages` collection and its four fields, a form
flow, Validate, Store, Notify, Respond, every input and exit) and checks the site's backend equals the one in
`docs/examples/wc13b1/contact.webcraft`; a refused delete for each reason; rename and undo; Insert's choices and refusals; the
inspector's refusals and its one-step undo; the fitting outputs; the area in simple mode. **Not:** renaming a flow or a node (no
command for it: a name is given when it is added), the block view, the node view, subgraphs. **Done when:** `just check` passes.

### WC-13c: webcraft-cli serve · Sonnet (every line outside tests reviewed by the strongest model) · brief (C, 2026-12-03)

`docs/design.md` §11.4, §16.2, §17.2-§17.3 and §18 (§18.3 the node library, §18.4 "`serve` validates every request against the trigger's fields before any node runs, and nodes see only the values wired to them"); GitHub issue #52. The exports of WC-13b1 (`crates/export/src/backend.rs`) are what `serve` must agree with: the same fields, limits and SQL.
**What:** `webcraft-cli serve <site.webcraft> [--listen 127.0.0.1:8080] [--data <dir>]`, in a new crate `crates/serve` (`webcraft-serve`). **1. Load:** the site opens (the model's checks) and exports in memory (export's refusals); a site that doesn't is refused with the sentence. The pages and stylesheet are served from memory with their content type, `index` (else the first page) for `/`, and the files the pages name (pictures, fonts) read once from the folder the site file is in (a plain file, no link on the way, none outside it). Every answer carries n3xu5's page CSP (as `webcraft-rate` copies it) plus a `frame-src` for each embedded video, `nosniff` and no referrer. The export's schema, OpenAPI and migration are not served. **2. Storage:** a SQLite file `site.db` in `--data` (default `./webcraft-data/`), created by running the export's `migrations/0001_init.sql` through sqlx's migrator; a data folder made for another version of the collections is refused, never altered (`ALTER` migrations need a record of what was last written, a later slice). Nothing is written outside `--data`. **3. Triggers:** a form post (`application/x-www-form-urlencoded`) to a form's action, and a request trigger by method and path (a JSON or form body; the query for get and delete). Every request is read against the trigger's fields **before any node runs**, each field judged by its kind with the model's own `literal_ok` (so the limits are the exported schema's); a refusal is a 400 naming the field and what it should be, never repeating what was sent (a page for a form, JSON for a request trigger); a body over 64 KiB is a 413 (refused from its declared length, and bounded again as it is read), a body that isn't a form or JSON a 415, a wrong method a 405, an unknown path a 404. **4. Nodes:** `Validate` (a failure is a 400 naming the field), `Store` (a new 128-bit id, parameterised SQL), `Get` (a missing row is a 404), `List` (filter by one field, the limit), `Respond` (a page, a redirect, JSON; a flow with none answers 204), `Notify` (a file in `--data/outbox/`, `Subject:`, date, flow and the message; no address, because none is in the site file; one log line; the outbox holds at most 10,000), `If`, `ForEach` (at most 1000 rounds, 16 deep, 10,000 node runs in all), `Value`. A node reads only the inputs wired to it. A flow is one transaction, so a failure leaves nothing stored, and its `Notify` messages are written only after the commit. A node failure is a 500 with a plain page and one log line naming the flow, the node and what failed in a few words. **5. Safety:** nothing from the site file runs; SQL is built once at start from names the model's check passed and every value is a bind; a per-address token bucket on non-read requests (default 60 at once, then one a second; an IPv6 address counts as its /64; in memory); logs carry no request value, no request path and no address; every body, field, list, loop and wait is bounded; no panic. **6.** Ctrl+C (and SIGTERM) stops it cleanly. **Not:** sign-in and roles (tier 3), schedules and messages from other flows (they are logged as not run), real email, TLS, `ALTER` migrations, serving the OpenAPI.
**Dependencies (§11.4, decided):** `axum` 0.8.9, `tower` 0.5.3, `tokio` 1.54.1 and `sqlx` 0.9.1 (SQLite), the versions n3xu5-rs pins so the stack has one of each; all MIT or MIT OR Apache-2.0. craft-libs has no HTTP server (`craft-control` is one window's loopback channel, `craft-http-url` only parses addresses) and no database crate. `form_urlencoded` is the crate axum itself reads forms with, already in the lockfile. Only `webcraft-serve` and the command line (through it) depend on them: not the web build (`just check`'s wasm32 check stays green).
**Tests (`crates/serve/tests/serve.rs`, a real server on a free port, in process):** the contact example: a good post stores a row (read back through SQLite), answers the page the flow says and writes the outbox file; a missing required field and a wrong kind are 400s naming the field and store nothing; an oversized body is a 413 (declared and chunked); an unknown path is a 404; pages and the stylesheet have their content type and policy; the rate limit refuses after its budget and not reads; hostile bodies (huge field, control characters, binary, thousands of fields, broken headers) are refused and the server goes on; a second site covers `Get`, `List`, `ForEach`, `Notify`, `If`, JSON and redirect responses and a flow that stores and then fails leaving nothing; the log holds no value; a data folder keeps its rows and refuses another site. **Done when:** `just check` passes.

### WC-23c: size and spacing handles on the canvas · Sonnet (reviewed by the strongest model) · **done** (#57)

GitHub issue #53. `docs/design.md` §2-§4 (sizes and breakpoints: the output is the designer's choice, no absolute positions), §16.1 and §17.1
(the feel of an image editor), `docs/editor.md` §3, and WC-07l above for what a size means (`Px`, `Max` "fill up to", fill). No change to the model
or `crates/edit`: the commands are the ones Properties sends (`SetWidth`, `SetLayout`, and at a breakpoint `SetOverride`).
1. **Handles, on the selected flow element** (not a drawn box, which has its own handles; not code, not a locked part). A **width handle** on the right
   edge, always shown. **Padding** handles inside each edge, shown while the pointer is over the element or while a handle has the keyboard (the
   hover is the trigger; no modifier key), each a small grip on the padding line with the padded band tinted, so the content is not covered. Padding is
   offered where Properties has it: an element whose layout (at the width viewed) is a row, a column or a grid. **Margin handles are not offered:** the model has
   no margin, so Properties can't hold one. Dragging a width handle on `Px` or `Max` keeps that kind; on natural size or fill it writes `Max` (fill up to), the
   responsive choice.
2. **Dragging** writes what Properties writes, at the breakpoint being viewed ("Changes apply to"): one `SetWidth` or `SetLayout` at all widths, one
   `SetOverride` at a breakpoint (the other override field kept). One command per drag, so one undo step; Escape cancels; nothing is written when the value didn't
   change. The page lays out again as you drag, from a copy of the site, so the boxes around follow. Values snap to whole CSS px, in Properties' range of 0
   to 10,000. The site has no spacing tokens (its tokens are colours), so there is nothing else to snap to. A label by the pointer says the value ("width: max 640 px",
   "padding-left: 24 px").
3. **Keyboard.** With the element selected and the keyboard on the page, **H** goes to the width handle, then to each padding handle clockwise from the top, and
   past the last leaves the handles (Shift+H goes back). Left and Right change the width and the side paddings, Up and Down the top and bottom, in the direction the
   grip moves (the right grip: Right is wider; the left padding: Right is more), by 1 px, or 8 with Shift. **Enter** commits, **Escape** reverts. Going to
   another handle commits what was changed. Every step is said in the status line, a live region. Each handle is a slider node (label, value, minimum, maximum)
   that also takes increment, decrement and set value from assistive technology, each one command.
4. **Never** writes `position`, an absolute offset or a style the designer didn't choose.
**Tests:** kittests for each handle by keyboard (change, commit, revert) at a breakpoint other than the base, undo, and a drag with pointer events for the width and
for one padding side. **Not:** height, margin, gap, and snapping to tokens (the site has none).
**Done when:** `just check` passes and the PR says how it was tried in the real window.

### WC-22d: the operator's status from `webcraft-cli serve` · Sonnet (every line outside tests reviewed by the strongest model) · **done** (#67)

`docs/design.md` §16.3 (the operator's depth); GitHub issue #56. Builds on WC-13c (`crates/serve`).
**What:** `webcraft-cli serve … [--status 127.0.0.1:8081]` opens a **second listener** that answers `GET /.well-known/webcraft-status`
with JSON, and nothing else (every other path a 404, every other method a 405). **Off unless given;** an address that isn't loopback
is refused unless `--status-public` is also given, and then a log line says that anyone who can reach it can read it. The site's own
listener never answers that path (a 404, as any unknown path). No token or password: who can reach the port is the access rule, so
there is no secret to store, print or leak. **The JSON** (`"version": 1`, documented in `docs/status.md` with a JSON Schema beside it,
`docs/status.schema.json`, and checked by a test): `webcraft` (the crate version), `started` (RFC 3339, seconds) and `uptime_s`;
`site`: `pages` and `problems` (the counts by kind of `webcraft_export::check`, worked out once at start, since the site doesn't change
while served); `flows`: per flow id, `runs`, `failures` and `refused` (requests refused before any node ran) since start, and
`last_failure` (RFC 3339, or null); `storage`: `db_bytes` (the SQLite file and its WAL), `rows` per collection (a count, never a
value), `outbox` (files waiting, and the 10,000 limit); `rate`: `limited` (requests refused by the token bucket since start). **Never
in it:** a field's value, a row, a message's text, a path a visitor asked for, an address, a header. The counters are atomics in
`AppState`; a count of rows is one `SELECT COUNT(*)` per collection on a read-only connection, run at most once a second however
often status is asked (the last answer is kept). Every answer has `Cache-Control: no-store`, `nosniff` and no CORS headers.
**Not (later slices):** alerts through ntfy or email (WC-22e: they send data out, so they need their own brief), history, a page
for people (the Status tab reads this JSON in a later slice), metrics formats other than this JSON.
**Tests (`crates/serve/tests/status.rs`, real listeners on free ports):** status is off by default; a non-loopback `--status` without
`--status-public` is refused with its sentence; the JSON matches the schema; counts move after a good post (runs, rows, outbox), a
refused post (refused), a failing flow (failures, last_failure) and a flood (limited); a value sent in a post never appears in the
status body or the log; the site's listener 404s the status path; other paths and methods on the status listener are 404 and 405; a
burst of status requests runs the row count at most once a second. **Done when:** `just check` passes.

### WC-13d1a: the block view, drawn and worked by keyboard · Sonnet (the two commands reviewed by the strongest model) · **done** (#72)

`docs/design.md` §19.1, §19.2, §19.4, §19.5; GitHub issue #54. Builds on the Backend area (WC-13b2, `crates/ui/src/backend_area.rs`,
`backend_inspector.rs`) and the backend commands (WC-13b1, `crates/edit`).
**1. Two commands** (in `crates/edit`, as data like the others, undoable as one step, refused with a sentence and changing nothing):
`InsertNode { flow, node, after: Option<{ node, port }> }`: adds `node` and links it in. With `after`, the new node's `next` exit
takes over where `after.node`'s `port` went, and that port now goes to the new node. Without `after`, it becomes the flow's start,
and its `next` goes to the old start. `LiftNode { flow, node }`: removes a node and closes the gap. Whatever went to it now goes where
its `next` went, and a start at it moves to its `next`. Refused while another node reads data from it, or while it has exits other than
`next` that go somewhere (an `If` or `ForEach` with blocks inside: empty them first). The model's checks (`backend_ok`) judge the result
as for every command. **2. The view.** The Backend area gains a middle column for the flow picked in the list (a flow, or a node of it),
with a toggle button "Blocks" (the only view this slice; "Nodes" comes with WC-13d2). It draws, top to bottom: the **trigger hat**
("When the contact form is sent", "When GET /api/notes is asked"…); then each block in run order from the start (`run_order` already
walks it); `If` and `ForEach` as C-blocks with their `then`/`else` and `each` branches inside; and below a rule, **"Not run"**: the
nodes nothing goes to. Each block shows its kind word and glyph (`node_glyph`) and its **slots**: one per input of its kind. A literal
shows as its text. A wired input shows as a **reporter** chip "Validate › email", with the kind's glyph (`field_glyph`, shape and colour, §19.5). An
empty required slot reads "empty", in words and not by colour alone. **3. Keyboard (§19.4).** The view takes focus with Tab. Up and Down move through
the blocks, into and out of a C-block's branches. Right goes into a block's slots and Left comes back out. **Enter** on a block picks it,
for the list and the inspector alike. **Enter** on a slot lists what fits there: the outputs of nodes that run before it, whose kind is
`assignable`, plus "Clear". Arrows move, Enter wires (`WireInput`), Escape cancels, and the status line says how many fit.
**Insert** (or `/`) opens a search list of the node library grouped as §19.2 (Data, Logic, Respond, Notify). Enter places the chosen kind
after the focused block (`InsertNode`, a fresh id as the list makes), or at the start on the hat. **Delete** on a block lifts it
(`LiftNode`), or says why not. Every change is said in the status line, which is a live region. **4. Screen readers.** A block is a group whose name says
what it is and what it reads ("Store into messages: email from Validate › email, text empty"). A slot is a button named by its input and
what fills it. The hat is a heading. **5. Pointer:** clicking a block or slot focuses it, the same as the keyboard. **No drag in this slice**
(WC-13d1b, a contributor issue). **Not:** the node view, positions, frames, renaming a node (#62).
**Tests:** `crates/edit/tests/backend.rs`: both commands applied, undone and refused, with their sentences. `crates/ui/tests/blocks.rs`
(kittests on `docs/examples/wc13b1/contact.webcraft` and a flow with an `If` and a `ForEach`): the hat and blocks in run order with
their accessible names; walking into and out of a C-block; wiring a slot by keyboard, with only fitting outputs offered; placing a node
after a block and at the start; lifting a block and being refused for one that's read from; undo after each. **Done when:** `just check` passes.

### WC-13d2a: the node view, laid out automatically and worked by keyboard · Sonnet (reviewed by the strongest model) · **done**

`docs/design.md` §19.3, §19.4, §19.5; GitHub issue #55. Builds on the block view (WC-13d1a, `crates/ui/src/blocks.rs`), whose wiring
list, node library list and accessible names it reuses rather than copies (move what both need into a shared module).
**1. The toggle.** The Backend area's middle column gets a second toggle button, "Nodes", beside "Blocks". Ctrl+1 and Ctrl+2 switch
between them. The choice is remembered per flow for the session (the editor's state, not the site file). **2. Drawn.** Each node is a box
with its title (the kind's word and glyph, and its id), **input sockets on the left** and **output sockets on the right** (each
labelled with its name, its kind's shape and colour, §19.5), and a **control strip**: one "in" at the top and one exit per port at the
bottom (`next`, `then`/`else`, `each`/`done`), each labelled with its word. The trigger is a box of its own on the far left, with its fields as outputs.
**Data wires** are curves from an output to an input, coloured by kind, with the kind's shape at the end so colour is never the only signal.
**Control wires** are straight, neutral, and drawn behind. **3. Laid out automatically, every frame, from the graph alone**
(no positions are saved in this slice; WC-13d2b saves them). Columns follow the `next` depth from the start, the trigger is in column 0,
and a node that only feeds data goes one column left of its first user. Rows within a column follow run order, and nodes nothing goes to
sit in a last column under the heading "Not run". The layout is a pure function with tests, so it never jumps between two frames of the
same flow. **4. Pan and zoom:** scroll pans, Ctrl+scroll and Ctrl+= / Ctrl+− zoom (50–200%), F fits the flow, and Space+drag pans. The
keyboard focus scrolls into view on its own. **5. Keyboard (§19.4, the node half).** The view is one Tab stop with an active descendant,
as the block view is. Down and Up move between nodes along `next` and back. Left goes to a data source and Right to a user (when there are
several, the first, with the status line naming the rest). **Tab and Shift+Tab move through the focused node's sockets and exits.**
**Enter on an input socket** opens the same "fill the slot" list the block view has (only what fits, plus Clear). **Enter on an exit**
lists the nodes it may go to, plus Clear (`SetNext`, refused with its sentence when it would loop). Insert or `/` places a node after the
focused one (`InsertNode`). Delete lifts it (`LiftNode`). Enter on a node picks it for the list and inspector. **6. Screen readers:** a
node is a group named as in the block view; a socket is a button whose name says what it is and what it's wired to ("email input, from
Validate › email"); an exit is a button ("then exit, goes to Store"); changes are said in the status line. **7. Pointer:** a click focuses,
as the keyboard does. **No dragging of nodes or wires in this slice** (WC-13d2c, a contributor issue). **Not:** saved positions, frames,
subgraphs.
**Tests (`crates/ui/tests/nodes.rs`, kittests):** the toggle by button and by Ctrl+1/2; the boxes' and sockets' accessible names on the
contact example and on a flow with an `If` and a `ForEach`; the layout function (columns by depth, data sources to the left, "Not run",
the same result twice); walking by `next` and by data; Tab through sockets; wiring an input and setting an exit by keyboard (and a loop
refused with its sentence); placing and lifting; F fits; zoom limits. **Done when:** `just check` passes.

### WC-24a: sign-in and roles in the model · Sonnet (every line outside tests reviewed by the strongest model) · brief (C, 2026-12-09)

`docs/design.md` §20.1 and §20.2 (WC-24a), §18 (the backend model this extends). No server change in this slice.
**1. Data** (`crates/model`; serde, every new field defaulting to empty or `anyone`, so files written before open unchanged and
files without sign-in are written as they were):
- `Backend.auth: Vec<Provider>`. A provider has an `id` (`name_ok`), a `kind` (`n3xu5`, `google`, `github`, or `openId { issuer }`)
  and a `label` (1 to 80 characters, plain text).
- `Backend.roles: Vec<String>`, each `name_ok`.
- `Flow.access: Access` and `Page.access: Access`. `Access` is `anyone` (the default), `signed_in`, or `role { name }`.
- A field kind `person`: a reference to a person by their opaque id, stored as text in SQL.

**2. Checks** (`backend_ok`, plus a page check where pages are judged), each refused with a sentence:
- provider ids are unique, at most 8 providers;
- an `openId` issuer is an `https://` URL with a host and no query, fragment or user info, at most 512 characters;
- `n3xu5`, `google` and `github` take no issuer (n3xu5's is `https://sso.n3xu5.art`, written in one constant);
- role names are unique, at most 32 roles;
- an `access` naming a role names one that exists;
- an `access` other than `anyone` needs at least one provider;
- a flow triggered by a schedule or a message must be `anyone` (nobody is asking);
- a page slug, form action or request path starting with `_webcraft` or `/_webcraft/` is refused (reserved for §20.1's paths).

**3. Trigger fields.** When a flow's `access` isn't `anyone`, `trigger_fields` also gives `person.id` (text), `person.name`
(text, not required) and `person.roles` (a list of text). Validate, If, Store and the rest read them as they read any field.
The block and node views show them as the trigger's outputs with no change, since they read `trigger_fields`.

**4. Commands** (`crates/edit`, as data, one undo step each, refused with the model's sentence, and listed for agents in
`crates/mcp` with the schema re-blessed):
- `AddProvider`, `RemoveProvider` (refused while it is the last provider and some `access` needs one), `SetProvider`;
- `AddRole`, `RemoveRole` (refused while an `access` names it), `RenameRole` (reaches every `access`);
- `SetFlowAccess`, `SetPageAccess`.

All are designer-only under a handover (`roles.rs`), as the other backend commands are.

**5. Export.** The OpenAPI (`crates/export/src/backend.rs`) gets:
- `components.securitySchemes`: one per provider, `openIdConnect` with `openIdConnectUrl` (the issuer plus
  `/.well-known/openid-configuration`) for n3xu5, google and openId; `oauth2` with GitHub's authorization and token URLs for github;
- `security` on each operation whose flow isn't `anyone`, listing every provider;
- for a role, a sentence in the operation's `description`.

A page whose `access` isn't `anyone` is still exported as a static file. Every static target's export report says, in one line per
such page, that only `webcraft-cli serve` keeps it private.

**6. The file's JSON Schema** (`docs/schema/`) gains the new fields; re-bless and read the diff.

**Not:** the server, the editor's controls (WC-24d), `webcraft-cli people`.

**Tests:**
- model: each rule refused with its sentence and its allowed shape beside it; a file with no sign-in round-trips byte for byte;
  `trigger_fields` with and without `access`;
- edit: each command applied, undone and refused (`RenameRole` reaching every `access`), and the data round trip;
- mcp: good and bad calls;
- export: the security schemes and `security` lines in the golden OpenAPI of a new example
  `docs/examples/wc24a/members.webcraft` (a members-only page, a flow for `signed_in`, one for a role `editor`), and the export
  report line.

**Done when:** `just check` passes.

### WC-24b: sign-in in `webcraft-cli serve` · Sonnet (every line outside tests reviewed by the strongest model) · **done**

`docs/design.md` §20.1 (every point there is decided); builds on WC-24a (`crates/model/src/auth.rs`) and WC-13c (`crates/serve`). Removes
WC-24a's refusal to start.

**1. Dependency.** `openidconnect` 4.1 with `default-features = false`, in `webcraft-serve` only. Its HTTP requests go through the
`ureq` 3 the workspace already has, run with `spawn_blocking`, by implementing the crate's HTTP client trait, unless one of its own
features already uses ureq 3. Use no second HTTP client and no OpenSSL. Write the reason in the `Cargo.toml` comment, as the others have.
GitHub is WC-24e: a `github` provider is refused at start, in this slice, with a sentence.

**2. Start.**
- For each provider: read `WEBCRAFT_AUTH_<ID>_CLIENT_ID` and `_SECRET` (`<ID>` uppercased, `-` as `_`). A missing one is refused,
  naming the variable and never its value.
- Fetch the discovery document and the key set once, with a 10 s limit, and refresh the keys when a token names an unknown `kid`
  (at most once a minute).
- `--public-url https://…` is the address providers send people back to. It is required when there are providers, unless `--listen`
  is loopback, where `http://<listen>` is assumed. A non-https public URL is refused unless it is loopback.

**3. Paths** (under `/_webcraft/auth/`):
- `sign-in?next=<path>`: a plain page in the site's stylesheet, with one link per provider and no script.
- `start/<id>?next=`: a new state, nonce and PKCE verifier kept server-side (`_webcraft_pending`, 10 minutes, at most 10,000 rows,
  the oldest dropped), then a redirect to the provider.
- `callback/<id>`:
  - check the state (once only), exchange the code, and verify the ID token's signature, `iss`, `aud`, `exp` and nonce with the crate;
  - upsert the person;
  - make the session, set the cookie, and redirect to `next`.
- `sign-out` (POST): delete the session and clear the cookie.

`next` is only ever a path on this site: it starts with `/` and not `//`, has no scheme and no backslash, else it is `/`. Every
refusal is a plain page saying what happened in words, never echoing what was sent.

**4. Tables** (made by `serve` in `site.db` beside the export's migration, with their own `_webcraft_` names, never in the export):
- `_webcraft_people`: id, issuer, sub, name, roles as JSON, created;
- `_webcraft_sessions`: the SHA-256 of the session id, the person, created, last used;
- `_webcraft_pending`.

Updating `last used` is throttled to once a minute per session.

**5. Cookie and same-origin:** exactly §20.1. The session id comes from `getrandom` 32 bytes, base64url.

**6. Enforcement.**
- A page or form trigger the person may not see redirects to `sign-in?next=` (signed out) or answers a plain 403 page
  (signed in without the role).
- A request trigger answers 401 or 403 JSON.
- `person.*` reaches the flow as trigger fields: the opaque id is base64url of SHA-256 over issuer, NUL, sub.

**7. Logs and status:** no id, sub, name, email, code, token or state in any log line. Status (WC-22d) gains `auth`: per provider,
`sign_ins`, `refused`, and `sessions` (the live count).

**Not:** roles management (WC-24c, so roles in this slice are only those already in the table), the editor (WC-24d), GitHub (WC-24e).

**Tests** (`crates/serve/tests/auth.rs`): a stand-in OpenID provider in process (axum on a free port; discovery, JWKS with an RS256
and an ES256 key, token endpoint), no network. Cover:
- the happy path from page, to sign-in, to provider, to callback, to `next`, with the cookie set, `person.id` reaching a Store, and
  sign-out;
- a wrong state, a reused state, a wrong nonce, a wrong `aud`, an expired token, a bad signature and an unknown `kid` (refetched once),
  each refused;
- `next` of `//evil.test`, `https://evil.test`, `/\evil.test` and `javascript:` all becoming `/`;
- a cross-site POST with a session refused, and the same-origin one passing;
- 401 and 403 JSON;
- a member page without the role giving 403;
- loopback cookie naming, and a non-loopback http public URL refused;
- the missing-variable sentence not leaking the other variable's value;
- the log holding none of the secrets or ids.

**Done when:** `just check` passes.

### WC-24c: roles, and who wrote a row · Sonnet (every line outside tests reviewed by the strongest model) · **done**

`docs/design.md` §20.1 (roles, `--owner`, the `person` field); builds on WC-24b (`crates/serve/src/people.rs`).
**1. `webcraft-cli people <site.webcraft> --data <dir>`**: works on the data folder's `site.db` with no server running. If a server
is running on it, SQLite's busy timeout makes the command wait up to 5 s, and then it says so. Subcommands:
- `list`: one line per person, with the opaque id, the name, the provider id and the roles. It shows never `sub` and never the issuer
  URL. `--json` gives the same as JSON.
- `grant <person-id> <role>` and `revoke <person-id> <role>`: the role must be one of the site's roles and the person must exist. Each
  is refused with a sentence otherwise. Granting a role the person already has, or revoking one they don't have, says so and changes nothing.
- `forget <person-id>`: deletes the person and their sessions. Rows they wrote keep the id, which no longer names anyone. That is
  said in `--help`.

A person id is only ever one that `list` printed. A prefix of 8 or more characters that names exactly one person is accepted.
**2. `serve --owner <provider-id>:<sub>`**: at start, give that person every role of the site. If they haven't signed in yet, keep it
pending in `_webcraft_owner` and apply it at their first sign-in. A `sub` is up to 255 characters. One log line says an owner is set,
naming neither the `sub` nor the id.
**3. Roles are read at each request** from the people table (a session doesn't carry them), so a grant or revoke takes effect on the
next request.
**4. `Store` fills a `person` field** wired from `person.id`, and the model already refuses a literal. `Get` and `List` return a `person`
field as its opaque id.
**5. Status** (WC-22d) gains `people` (a count) and `roles` (people per role, counts only).
**Not:** the editor (WC-24d).
**Tests** (`apps/webcraft-cli/tests/people.rs` and `crates/serve/tests/auth.rs`): list, grant, revoke and forget on a data folder,
each refusal with its sentence, an id prefix, and a prefix naming two people refused. `--owner` before and after a first sign-in. A
grant reaching a role-gated page on the next request. A Store wiring `person.id`. Status counts. No `sub` in any output or log.
**Done when:** `just check` passes.

### WC-24d: sign-in in the editor · Sonnet (reviewed by the strongest model) · **done**

`docs/design.md` §20.1 and §19.1 (the Backend area); builds on WC-24a's commands. Uses no new command, only the eight WC-24a added.
**1. The Backend area's list** gains two groups under Collections and Flows. **Sign-in** lists the providers by label, with
their kind in words. **Roles** lists the roles by name. They take the same keys as the other groups: Enter opens, F2 renames (a role;
a provider's id), Delete removes (refused with the model's sentence while in use), and Insert adds, with a fresh name such as
`provider-2` or `role-2`.
**2. The inspector:**
- **For a provider:** its id, its label, and its kind as a choice of n3xu5, Google, GitHub or "Another OpenID provider". The last shows
  an issuer field, judged with the model's `issuer_ok` while typing and said in words under the field. A note in plain words says the
  client id and secret are set where the site is served, in `WEBCRAFT_AUTH_<ID>_CLIENT_ID` and `_SECRET` with the id written in,
  never in the site file.
- **For a role:** its name, and the pages and flows that name it, as links that pick them.
- **For a flow:** a "Who may ask" choice of Anyone, Signed-in people, or a role by name. While the site has no provider, the choice
  is there but greyed out, with the words "Add a way to sign in first". A schedule or message flow shows "Anyone (nobody is asking)".
**3. Pages:** the Pages area's page settings gain the same "Who may see this page" choice (`SetPageAccess`). A page that isn't for
anyone shows a lock glyph beside its name in the Pages list, with "members only" or "for <role>" in its accessible name. The glyph is
never the only signal.
**4. The `Sign out` element.** A new tag in the model, `SignOut`, a button: the export writes it as a plain
`<form method="post" action="/_webcraft/auth/sign-out"><button>…</button></form>`, so it needs no script. It is allowed where a button
is, and only on a site with a provider; the model's check refuses it otherwise. Its text is the element's text, by default "Sign out".
`serve` already takes that POST. It is in the element palette under Forms, and import reads that exact form back as the element. Pages
exported for other hosts report it like a private page (only `serve` signs people out).
**5. Status words.** Every change is said in the status line ("Added the role editor", "The page Members is now for signed-in
people"), replacing WC-24a's one generic sentence for an agent's sign-in commands.
**Not:** GitHub's sign-in in `serve` (WC-24e). GitHub can be chosen in the editor, and `serve` refuses it at start, as now.
**Tests (kittests by keyboard):**
- a provider and a role are added, renamed and removed, and a removal refused while in use is said in the status line;
- the issuer is judged while typing;
- a flow and a page are set to a role, and the lock's accessible name changes;
- the greyed choice without a provider;
- `SignOut`'s export in HTML and one framework target (goldens), its import round trip, and the model refusing it without a
  provider;
- every new string goes through `tr()`.
**As built.** `crates/ui/src/signin.rs` holds the words (the kinds, who may ask, every status sentence, the environment variable names), so the Backend
area, the page settings and an agent's commands say a change one way. Where the brief left room:
- The Add question's suggested names are `provider`, `provider2`, `role`, `role2`: a name has only a to z, 0 to 9 and `_` (`name_ok`), so `provider-2` can't be one.
- A new provider is n3xu5's, labelled "Sign in with n3xu5". Changing its kind keeps its label. "Another OpenID provider" starts with the issuer
  `https://id.example.org` (an address reserved for examples), which the issuer field replaces.
- No command changes a provider's id, and none was added. F2 on a provider adds it again under the new id and removes the old one: two undo steps, and it
  moves to the end of the list.
- Provider and role names appear in the interface as plain text kinds ("Google", "GitHub"), as factual statements of what a person signs in through (naming rule);
  no logos, no brand colours, and no default label beyond n3xu5's.
- The page's "Who may see this page" is a group of the Properties area, which is where a page's own settings (its code) already are.
- The Pages list's lock is drawn with strokes in the row's text colour; its words ("members only", "for editor") are part of the row's text and accessible name.
- `SignOut` is rated as the `button` catalogue entry (it is one button inside a form the export adds), so no new entry or rating run was needed.
  It can't stand inside a form (it is one), and Insert greys it out on a site with no provider.
- The export report gains `sign_out_pages` (a page and how many buttons), as `private_pages` says what a static export can't keep private.
- Import reads back only the exact form export writes. HTML names no provider, and import adds none (config the person never chose): the import report says the site needs a way to
  sign in before it can be published. `backend_ok` does not judge the button; `sign_out_ok` does, run by export (as `form_flows_ok` is),
  and `Problem::SignOutNoProvider` reports it while editing.

**Done when:** `just check` passes.

### WC-25a: profiles, and the onion profile's output rules · Sonnet (reviewed by the strongest model) · **done**

`docs/design.md` §21.1 (rules 1–4 for the output) and §21.2 (WC-25a). No server change in this slice.
**1. Data.** `Site.profile`: `none` (the default, left out of the file) or `onion`. The rules live in a new `crates/model/src/profile.rs` as
data: each rule has an id (`noScript`, `noOtherOrigin`, `noClearnetSignIn`), a sentence saying what it allows, and a check. A site
without a profile is written exactly as before.
**2. Checks** (`webcraft_export::check`, one Problem per thing that breaks a rule, `Problem::Profile { rule, page, path, what }`):
- **`noScript`:** an HTML island holding `<script` (case-insensitive) or an `on…=` attribute; page code in any syntax; a catalogue part
  that writes a script; a video element; a review layer in the published output.
- **`noOtherOrigin`:** an image, font or stylesheet source that isn't a file of the site; a form action with a scheme or `//`.
- **`noClearnetSignIn`:** any provider (none are local yet).

Under the profile, export (and so `serve`) refuses a site with any of these, naming the first. While editing they are Problems. A site
without a profile reports none of them. **Links to other origins** aren't a Problem. The check gives them as a site-level list, so the
editor can show them (`Site::outside_links()`).
**3. The light/dark switch without script.** Under the onion profile, export writes the dark colours under
`@media (prefers-color-scheme: dark)` only, with no switch button, no `mode.js` and no `data-theme` rules. Whether the site has dark
mode is unchanged. Goldens for the HTML target with and without the profile.
**4. The CSP.** Export writes the onion CSP of §21.1 into each page's `<meta http-equiv="Content-Security-Policy">` under the profile,
and `PAGE_CSP` is otherwise unchanged. `serve` sends the same header under the profile; that is the only `serve` change.
**5. The editor.** The Site settings dialog gets "Profile: None / Onion (Tor, no script)", with the rules listed in words under the
choice. The Problems list shows the profile's problems with their rule in words. An outside-links list goes in the same dialog. It uses
one new command, `SetProfile`, as data, designer-only under a handover, open to agents, and in the schema.
**Not:** `serve --onion`, the canary, local accounts.
**Tests:**
- model: the round trip, and a file without a profile writing byte for byte as before;
- check: each rule with its failing shape and its allowed shape beside it, and nothing reported without the profile;
- export: refused under the profile, and the goldens for the switch without script and the CSP meta;
- edit and mcp: `SetProfile`;
- ui: a kittest by keyboard for the choice, its words, and the Problems.

**Built (choices the brief left):**
- The rules, `Finding`, `Site::outside_links()` and `ONION_CSP` are in `crates/model/src/profile.rs`; `check` only turns a `Finding` into a
  `Problem::Profile`, and export's `ExportError::Profile` carries the first one. The rule's checks walk the model with a stack.
- An HTML island is read as tag soup: a `<script`, an `on…` attribute or a `javascript:` address breaks `noScript`; a `src`, `poster`,
  `srcset`, `data` or `action` (and a `link`'s `href`) with a scheme or `//` breaks `noOtherOrigin`. An `a` link to another site is allowed.
  An island in any other syntax breaks `noScript` too: nothing here can say what a build makes of it.
- The light/dark switch element is not written under the profile and is not a problem; the `meta` policy is the first line of the `head`'s
  extra markup, after the stylesheet link (`frame-ancestors` is ignored in a `meta`; the header `serve` sends carries it).
- A review draft of an onion site is refused as `noScript` (its feedback layer is script).
- `SetProfile` is refused while the site is handed over, as `SetTheme` is.

**Done when:** `just check` passes.

### WC-25b: `webcraft-cli serve --onion` · Sonnet (every line outside tests reviewed by the strongest model) · **done** (brief C, 2026-12-10; review by the strongest model waits)

`docs/design.md` §21.1 (`serve --onion`); builds on WC-25a (`Site.profile`) and WC-13c, WC-22d and WC-24b (`crates/serve`).
**1. The flag.** `--onion` is refused unless the site's profile is `onion`, and an `onion` site is refused without `--onion`, so the
two always go together. Under it, `--listen` must be loopback, `--status` must be loopback (`--status-public` is refused), and
`--public-url` is refused. The site has no sign-in yet: WC-25a's `noClearnetSignIn` already refuses any provider.
**2. The PROXY protocol header.** Tor writes PROXY protocol **version 1**, one text line, with
`HiddenServiceExportCircuitID haproxy` (Tor's spec, `spec.torproject.org/haproxy-proxy.html`). For example:
`PROXY TCP6 fc00:dead:beef:4dad::0:2a ::1 65535 80\r\n`. Each connection must start with it, or it is closed with nothing sent.
Parse it by hand in `crates/serve/src/proxy.rs`, with no new dependency:
- exactly `PROXY TCP6 `, a source address that parses as IPv6 and lies in `fc00:dead:beef:4dad::/64`, a destination address, two
  ports, then `\r\n`;
- at most 107 bytes (the v1 maximum), with a 5 s limit on reading it;
- anything else is refused: v2's binary signature, `TCP4`, `UNKNOWN`, a source outside that prefix, or a missing CRLF.

The circuit id is the source address's last 32 bits. Link Tor's spec in a comment. After the line, serving is axum as now, through a
listener that reads the line first (a serve loop with `hyper-util` and `tower`, which are already in the lockfile).
**3. Rate limiting per circuit.** The token bucket's key is the circuit id, kept only in the in-memory bucket map and only while the
bucket isn't full, so an idle circuit's key drops at once. No address is kept anywhere. Status's `rate.limited` count is unchanged.
**4. Headers.** No `Server` header. The onion CSP header (WC-25a) stays. Add `Referrer-Policy: no-referrer`, `X-Frame-Options: DENY`
and `Cross-Origin-Opener-Policy: same-origin`, and no other new headers.
**5. `--print-torrc <dir>`** prints the lines to add to `torrc` and starts nothing: `HiddenServiceDir <dir>`,
`HiddenServicePort 80 <listen>`, `HiddenServiceExportCircuitID haproxy`, `HiddenServicePoWDefensesEnabled 1` and
`HiddenServiceMaxStreams 64`. Each line has a comment above it saying what it does, and the output says which Tor version proof-of-work
needs (0.4.8).
**6. Logs:** never a circuit id.
**Not:** the canary and mirrors (WC-25c), local accounts (WC-25d).
**Tests** (`crates/serve/tests/onion.rs`, real listeners; a test writes the PROXY header itself):
- a good header passes and serves a page with the headers above;
- no header, a v2 binary header, `TCP4`, `UNKNOWN`, a source outside Tor's prefix, a line over 107 bytes, a missing CRLF and a slow
  header (over 5 s, with a short test timeout seam) are each closed with nothing sent;
- two circuits have separate buckets, and one circuit's flood doesn't limit another;
- the flag rules each refused with a sentence;
- the `--print-torrc` output (golden);
- no circuit id in the log;
- the header parser's unit tests, including truncated and garbage input fuzzed for 10,000 cases with the crate's existing test RNG,
  never panicking.

**Done when:** `just check` passes.

### WC-25c: a signed canary and mirrors list · Sonnet (every line outside tests reviewed by the strongest model) · **done** (brief C, 2026-12-10; review by the strongest model waits)

`docs/design.md` §21.1 (canary and mirrors); builds on WC-25b. This slice serves the files and reports their age and whether they verify.
WebCraft never holds a secret key.
**1. Files** in the data folder (`--data`):
- `canary.txt.asc` and `mirrors.txt.asc`: cleartext-signed (RFC 9580 §7), written and signed by the operator;
- `operator.pub.asc`: the operator's public key. Its fingerprint is printed at start and in status: public, and useful for readers to
  compare.

All three are optional. Read them at start and again when their modification time changes, checked at most once a minute.
**2. Served** at `/canary.txt` and `/mirrors.txt`, byte for byte as the operator wrote the `.asc` file, `text/plain; charset=utf-8`,
`no-store`. They are served on any site, onion or not. A missing file is a 404, like any path the site doesn't have. The two paths are
reserved: the model's `/_webcraft/` reservation gains `canary.txt` and `mirrors.txt` as page slugs, so a page can't take them.
**3. Verified** with craft-libs' OpenPGP crate (`storytold/craft-libs` `crates/openpgp`, its cleartext reading and `verify`), the same
git revision as the other craft-libs crates in `Cargo.toml`. Nothing else may verify signatures (one way per job). Note the reason in
the `Cargo.toml` comment.
- Each file is `verified` only when the signature verifies against `operator.pub.asc` and the key is valid at the signature's time.
- Its `signed` time is the signature's creation time, and only when verified.
- A file that doesn't verify is still served as written (the reader checks it themselves), and status says `"verified": false` with
  a reason in a few words.

**4. Status** (WC-22d) gains `canary`:
- `operator_key`: the fingerprint, or null;
- `canary` and `mirrors`: each `{ "present", "verified", "signed", "age_days", "stale" }`.

`stale` is true past `Site.canary_days`, a new field in the model (default 14, left out of the file at the default, 1 to 365, with a
check). Update `docs/status.md` and the schema. When the canary goes stale, log one line, once per day: "the canary is N days old".
**5. Editor:** Site settings gets "Canary is stale after N days" (a number field, `SetCanaryDays` as data, in the schema), shown under
the onion profile and also without it.
**Not:** writing or signing the files (the operator does that with their own tools), alerts (#68).
**Tests:**
- a key and signature made in the test with the same OpenPGP crate (its `CleartextSignedMessage::sign`);
- served byte for byte;
- verified, unverified with a wrong key, a tampered body, and no key file;
- the age and `stale` against a test clock seam;
- a changed file picked up;
- the reserved slugs refused;
- the model's `canary_days` check;
- the edit command;
- a UI kittest for the field.

**Built (choices the brief left):**
- `crates/serve/src/canary.rs` holds the files, the key and the verdicts; `Options::clock` (hidden, for tests) is the one clock, and it paces
  the once-a-minute look as well as dating the age. Requests and status look again when a minute has passed; a task also looks once a minute
  so a stale canary is logged though no one asks. A file is read again when its modification time or size changes; a new key judges both
  files again.
- Verification is `craft_openpgp::verify` on the file with a one-line plain-text header in front (the crate checks messages), the operator's
  one key as its whole key ring, and no hand-written check. A file is `verified` only when the crate says valid and the block is all the text
  (`coverage.whole`); the reader's "marked Verified for this address" step has no meaning for the operator's own key, so it is passed as true.
  `operator.pub.asc` must hold exactly one key; none, junk or two gives a null `operator_key` and files that are not verified.
- A file over 64 KiB or that is a link is not served (a 404) and one log line says so. `operator_key` and a file's `reason` are in the schema
  (`reason` is a few words, or null); `stale` is false for a file that isn't verified, since its age isn't known, and is "signed more than
  `canaryDays` ago" to the second. A canary dated more than 10 minutes in the future is not verified (WC-36e; before that it had age 0).
- `Site.canary_days` is a `u16` in the model (`crates/model/src/canary.rs`, checked by `file` and by every command); `SetCanaryDays` is
  open to agents and the designer's alone while handed over, like `SetProfile`. `canary.txt` and `mirrors.txt`, with or without a slash, are
  refused as a page slug, a form action and a request path, not only as slugs.
- The tests make keys and signatures with rPGP itself (`pgp` and `rand` 0.8 as dev-dependencies of `serve`, at the versions craft-openpgp
  pins and already in the tree), since craft-openpgp re-exports nothing to sign with. The signature's date is the real time, so the clock seam
  moves the server's clock instead.

**Done when:** `just check` passes.

### WC-25d: local accounts · Sonnet for the editor and plumbing (server core by the strongest model, commit 4d806df, review waits) · **done** (brief C, 2026-12-10)

`docs/design.md` §21.3; builds on WC-24 (sign-in) and WC-25a (the onion profile's `noClearnetSignIn`). An onion site can't send readers to
another origin to sign in, so it keeps its own accounts: a name and a password, no email.

- **Model:** `ProviderKind::Local { sign_up: SignUp }`, `SignUp { Closed (default), Invite, Open }`, issuer `webcraft:local`; at most one
  local provider per site; the onion profile allows it.
- **Serve** (`crates/serve/src/local.rs`): plain forms with no script under `/_webcraft/auth/local/`: `sign-up`, `sign-in`, `recover`
  and `password`. Each POST is same-origin and carries a token that must equal the short-lived sign-in cookie. Argon2id at OWASP's
  parameters, at most four hashes at once; an unknown name costs one hash and gets the same sentence as a wrong password; after five
  failures for a name each try waits 1 s doubling to 15 minutes, in memory only; no account is ever locked.
- **Recovery:** a 120-bit Crockford code (24 characters in six groups of four, 29 with the dashes) shown once and kept as its **SHA-256**.
  Using it sets a new password, ends every session and shows a new code. Changing the password ends every other session.
- **Codes from the operator:** `webcraft-cli people <site> --data DIR add <name>` prints a one-use code, good 7 days, for that one name
  (the only way in on a `closed` site); `people ... invite` prints a one-use code for any name (a site whose sign-up is `invite`) and is
  refused, with its sentence, on a closed or open site.
- **Editor** (`crates/ui/src/signin.rs`, `backend_inspector.rs`): the provider's Kind choice gains "Accounts on this site (name and
  password)". For it, "Who may make an account" has three choices with a sentence for each (only people I give a code to; anyone with an
  invite code; anyone), a note that `people add` and `people invite` make the codes, and one that with no email a lost password and
  recovery code can't be recovered. While another provider is already local, the entry is left out of the Kind list and the choice is
  shown greyed out with the reason. A local provider shows no client id or secret variables. Every string goes through `tr`.
- **Agents:** `local` with `signUp` in the `providerKind` schema (`docs/schema/webcraft-command.schema.json`,
  `webcraft-file.schema.json`). None of the local pages is reachable through agent tools.
- **Export:** the OpenAPI scheme of a local provider is `apiKey` in the cookie `__Host-webcraft-session`.

**Tests:** `crates/serve/tests/local.rs`; `crates/ui/tests/signin.rs` (the kind and the sign-up setting by keyboard, the greyed-out second
provider); `crates/export/tests/auth.rs` (the cookie scheme); `apps/webcraft-cli/tests/people.rs` (the real binary prints a 29-character code;
`invite` refused on a closed site; no local provider says to add one).

**Done when:** `just check` passes.

### WC-26a: services and messages in the model · Sonnet (every line outside tests reviewed by the strongest model, review waits) · **done** (brief C, 2026-12-10)

`docs/design.md` §22.1 and §22.2 (WC-26a), §18 (the backend model this extends). There is no `serve` change in this slice beyond what a
new node kind needs to compile. `serve` refuses a site with a `Send` at start, with the sentence "this site sends messages between
services; webcraft-cli serve runs them from WC-26b", as WC-24a's refusal did.
**1. Data** (`crates/model`). Every new field is left out of the file when it is empty, so a file without services is written byte for
byte as before.
- **`Backend.services: Vec<Service>`.** A `Service` is `{ id, collections: Vec<String>, flows: Vec<String> }`. `id` is a name, as
  flows have.
- **`Backend.front: Option<String>`:** the service that serves pages when more than one owns no collections.
- **`NodeKind::Send { message }`.** Its inputs are the receiving trigger's fields. It has no outputs. Its exits are `next`.
- **`Backend::service_of_flow(id)` and `service_of_collection(name)`.** They give `"site"` when `services` is empty.
**2. Checks** (`backend_ok`), each refused with a sentence:
- service ids are unique and `name_ok`, with at most 32 services;
- when `services` isn't empty, every collection and every flow is in exactly one service, and none is named that doesn't exist;
- a `Store`, `Get` or `List` uses only a collection of its own flow's service. The sentence names both services and says to ask by message;
- a `Send`'s `message` is `name_ok`;
- a message name is taken by at most one flow (this rule already exists; keep it);
- `front`, when set, names a service;
- a `Send`'s wired inputs fit the receiving flow's trigger fields, judged as any node's inputs are (`assignable`).

**A `Send` whose message no flow takes** isn't a refusal: it is a Problem (`Problem::MessageNotTaken { flow, node, message }`), and
export refuses it with the #61 pattern (`messages_ok(site)`, run by export).
**3. Export** (`crates/export/src/backend.rs`):
- **`asyncapi.yaml`, AsyncAPI 3.0,** when the site has any message trigger or `Send`:
  - `info` from the site's name;
  - a channel and an operation per message: `send` from each service with a `Send` for it, and `receive` on the receiving flow's
    service;
  - the payload as the JSON Schema of the receiving trigger's fields, the same schema the OpenAPI writes;
  - written as YAML with the export's existing writer if it has one, otherwise as JSON named `asyncapi.json`.
- **Per service, when `services` isn't empty:** one OpenAPI file with that service's request triggers, and one migration with that
  service's collections, in `services/<id>/`. The whole-site files stay as they are. With no services, nothing new is written.
- Goldens for a new example, `docs/examples/wc26a/shop.webcraft`, with three services:
  - `web`: pages and a form flow that `Send`s `order.placed`;
  - `orders`: it takes `order.placed`, `Store`s it, and `Send`s `order.stored`;
  - `mail`: it takes `order.stored` and `Notify`s.
**4. Commands** (`crates/edit`, as data, one undo step each, open to agents through the schema, designer-only under a handover):
- `AddService`, `RemoveService` (refused while it owns anything), `RenameService` (reaches `front`);
- `MoveToService { flow | collection, service }` (refused when it would break the data rule; the sentence names the node);
- `SetFront`.

Adding the first service puts everything into it, so a site never sits half-split.
**5. Editor:** none beyond compiling with the new kind. The UI's node and kind lists get `Send` with a word and a glyph, and the block
and node views show it like other nodes. The full editor is WC-26e.
**Tests:**
- model: each rule refused with its sentence beside the allowed shape; a file without services written byte for byte; the `Send`
  wiring check;
- export: the AsyncAPI and per-service goldens for the shop example; the Problem and the refusal for an untaken message;
- edit and mcp: each command applied, undone and refused;
- serve: the start refusal.

**Done when:** `just check` passes.

**As built (choices where the brief left room):**
- Message names are `name_ok` names (`order_placed`, no dots), so the example's messages are `order_placed` and `order_stored`; the CloudEvents
  `type` of WC-26c will be `webcraft.message.order_placed`.
- **`asyncapi.json`, not YAML:** the workspace has no YAML writer and takes no new dependency. Channel and operation keys: one channel
  per message name; operations `<service>_sends_<message>` and `<service>_takes_<message>`.
- A `Send` with no taking flow has no inputs to wire, so wiring it is refused ("has no input"); with nothing wired it is the `MessageNotTaken`
  Problem and export's refusal (`messages_ok`).
- With services present, `AddCollection` and `AddFlow` put the new one in the `front` service, or the first; remove and rename keep the lists
  in step. `MoveToService` takes a flow, a collection, or both (both together is how a flow goes with the collection it uses, since either
  alone breaks the data rule). `RemoveService` clears a `front` that named it.
- A per-service migration writes a `Ref` to another service's collection as a plain id (no `REFERENCES`: the table isn't in that database).
  The whole-site migration is as it was. A service with no request triggers still gets an `openapi.json` with empty `paths`.
- The model does not refuse a `Ref` field that points into another service's collection; only `Store`, `Get` and `List` are judged.
- **File version (decided by C):** a site with services is written as version 2 and every other file stays version 1, byte for byte; the
  newest version read is 2. `file_version(site)` in `crates/model/src/file.rs` is the one place that decides, so another feature (the open
  stylesheet-island PR) can add its condition there. An older build refuses a split site as `TooNew` instead of flattening it.

### WC-26b: messages between services, in one process · Sonnet (every line outside tests reviewed by the strongest model, review waits) · **done** (brief C, 2026-12-10)

`docs/design.md` §22.1 (the outbox, the inbox, delivery) and §22.2 (WC-26b); builds on WC-26a and `crates/serve`. Removes WC-26a's
refusal to start a site with a `Send`. Services on separate machines are WC-26c: this slice runs them all in one `serve`.
**1. One database per service.** With services, the data folder holds `services/<id>/site.db` for each service, made from that
service's own migration (WC-26a's per-service export, in memory). The site-wide database isn't made. Without services, nothing
changes: `site.db` as today. A flow's transaction is its own service's database. The people and session tables (sign-in) live in the
`front` service's database (or the page-serving service's), the one that answers sign-in.
**2. The outbox.**
- A `Send` node writes one row into its service's `_webcraft_outbox_events`, in the flow's own transaction:
  - `id` is 128 random bits, base64url;
  - `message`, and `data` (the wired fields as JSON);
  - `created`, `attempts`, `next_try`, `dead_reason`.
- A flow that fails sends nothing.
- When the transaction commits, the dispatcher is woken through an in-memory channel. A poll every 5 s catches anything missed, and
  anything left from before a restart.
- At most 10,000 rows waiting per service. Past that, a `Send` fails the flow with "the outbox of service X is full". It never drops.
**3. The dispatcher** (one task per sending service). For each row whose `next_try` has come, oldest first:
- **Find the receiving flow** by message name, in its service. With none (the site changed), mark the row dead: "no flow takes it".
- **Judge `data` against the trigger's fields** with the same `literal_ok` reading a request gets. A row that fails is dead, with the
  field named. It is never retried, because it can't get better.
- **Run the flow** in the receiving service's database, in one transaction that also inserts `id` into its `_webcraft_inbox`
  (`INSERT … ON CONFLICT DO NOTHING`). When the id was already there, roll back: the message ran before, so it is marked delivered.
- **On success,** delete the outbox row. If that delete fails after the receiving side committed, the next try finds the id in the
  inbox and only deletes. That is the exactly-once effect.
- **On a node fault or a busy database,** `attempts`+1 and `next_try` = now + 1 s × 2^attempts, capped at 5 minutes. After 7 days
  from `created` the row is dead, with the last fault in a few words.
- **Messages are not ordered** across tries. The docs say so.

A flow run by a message has no person (`access` is `anyone`, WC-24a). Its `Respond` is ignored, and its `Notify` writes after its
commit, as now. A message sent by a message-run flow goes through the same outbox.
**4. Bounds:** at most 16 flows run from messages at once per service. A message chain loops only as fast as the dispatcher, because
every hop is a row and a new try. A row's `data` is capped at 64 KiB, the same as a request body.
**5. Status** (WC-22d) gains `services`, one entry per service (and one, `site`, without services):
- the outbox's `waiting`, `oldest_age_s` and `dead`;
- the inbox's `count`.

Update `docs/status.md` and the schema. **Dead rows** stay in the table for the operator. `webcraft-cli people` isn't the place for
them: add `webcraft-cli messages <site> --data <dir> list | retry <id> | drop <id>`, which works on the data folder like `people`.
`list` shows id, service, message, attempts and the reason. It never shows `data`, which may hold what a visitor sent.
**6. Logs:** one line per dead row, with the service, the message name and the reason, never `data`. No line per delivery.
**Not:** HTTP between services, `--service`, `--peer`, signing (all WC-26c), containers (WC-26d), the editor (WC-26e).
**Tests** (`crates/serve/tests/messages.rs`, the shop example from WC-26a). A test clock seam and a fault seam are allowed, hidden as
other seams are.
- a form post on `web` leads to a stored row in `orders` and a notify file from `mail`;
- each service's data is in its own database;
- a flow that fails after a `Send` sends nothing;
- a delivery that crashes after the receiver commits but before the outbox delete runs the flow once;
- the same id delivered twice runs once;
- bad `data` is dead at once;
- a faulting receiver is retried with backoff, then dead after 7 days on the test clock;
- a full outbox fails the flow;
- the status fields, and the `messages` command's list, retry and drop;
- no `data` in the log or the list;
- a site without services is unchanged (the existing serve tests pass untouched).

**Done when:** `just check` passes.

**As built (choices where the brief left room):**
- **Code:** `crates/serve/src/messages.rs` (outbox, inbox, dispatcher, status counts), `Send` in `flow.rs`, one database per service in
  `lib.rs`/`store.rs`, the operator's commands in `admin.rs` and `webcraft-cli messages` (`apps/webcraft-cli`). Tests: `crates/serve/tests/messages.rs`,
  `apps/webcraft-cli/tests/messages.rs`, and a services entry check in `tests/status.rs`.
- **Tables:** `_webcraft_outbox_events (id, message, data, created, attempts, next_try, dead_reason)` and `_webcraft_inbox (id, received)`, made
  with `CREATE TABLE IF NOT EXISTS` (as sign-in's are) in every service's database when the site has services, or has a `Send` or a message
  trigger. A site with no services and no messages is as it was. Inbox rows older than 14 days (twice the 7-day give-up) are dropped, at most
  hourly, so the inbox doesn't grow without end.
- **Which service is the front:** `front` when set, else the one service that owns no collections, else the first. Its `site.db` holds the
  people and sessions; `webcraft-cli people` finds it from the site file (`admin::people_dir`).
- **The 10,000 limit counts rows waiting** (`dead_reason IS NULL`), as the brief says. Dead rows stay and are not counted: the operator clears
  them. A `Send` past the limit fails its flow with `Stop::OutboxFull`, an HTTP 503 with `Retry-After`, and the log line "the outbox of service X
  is full"; from a message-run flow it is a fault that is retried.
- **Backoff:** a fault waits `min(2^attempts, 300)` seconds, using the attempts so far, so the first retry is after 1 s. A flow's `Validate`
  that refuses a message is dead at once ("the flow refused it: ..."): it can't get better. A `Get` for a row that isn't there is a fault and
  retried. Both are choices; the brief named only bad data.
- **Delivery:** the dispatcher takes up to 100 due rows a round, oldest first, and runs them side by side, at most 16 flows per receiving
  service (a semaphore). A round that was full and removed something starts again at once; otherwise it waits for a wake or the 5 s poll. A
  dispatcher runs for every service that has an outbox, not only those that have a `Send`, so rows left over from an earlier version of the
  site are still taken.
- **Seams** (hidden, `webcraft_serve::MessageSeams` on `Options`): the poll interval, a count of deliveries to stop after the receiver's commit
  and before the outbox delete, and a count of deliveries to fail with a node fault. The existing `Options.clock` is the test clock for
  `created`, `next_try` and the ages.
- **Dead reasons and logs** never hold `data`: a field's name and what it should be, a fixed phrase, or a node id. One log line per dead row:
  `service web: the message order_placed is dead: email must be an email address`.
- **`webcraft-cli messages`:** `list [--json]` lists dead rows only (waiting ones are in the status), across every service, oldest first;
  `retry <id>` sets attempts to 0 and `created` and `next_try` to now (a fresh 7 days); `drop <id>` deletes. Both take a whole id or 8 or more
  characters that start exactly one dead row, and refuse a row that isn't dead. They never select `data`.
- **Status:** `services` is a required property of the version-1 shape (no version bump: it only adds). `oldest_age_s` is 0 when nothing
  waits. `db_bytes` is the sum of every service's file. The `Notify` outbox in `storage.outbox` (now `storage.mail`) is unchanged.
- **WC-26a's refusal test** in `tests/services.rs` (the shop is refused) is replaced by one saying the shop now starts, since the refusal is
  what this slice removes. Every other serve test is unchanged.

### WC-26c: services apart, over CloudEvents · Sonnet (the signing and the receiving reviewed line by line by the strongest model) · **done** (brief C, 2026-12-10; the line-by-line review of `crates/serve/src/peers.rs` by the strongest model waits)

`docs/design.md` §22.1 (the wire, running); builds on WC-26b. Each service can run in its own `serve`, on its own machine. The
in-process delivery of WC-26b stays for services in the same process.
**1. Running one service.**
- **`serve --service <id>`** runs that service alone: its request triggers, its message triggers, its database
  (`services/<id>/site.db` in `--data`), its outbox and its dispatcher. Pages and files are served only when it is the front service.
- **`--peer <id>=<url>`,** repeated, gives each other service's base URL. It is `https://`, or `http://` on loopback, or `http://…onion`
  under the onion profile (§22.1 Profiles). Any other address is refused at start. A message whose receiver isn't this service and has
  no peer is refused at start, naming the service ("orders has no --peer").
- **`WEBCRAFT_CLUSTER_KEY`** must be set with `--service`: at least 32 bytes after base64 decoding, read from the environment, never
  printed. When it is missing or short, start is refused, naming the variable. `serve` without `--service` needs no key and no peers,
  as now.
**2. Sending.** The dispatcher of WC-26b, for a receiver in another process, POSTs the message to `<peer>/_webcraft/events` as a
CloudEvent in structured mode (`Content-Type: application/cloudevents+json`):
- `specversion` `1.0`, `id` the outbox id, `source` `/services/<sender>`, `type` `webcraft.message.<name>`;
- `time` (RFC 3339), `datacontenttype` `application/json`, and `data` the fields.

Headers: `X-WebCraft-Timestamp` (unix seconds) and `X-WebCraft-Signature` (`v1=` then the hex of HMAC-SHA256 over
`timestamp + "." + body`, keyed with the cluster key). It uses the workspace's ureq 3 in `spawn_blocking`, as WC-24b does: no
redirects, a 10 s limit, at most 1 MiB read back.
- A 2xx is delivered.
- A 409 with `{"seen": true}` is delivered (the receiver ran it before).
- A 4xx other than 408, 409 or 429 is dead at once, with the status in the reason.
- Anything else, or no answer, is retried with WC-26b's backoff.
**3. Receiving:** `POST /_webcraft/events`, checked in this order, each refusal said in a few words and never echoing the body:
- the body is at most 64 KiB, and `Content-Type` is CloudEvents JSON;
- the timestamp is within 300 s of now (the clock seam applies);
- the signature verifies with `hmac`'s constant-time `verify_slice`;
- the JSON is a CloudEvent 1.0 with every required attribute, `type` starts `webcraft.message.`, and the message is one this service
  takes;
- then exactly WC-26b's delivery: `data` judged against the trigger's fields, and the flow run in one transaction with the inbox insert.

The answers:
- **202:** run.
- **409 `{"seen": true}`:** the id was in the inbox.
- **400:** the CloudEvent or its data is bad, with the reason in a few words.
- **401:** the signature or the timestamp is bad. One answer for both, so neither is told apart.
- **404:** a message this service doesn't take.
- **503:** busy, and the sender retries.

The receiving flow's `Respond` is ignored, as in WC-26b. The path is only on a service with message triggers. The per-address (or
per-circuit) rate limit doesn't apply to signed events, but a bad signature counts against it.
**4. The HMAC crate:** `hmac` 0.12 (already in the lockfile, same RustCrypto family as `sha2`), in `webcraft-serve` only, with the reason
in the `Cargo.toml` comment.
**5. Status:** each service's entry gains `peers`, one per peer: `last_delivered` (RFC 3339 or null), `failures` (since start) and
`last_failure_reason` (a few words). The receiver gains `refused` counts by kind: `signature`, `timestamp`, `format`, `unknown`.
Update `docs/status.md` and the schema.
**6. Logs:** never the key, a signature, a body or `data`. One line per dead row as now, and one per peer that starts failing or
recovers (not one per try).
**Not:** mutual TLS (later, as another way to a standard), containers (WC-26d), the editor (WC-26e).
**Tests** (`crates/serve/tests/peers.rs`): the shop example as three `serve --service` instances on free loopback ports with a test key.
- A form on `web` reaches `orders`, then `mail`, across processes (in-process tasks with separate `Running`s).
- These are refused with nothing run: a wrong key (401), a timestamp 301 s off (401, the same answer), a body over 64 KiB, a broken
  CloudEvent (400), and an unknown message (404).
- A replayed event gets 409 `seen`.
- A peer down then up is retried, then delivered; a 4xx is dead at once.
- The start refusals: no key, a short key, a missing peer, and a non-https non-loopback peer.
- The status fields.
- Neither the key nor `data` appears in the log.
- HMAC: a unit test against a fixed known vector.

**Done when:** `just check` passes.

**As built (choices where the brief left room):**
- **Code:** `crates/serve/src/peers.rs` (key, peers, signing, sending, receiving, the HMAC unit tests), `messages::run_message` (the one place a
  message's flow is run, for both an in-process message and an incoming event), `--service` and `--peer` in `lib.rs`, `app.rs`, `status.rs` and
  `apps/webcraft-cli`. Tests: `crates/serve/tests/peers.rs`. `hmac` 0.12 is a workspace dependency (comment in the root `Cargo.toml`) and a direct one of
  `webcraft-serve`; the lockfile already had it.
- **`--service` on a site with sign-in providers** runs only the front service (people and sessions are in its database): any other is refused at
  start naming the front. A site with no services has one, `site`.
- **A peer is needed for each service this one sends to,** not for every other service: a pure receiver (`mail`) needs none. A peer that nothing here
  sends to is allowed and shows in the status. `--peer` with no `--service`, a peer that isn't a service of the site, one that names this service, and
  one given twice are refused at start. An address can't hold a name, password, query or fragment, and the refusal never repeats it. Under the
  onion profile only loopback `http://` peers are allowed. An `.onion` peer is refused at start for now (C's review, 2026-12-10): reaching
  one needs Tor's SOCKS proxy, which this ureq build doesn't have, and accepting it would let every message to it fail for 7 days and die.
- **The key** is base64 (standard or URL-safe, padded or not) and must decode to at least 32 bytes.
- **The signature header** is exactly `v1=` and the hex of the MAC (upper or lower case read); the MAC covers the timestamp header's text as
  received, then `.`, then the body bytes. The timestamp is decimal digits only.
- **Receiving's answers beyond the brief's list:** 413 for a body over 64 KiB (from its declared length, or when more than that arrives), 415 for a
  content type that isn't `application/cloudevents+json` (parameters like `charset` are ignored), 405 (`Allow: POST`) for another method, 408 for a
  body that never finishes, and 429 (`Retry-After`) for an address whose bad signatures or timestamps have used up its rate-limit bucket. Valid events
  are never counted against it. These come before the signature, so they are not a signature oracle.
- **What a CloudEvent needs:** `specversion` `1.0`; `id`, `source` and `type` as text of 1 to 256 characters with no control character; `time`, if
  there, an RFC 3339 time; `datacontenttype`, if there, `application/json`; no `data_base64`; `data` a JSON object, or absent (as `{}`). Other
  (extension) attributes are ignored. `source` is not matched to a service, since any holder of the key may send.
- **Refusal counts** (`refused`) are on the service entry: the 413, 415 and every 400 are `format`; a 401 is `signature` or `timestamp` by what failed
  (a missing or unreadable timestamp is `timestamp`, a missing signature `signature`) though the answer is the same; a 404 is `unknown`. The 429 is
  counted as the 401 it replaces. Refusals are not logged (the count is the signal), so a flood can't fill a log.
- **A 503 from the receiver** is logged once on the receiving side ("an event couldn't be run") with the same few words the dead reasons use.
- **Sending:** the event is built from the row's `data` as stored (an object), one at a time per row, side by side as in a round; an event over 64 KiB
  once wrapped is dead at once ("the event is over 64 KiB"). A peer that answers 409 without `{"seen": true}`, 408, 429, a 3xx, a 5xx, or nothing is
  tried again. `failures` counts each failed try, dead or not, and `last_failure_reason` is kept after the peer recovers.
- **Status:** `peers` and `refused` are required properties of every service entry (no version bump: it only adds); a process that runs every service
  has `peers` empty and `refused` zero. A service run apart reports only itself.

### WC-26e: services in the editor · Sonnet (reviewed by the strongest model) · **done** (brief C, 2026-12-10; review by the strongest model waits)

`docs/design.md` §19 (the Backend area and its views) and §22.1; builds on WC-26a's commands (`AddService`, `RemoveService`,
`RenameService`, `MoveToService`, `SetFront`). Uses no new command. A site without services looks and works exactly as it does now.
**1. The list.**
- When a site has services, the Backend area's list groups Collections and Flows under each service: `Services › <id> › Collections
  / Flows`. Sign-in and Roles stay site-wide, as now.
- Without services, the list is as now, with one more group, **Services**, holding only an "Add a service" row. Adding the first
  service puts everything into it (WC-26a's rule), and the status line says so.
- Keys, as in the other groups: Enter opens, F2 renames, Delete removes (refused with the model's sentence while it owns anything),
  and Insert adds, with a fresh name like `service2`.
**2. The inspector.**
- **For a service:** its id; what it owns, as links that pick it; "Serves the pages" (a checkbox for `front`); and the messages it
  sends and takes, as links to the flows.
- **For a flow or a collection:** a "Service" choice that moves it (`MoveToService`). When a move would break the data rule, the
  model's sentence is said, naming the node. When a flow and the collection it uses must move together, the choice offers "Move with
  <collection>", which sends both in one command.
- **For a `Send` node:** the message as a choice of the site's message names, plus "A new message…", which offers to make the
  receiving flow; plain typing still works. The receiving flow's service is shown beside it as a link.
**3. The views.**
- **Blocks:** a `Send` block reads "Send <message> to <service>" (the receiver's service, or "nobody takes it", in words).
- **Nodes:**
  - a node's box gets its service as a small label above the title, in words, only when the site has services;
  - a `Send` gets a **message wire**: a dashed line leaving its right edge with a label "to <service> › <flow>", and the receiving
    flow's trigger box shows "from <service> › <flow>". A flow can only show itself, so the wire is a labelled stub, not a line
    across flows;
  - Enter on the stub picks the receiving flow;
  - every name of a node, socket or stub says the service in words as well.
**4. Problems** already lists an untaken message (WC-26a). Its row picks the `Send` node when activated.
**5. Strings** go through `tr()`, and templates are listed in `crates/ui/tests/strings.rs`. Colour is never the only signal: the
service is always in words.
**Tests** (kittests by keyboard, on the shop example and on a site without services):
- adding the first service, and seeing everything in it;
- adding a second service and moving a flow and its collection together;
- a move refused with its sentence;
- renaming a service, which reaches `front`;
- choosing the front;
- a `Send`'s message choice and "A new message…";
- the block's words, and the node view's stub and its accessible name, with Enter picking the receiver;
- a site without services has no service labels anywhere.

**Done when:** `just check` passes.


### WC-26d: containers for services · Sonnet (`--private-network` reviewed by the strongest model, 2026-12-10, and run for real with Podman: #100) · **done** (brief C, 2026-12-10)

`docs/design.md` §22.1 (Standards out: OCI); builds on WC-26c. The export writes what is needed to run each service in a container
with the OCI and Compose standards. It writes no orchestrator-specific files. No Docker or Podman is needed in tests.
**1. `serve --private-network`** (a change to WC-26c's peer rule; strongest-model review). Inside a Compose network, services reach
each other by name over plain HTTP (`http://orders:8080`), which WC-26c refuses as not loopback.
- With `--private-network`, a peer may be `http://<host>` where the host is a single DNS label (no dot: a container or service name)
  or a private address: RFC 1918, RFC 4193, or loopback.
- Every message stays signed and timestamped (WC-26c). The flag says the operator keeps that network private, because without TLS its
  traffic can be read there.
- One log line at start says so. The flag is refused under the onion profile.
- `https://` peers stay allowed with or without it.
**2. The files** (new `crates/export/src/containers.rs`), written beside the other backend files when the site has services, under
`deploy/`:
- **`Containerfile`.** Two stages:
  - the build: `FROM docker.io/library/rust:<the workspace's rust-version>-slim-trixie`, then
    `cargo install --locked --git https://github.com/n3xu5-art/webcraft --rev ${WEBCRAFT_REV} webcraft-cli`. `ARG WEBCRAFT_REV` defaults
    to the commit this WebCraft was built from, when the build knows it (`option_env!("WEBCRAFT_GIT_REV")`, set by `build.rs` from
    `git rev-parse HEAD` when git is there), else to `main`, with a comment telling the operator to pin it;
  - the run: `FROM docker.io/library/debian:trixie-slim`, the binary copied in, the site file copied to `/site/site.webcraft`, `USER 65532`,
    `VOLUME /data`, `EXPOSE 8080`, and `ENTRYPOINT ["webcraft-cli", "serve", "/site/site.webcraft", "--data", "/data", "--listen", "0.0.0.0:8080"]`.

  Image references are pinned to a tag. A comment says to pin a digest for production.
- **`compose.yaml`** (the Compose spec, which Docker Compose and Podman Compose both read), with one service per WebCraft service:
  - `build` with the Containerfile;
  - `command` with `--service <id>`, a `--peer <id>=http://<id>:8080` for each service it sends to, and `--private-network`;
  - `env_file: .env`, and a named volume `<id>-data` at `/data`;
  - `restart: unless-stopped`;
  - `read_only: true`, with a `tmpfs` at `/tmp`;
  - `cap_drop: [ALL]` and `security_opt: ["no-new-privileges:true"]`.

  Only the front service publishes a port (`127.0.0.1:8080:8080`, so the operator puts their own TLS proxy in front). The front
  service also gets `--public-url` from `${WEBCRAFT_PUBLIC_URL}` when the site has sign-in. The workspace has no YAML writer, so write
  the file as YAML by hand, with every string double-quoted and escaped. A header comment says what it is.
- **`.env.example`:** each variable the services read, `WEBCRAFT_CLUSTER_KEY` and each sign-in provider's `_CLIENT_ID` and `_SECRET`,
  with an empty value and a comment saying where it comes from. The cluster-key comment says how to make one
  (`openssl rand -base64 48`). A real value is never written.
- **`deploy/README.md`:** a short page in plain words. Copy `.env.example` to `.env`, fill it in, `docker compose up --build` (or
  `podman compose`), put a TLS proxy in front of `127.0.0.1:8080`, and back up the volumes. It also says what the export doesn't do:
  no TLS, no orchestrator files.
**3. Refusals.** The export doesn't write `deploy/` for a site under the onion profile. The report says that container export for
onion sites is a later slice (Tor in a container is its own design). Without services, there is no `deploy/`.
**4. Tests.**
- Goldens for the shop example's `deploy/` folder.
- The `compose.yaml` read back: a small reader in the test that handles exactly what the writer writes, or the JSON Schema check if a
  YAML reader is in the lockfile. Check that each service has `build`, `command`, `env_file`, a volume and the hardening keys; that only
  the front publishes a port, and on 127.0.0.1; and that every `--peer` names a service in the file.
- The `.env.example` lists every variable `serve` would refuse to start without, and nothing else.
- A string with a quote or a newline (a site name) is escaped in the YAML.
- `--private-network`: a single-label host and a private address allowed, a public name refused, refused under the onion profile, and
  the log line.
- The onion refusal of `deploy/`.

**Done when:** `just check` passes.

**Done (2026-12-10).** Choices the brief left open:
- `--private-network` needs `--service` (it is refused without, as `--peer` is), is refused for the onion profile and with `--onion`, and logs
  `PRIVATE_NETWORK_LINE` once at start. A single label is ASCII letters, digits, `-` and `_`, at most 63 characters, and not all digits;
  the private ranges are `Ipv4Addr::is_private` and `is_loopback`, `Ipv6Addr::is_unique_local` and `is_loopback`. Link-local and an IPv4
  address inside an IPv6 one are not allowed. The flag is not honoured inside `event_url` under the onion profile either.
- `deploy/` is written by `backend::files`, so every target puts it beside its stylesheet; Eleventy copies it through. The commit is
  `containers::files(site, rev)`: `backend::files` passes `option_env!("WEBCRAFT_GIT_REV")` (`crates/export/build.rs`, which also takes a
  `WEBCRAFT_GIT_REV` from the environment, needs a full commit id, and never fails), a test passes `None` for `main`.
- The site file is not in the export, so the `Containerfile` copies `site.webcraft` from its own folder and the README says to put it
  there. Pictures and fonts are not copied (the README says so). The runtime stage installs `ca-certificates`, which https peers and
  sign-in need, and makes `/data` owned by 65532 so a named volume is writable. The image has a `org.opencontainers.image.title` label, and
  so does each Compose service (the site name is the one free string, so it is the one the escaping test uses).
- `.env.example` holds the cluster key, and for a site with sign-in `WEBCRAFT_PUBLIC_URL` (Compose passes it as the front's `--public-url`,
  and refuses to start without it) and each provider's `_CLIENT_ID` and `_SECRET`, except a local provider's (none) and GitHub's (`serve`
  can't sign in with it yet). The variable names moved to `webcraft-model` (`client_id_variable`, `secret_variable`), and the front service's
  rule to `Backend::front_service`, so export and serve share them. `crates/serve/tests/containers.rs` leaves each variable out in turn and
  checks the start is refused naming it.
- The Compose file is read back by a small reader in the test (the lockfile has no YAML reader). The report has `containers_skipped`, which
  `webcraft-cli export` prints as a note.
- Not done: the strongest model's review of the `--private-network` rule (`peers.rs`, `event_url` and `private_host`); a real build of the
  image (no Docker here, and the install line is the brief's).

### WC-28a: pages that show data, in the model · Sonnet (every line outside tests reviewed by the strongest model) · brief (C, 2026-12-10)

`docs/design.md` §24.1 and §24.2 (WC-28a), from the dogfood run (`docs/dogfood/quiet-ledger.md`, gaps 19 and 20). There's no rendering
yet: `serve` refuses a site with a data page at start ("this site has pages that show data; webcraft-cli serve fills them from
WC-28b").
**1. Data** (`crates/model`). Every new field is left out of the file when empty or `None`, so files written before are written byte
for byte as now.
- **`Tag::Hole { name }`:** an inline element. Content rules: it may stand where text may, and it has no children.
- **`Href::Hole(name)`,** and an image `src` hole: the `src` field may name a hole as `hole:<name>`, or add a variant if that's
  cleaner; say which.
- **`Tag::Repeat { collection, filter: Option<{ field, value }>, order: Option<{ field, desc }>, limit }`:** a container (it may hold
  what `div` may). `filter.value` names a page input. `limit` is 1 to 100.
- **`Page.inputs: Vec<Field>`** (at most 16), and **`Page.item: Option<String>`** (a collection).
- **`Response::Page { page, values }`:** `values` is a map of page input name to the input wired to the `Respond` node. Its inputs
  (`inputs_of`) are the page's declared inputs, so wiring is checked like any node.
- **`Collection.shown_to: Option<Access>`.**
**2. Checks** (a new `data_pages_ok`, run by `backend_ok` or the page checks, whichever owns pages), each refused with a sentence:
- **What a hole names, by place:**
  - inside a repeat, a field of that repeat's collection, or `id`;
  - on an item page, a field of the item collection, or `id`;
  - elsewhere, a page input;
  - a hole matching none of these is refused, naming the hole and where it is.
- **Repeats:**
  - a repeat names a collection that exists;
  - a filter names a field of it and a page input;
  - an order names a field;
  - no repeat sits inside another repeat in this slice.
- **Who may see it:**
  - the collection of a repeat or an item page has a `shown_to`;
  - the page's `access` is at least as strict as it: `anyone` < `signedIn` < `role(r)`, and a role only satisfies the same role.
- **Answers:** a `Respond` page's `values` name exactly the page's inputs, with no extra and none missing among the required.
- **Addresses:** a hole in an `href` or `src` is allowed only where the value will be checked at render time (WC-28b). The model can't
  know the value, so it only checks that the name resolves.
- **Profiles:** nothing new, since holes are server-rendered text.
**3. Export.**
- `check` reports `Problem::DataPage { page }` once per page that has a hole, a repeat or an item: "only webcraft-cli serve fills this
  page".
- Every static and framework target writes the page with the holes and repeats left empty: a repeat's children once, and holes as
  nothing. It also lists the page in its report.
- The container export is unchanged.
- The OpenAPI doesn't change.
**4. Commands** (`crates/edit`, as data, one undo step each):
- `SetPageInputs`, `SetPageItem`, and `SetRespondValues` (or the existing node-setting command if that covers it);
- Repeat and Hole edits go through the existing tag commands;
- `SetShownTo { collection, shown_to }` is **designer-only and not in the agent tool schema**, like `SetGrants` in WC-27a: who may see
  data is a person's decision. A test proves it.
**5. UI:** only what compiling needs: words for the new tags and kinds. The editor slice is WC-28c.
**Tests:**
- model: each rule with its allowed shape beside it, and a file without data pages written byte for byte;
- export: the Problem, and a static target's output for a data page (golden);
- edit and mcp: the commands, and `SetShownTo` unreachable by agents;
- serve: the start refusal.

Also add the Quiet Ledger's blog as an example, `docs/examples/wc28a/blog.webcraft`, with:
- a public `posts` collection (`shown_to` anyone);
- an index page with a repeat of posts (title, a link to the item page);
- an item page `post` (title, body);
- an editors-only `inbox` page showing `tips` (`shown_to` role editor);
- an order flow answering a `thanks` page with an `order` input.

**Done when:** `just check` passes.

**Done (2026-12-10).** Choices the brief left open:
- **Image `src` hole:** no new variant: `src` is written `hole:<name>` (`webcraft_model::hole_of_src`, `HOLE_SRC_PREFIX`). Only `Href` got a variant (`Href::Hole`).
- **Where the rules live:** `crates/model/src/data.rs` (`data_pages_ok`, run last by `backend_ok`, so file open, every edit command and export all judge it). `Tag::Repeat`'s
  filter and order are `RepeatFilter` and `RepeatOrder` (`desc` left out of the file when false). A filter's page input must be `assignable` to the field's kind.
  `inputs_of` now takes the `&Site` (a page answer's sockets are its page's inputs), and `Node::wired` / `wired_mut` give a node's wires: `inputs`, or for a page
  answer its `values`. A page answer's own `inputs` must be empty, so there is one place for a wire; `WireInput` writes into `values` for it.
- **Extra refusals the brief didn't list:** an item page has no inputs (nobody could give it values) and is never a flow's answer; a repeat's `order` may not name `id`
  (newest first is the default); a hole's name is not otherwise checked. A required page input must be in every answer that targets the page, so add an input as
  optional, wire it, then require it (a required input with no answer is refused at once, as the brief says).
- **Content rules:** a hole is inline and holds nothing: it stands in a paragraph, heading, button, link, summary, label and any flow place (not a list, table part or
  select). A repeat holds and stands where a `div` does (so not directly in a `ul`; the `li`-per-row shape is a later question).
- **Export:** a hole is written as nothing; an image with a `hole:` source is left out (no file named, `local_refs` skips it); a link with a hole address is an `a` with
  no `href`; a repeat is a `div` with its children once. `Problem::DataPage { page }` once per page with a hole, repeat or item; `Report::data_pages`
  lists the same pages and `webcraft-cli export` prints each as a warning. The catalogue rates a repeat as `div` and a hole as `paragraph` (no entries of their own yet).
- **Commands:** `SetPageInputs`, `SetPageItem`, `SetShownTo` (designer-only: `#[serde(skip)] designer`, refused without it even when not handed over, absent from the
  command and tool schemas; tests in `crates/edit/tests/data_pages.rs` and `crates/mcp/tests/data_pages.rs`). `AddCollection` refuses a collection that carries `shownTo`, so an
  agent can't set it in by that road. The respond's values use `SetNodeKind` and `WireInput`, so there is no `SetRespondValues`. `RenameRole` follows `shownTo` and `RemoveRole`
  is refused while a collection is shown to it. Renaming a collection or field a data page names is refused by the backend check, not followed (a later slice may cascade).
- **File version:** version 2 whenever a file uses any of this (`site_has_data`): a `shownTo`, a page's `inputs` or `item`, a respond's `values`, a hole, a repeat or an `hole:`
  source. An unknown `Tag` or `Href` variant would be refused by an older build's serde anyway, but an older build silently ignores `shownTo`, `inputs`, `item`, `values` and reads
  `hole:x` as a file name, so those need the version. Files without data pages are version 1 and byte for byte as before (a test reads and rewrites every earlier example).
- **Serve:** `start` refuses a site with a data page before anything else is made, naming the page.
- **Example:** `docs/examples/wc28a/blog.webcraft`. A link to the item page uses a `path` text field of the post, since a hole fills a whole address and can't build
  `/post/<id>` from `id`: WC-28b may want a way to say that.
- **Not done:** the UI beyond compiling (WC-28c); the strongest model's review of every non-test line; the page-answer wires are not drawn in the node editor yet.


### WC-27a: components in the model, and the interface · Sonnet (every line outside tests reviewed by the strongest model) · done (2026-12-10)

`docs/design.md` §23.1 and §23.2 (WC-27a), §18 (the backend model). There is no runtime in this slice: `serve` refuses a site with a
`Component` node at start ("this site has component nodes; webcraft-cli serve runs them from WC-27b").
**1. `wit/webcraft-node.wit`.** Package `webcraft:node@0.1.0`, world `node`:
- a `value` variant mirroring §18's field kinds (`text(string)`, `number(f64)`, `yes-no(bool)`, `date(string)` as RFC 3339,
  `reference(string)`, `list(list<value>)`);
- `export run: func(inputs: list<tuple<string, value>>) -> result<list<tuple<string, value>>, string>`.

`wasi:clocks` and `wasi:random` are the only imports named in the base world. A second world, `node-with-store`, adds an
`import store` interface (`get`, `list`, `insert`, `update` over a collection name and values), declared now and implemented in
WC-27c. A recursive `list<value>` isn't allowed in WIT, so a list carries `list<scalar>`, where `scalar` is the non-list cases.
Write it, and validate it with `wasm-tools component wit` if that tool is installed (skip quietly when it isn't). A test checks the
file parses with the `wit-parser` crate only if that crate is already in the lockfile; otherwise the test checks the file's text for
the names above.
**2. Data** (`crates/model`): `NodeKind::Component { file, sha256, inputs: Vec<Field>, outputs: Vec<Field>, grants: Grants }` and
`Grants { read: Vec<String>, write: Vec<String>, http: Vec<String> }`, with each list left out of the file when empty. The node's
`inputs_of` and `output_kind` come from the declared fields, so wiring is checked like any node.
**3. Checks** (`backend_ok`), each refused with a sentence:
- `file` is `components/<name>.wasm`, where `<name>` passes `name_ok`, with no other path and no `..`;
- `sha256` is 64 lowercase hex characters;
- at most 32 inputs and 32 outputs, named and kinded as fields are, unique, with no `list` of `list`;
- every `read` and `write` names a collection of the flow's own service (§22), with no duplicates;
- every `http` entry is an `https://` origin, a scheme and host with an optional port and no path, query or user info, at most 16 of
  them, and not a loopback, private or link-local IP literal;
- under the onion profile, any `http` grant is refused (§23.1 Profiles);
- at most 64 component nodes in a site.
**4. Hash and file checks at export:**
- export reads each component file from the site's folder (the way `check_files` reads pictures and fonts) and refuses one that is
  missing, over 16 MiB, or whose SHA-256 differs from `sha256`, with the sentence saying which;
- the file is copied to `components/<name>.wasm` in the backend output, and `wit/webcraft-node.wit` beside it;
- the WC-26d container export copies `components/` into the image (a `COPY` line in the Containerfile, only when there are components).
**5. Commands** (`crates/edit`, as data, one undo step each):
- `SetComponent { flow, node, file, sha256, inputs, outputs }`, open to agents;
- `SetGrants { flow, node, grants }`, **designer-only and not in the agent tool schema at all**: the mcp layer must not list it, and a
  test proves an agent can't reach it by any tool;
- adding a `Component` node through `AddNode` or `InsertNode` with non-empty grants is refused for agents: an agent's node always
  starts with no grants.
**6. Ratings:** `check` reports `Problem::Component { flow, node, grants }` once per component node. The rating counts it like code it
can't see (X), and the problem text lists the grants in words.
**7. UI:** only what compiling needs: the node kind's word ("Component") and glyph. The full editor is WC-27d.
**Tests:**
- model: each rule refused with its allowed shape beside it, and a file without components written byte for byte;
- export: a missing file, a wrong hash and an oversized file each refused, and a good one copied with the WIT;
- edit: `SetGrants` designer-only and refused to an agent's command source;
- mcp: `SetGrants` absent from the tool schema, and an agent's `AddNode` with grants refused;
- check: the Problem and the rating's X;
- serve: the start refusal;
- the WIT file's presence and names.

**Done (2026-12-10).**
- No file version bump: an older build reads a `component` node kind as unknown and refuses the file (`unknown_kind`), so nothing is silently misread; a site with components is written as version 1 (2 only for services), and a site without them is byte for byte as before (a test reads every `docs/examples` file back).
- `SetGrants` carries `#[serde(skip)] designer` like `SetRole`, is refused first without it, and is in no agent schema (`agent_model_defs` leaves `grants` out of the component node too). `AddNode`, `InsertNode`, `AddFlow` and `SetNodeKind` are refused for anyone if a component carries grants other than the ones it already has; the person grants with `SetGrants`.
- Components rate `X` for the whole site (`PartKind::Component`, no page). Export reads files through `read_components`, the CLI `export` carries them (`write_component_files`); `read_plain` moved from `serve` into `webcraft-export`.
- `wit-parser` and `wasm-tools` are absent, so the WIT test checks the file's text. The repository has no `SLIM.md`; the wasmtime line for it (§23.1) waits for WC-27b, which adds the dependency.

**Done when:** `just check` passes.

### WC-28b: `serve` fills pages that show data · Sonnet (the renderer reviewed line by line by the strongest model) · done (2026-12-11)

`docs/design.md` §24.1, and WC-28a's model (`crates/model/src/data.rs`, `Tag::Repeat`, `Tag::Hole`, `Href::Hole`, `hole:` sources,
`Page.inputs` and `item`, `Response::Page.values`, `Collection.shown_to`). Removes WC-28a's refusal to start.

**1. Where.** A new `crates/serve/src/render.rs`. It takes the export's HTML for the page, the same writer the static export uses, and
fills it. Two ways are acceptable: render the page from the model with a writer that has hooks for holes and repeats, or have export
leave marked placeholders and fill them. Choose the one that never parses HTML text, and say which. The fill happens per request, on
the read-only connection of the collection's own service (in one process, that service's database).

**2. Access, before anything is read.** A data page is gated exactly like any page (WC-24b `Gate`). The model guarantees a page is
at least as strict as what it shows, and the renderer still checks: it refuses (500 and one log line) if the page's access is less
strict than a collection's `shown_to` at run time. This is defence in depth.

**3. Repeats.**
- Rows come newest first, or by `order`, then by id, so paging is stable.
- `filter` compares a field with a page input, as a bind, never by building SQL text.
- At most `limit` rows. With more, the repeat draws a "More" link, `?after=<last id>` on the same path.
- Children are drawn once per row, and the holes inside read that row's fields (`id` included).

**4. Item pages.** `/<slug>/<id>`: the id must be one of the collection's ids (its format checked before any query). A missing row
gets the site's not-found answer, the same as any unknown path, so a page never says whether an id exists. Holes read the row.

**5. Flow answers.** `Respond { page, values }` renders the page with its inputs from the wired values, with the same escaping. The
answer is `no-store`.

**6. Values into HTML.** This is the security core.
- **Text holes:** craft-html's text escaping. A long text's line breaks become `<br>`, and nothing else is interpreted.
- **`Href::Hole`:** the value must be a path on this site (starting `/` and not `//`, no backslash, no control characters or
  whitespace, at most 2048 bytes, the same rule as WC-24b's `safe_next`) or an `https://` URL that parses. Anything else, including
  `javascript:`, `data:` and `http:`, draws the link with no `href` and logs one line. The value is attribute-escaped.
- **`hole:` image sources:** only a path on this site, under the site's files, or nothing.
- Number, yes-no and date values are written with the same formatting as export. Null or a missing field writes nothing.
- No value ever reaches a `<script>`, `<style>`, an event attribute or a CSS value, because holes can't stand there (the model's
  content rules). The renderer still refuses any template that would put one there.

**7. Limits.**
- At most 100 rows a repeat and 1 MiB of output: past that, the page ends with a sentence saying it was cut short.
- At most 16 repeats a page.
- A request has 2 s to read its rows.

**8. The onion profile:** nothing new, since the output is server-side HTML. The page CSP applies as on every page.

**9. Status:** each data page counts `renders` and `refused` per page slug, in a new `pages` object. Update `docs/status.md` and
the schema.

**10. Services.** A site run with `--service` whose data page's collection lives in another service is refused at start ("the page X
shows data from service Y; run them together until WC-28d"). In one process, every service's data is reachable.

**Tests** (`crates/serve/tests/data_pages.rs`, the `wc28a/blog.webcraft` example). Cover:
- **Rendering:**
  - the list renders the posts, newest first;
  - paging with "More" is stable when new rows arrive between requests;
  - an item page renders, and an unknown or malformed id gets not found;
  - the filter;
  - a flow's answer page shows its values;
  - the limits and the "cut short" sentence;
  - status.
- **Access:** the tips inbox gives 401 or 403 to the signed out and to the wrong role, and renders for an editor.
- **Escaping** (no value is ever interpreted):
  - a stored title of `<script>alert(1)</script>`, `"><img src=x onerror=1>` and `</p><p>`;
  - a link value of `javascript:alert(1)`, `//evil.test`, `/\evil`, ` https://x` (leading space) and `data:text/html,...`;
  - a long text with `<b>` and line breaks.

**Done when:** `just check` passes.

**Done (2026-12-11).** Approach: the export builds the page's tree with `webcraft_export::site_ir_fill`, where a hole, a repeat and a hole in an
address or source are typed `ir::Data` on their elements (no markup text, no placeholders, nothing parsed); `export::fill` is the export's own HTML
writer with hooks for those three, and the only place a value becomes markup (`craft_html::escape` for text and attributes). `serve::render` decides
which values: it reads rows on the read-only connection (`Db::read_rows`, `read_row`, statements built from the model's checked names, every value
a bind) and gives the writer a `PageFill`. Choices the brief left open:
- **Cursor:** `?after=<id>` for the first repeat of a page, `?after2=…` for the second; newest first is `rowid DESC`, an `order` is by field then id
  the same way, with a NULL before every value. A malformed cursor is ignored, a well-formed one that names no row gives no rows.
- **Filter with no value:** a page with no value for the filter's input (asked for directly, not as a flow's answer) shows no rows.
- **Data pages are never in the table of files:** `/` and `/<slug>.html` render, `/<slug>/<id>` for an item page, and an item page has no
  `/<slug>.html`. Signed-out requests to a gated data page get the usual sign-in redirect (303), the wrong role 403.
- **Numbers and yes-no:** numbers as the export writes numbers (`12`, `1.5`), a yes-no as `yes` or `no`, a list as its items joined by `, `.
- **Image sources** may name only files the site already serves (a file some page names): the folder isn't loaded whole.
- **Cut short:** checked before each row, so the page may pass 1 MiB by at most one row; the sentence ends the body, and the More link follows the
  last row drawn. **Status:** `pages: { slug: { renders, refused } }`; `refused` is the gate and the run-time check.
- Not done: the strongest model's line-by-line review; `serve --service` with data in the front service only (data elsewhere is refused at start).

### WC-29: downloadable builds through the suite's release workflow · Sonnet (reviewed by the strongest model) · brief (C, 2026-12-11)

`docs/alpha.md` §4. House rule 11 runs CI through `storytold/craft-common-actions`. Its reusable `release.yml` already builds macOS
(universal), Linux, Windows and the web, given an app's packaging scripts. **Port FigCraft's pattern** (`storytold/figcraft`:
`packaging/` and `.github/workflows/release.yml`), adapted to WebCraft. Don't write a release pipeline of our own.

**1. `packaging/`:**
- `env.sh`: `ROOT`, `VERSION` from `[workspace.package]`, `DIST`, `WEBCRAFT_BUILD_SHA` and `WEBCRAFT_BUILD_DATE`, and
  `BINS` (`webcraft`, `webcraft-cli`).
- `linux/package.sh`: a tarball, and an AppImage if FigCraft's script makes one.
- `macos/package.sh`: a universal `.app` in a `.dmg`, with signing **optional**. With no secrets it is unsigned, and the README says how
  to open an unsigned app.
- `windows/package.ps1`: a zip.
- Keep the existing `web/package.sh` and make it fit the shared workflow's call.

Each script follows FigCraft's, with WebCraft's names. Note at the top of each file which FigCraft revision it came from. The scripts are
the suite's, so copying them within the suite is reuse, not a second way. Make `WEBCRAFT_GIT_REV` (WC-26d's `build.rs`) come from
`WEBCRAFT_BUILD_SHA`, so one variable carries the commit.
**2. `.github/workflows/release.yml`,** calling `storytold/craft-common-actions/.github/workflows/release.yml@main`:
- **triggers:**
  - `workflow_dispatch` (with a version override and a dry run);
  - `push` to a `release` branch, which builds a **draft** release;
  - a nightly `schedule` **dry run** on main that builds everything and publishes nothing, as FigCraft's does;
- `macos-runner: macos-15`, because the repository is in a free organisation;
- `has-riscv64`, `has-freebsd` and `has-arch` off for the alpha, and `has-web` on;
- no signing secrets for the alpha;
- permissions as narrow as FigCraft's.

**Never publish:** the workflow may only make a draft. A maintainer publishes it by hand, because releases are one of the things house
rule 9 says to stop and ask about.
**3. Version:** set `[workspace.package] version` to `0.1.0-alpha.1`, and make sure every crate inherits it.
**4. Check locally:**
- run `packaging/linux/package.sh` on this machine and check that the tarball's binaries run (`--version` for each);
- run `bash -n` on every script, and `shellcheck` if it is installed;
- validate the workflow file with `actionlint` if it is installed.

**Do not push the `release` branch, and do not trigger a workflow.** Running the shared workflow is a step for the maintainer.
**5. Docs:**
- the README's Install section gets "Download" (the releases page) above "Build from source", saying the builds are unsigned for the
  alpha and how to open them on macOS and Windows;
- tick the boxes in `docs/alpha.md` §4, except the release itself.

**Done when:** `just check` passes, the Linux package builds and runs locally, and the scripts pass `bash -n`.

**Written (2026-12-11), not yet run in CI.** The scripts are FigCraft's at `e01da4b`, trimmed to what the alpha ships: Linux is a tarball and
an AppImage (no deb, rpm or Flatpak), macOS a `.dmg` and the command line's zip, Windows a zip (x64 and arm64, no installer), and the app
and bundle identifiers are `webcraft` and `art.n3xu5.webcraft`. Two more things came with it: `webcraft --version` (the editor had none, and the
packaging smoke-tests with it) and `cargo xtask version [set V]` (the shared workflow runs `cargo xtask version set` for a version
override). `crates/export/build.rs` takes the commit from `WEBCRAFT_GIT_REV` or `WEBCRAFT_BUILD_SHA`.

**Two things in the shared workflow stop a real run for this app, and they are the suite's to change (house rule 11), so they wait on two issues
in `storytold/craft-common-actions`, filed 2026-12-11 ([#539](https://github.com/storytold/craft-common-actions/issues/539) and
[#540](https://github.com/storytold/craft-common-actions/issues/540)):**
1. Its `flatpak` job runs for every app (there is no `has-flatpak` input), calls `packaging/linux/flatpak-bundle.sh`, and uploads
   `dist/release/*.flatpak`, which WebCraft has none of. The job fails, and the draft job needs every build job to have passed. A dry run
   hits the same job. Asked for: a `has-flatpak` input (#539).
2. On the `release` branch its macOS and Windows jobs refuse to run with empty signing secrets ("macOS release builds must be signed and
   notarized"; "Windows release builds must be signed"). The alpha is unsigned. A dry run skips those checks (and skips macOS). Asked
   for: an opt-in for unsigned builds of pre-release versions (#540).

**Our own release setup instead (Nova's decision, 2026-12-24: "do that for now").** #539 was closed on 2026-12-15 without a change and #540
has no answer, so `.github/workflows/release.yml` no longer calls the shared workflow. This departs from shared rule 17 (workflows call
craft-common-actions) for this one file, on purpose and for now; the gate, the house rules and the git sources check still come from the suite.
- **What it does:** builds each download, opens each one on a machine that didn't build it (`packaging/*/check.*`) and keeps a picture of the
  window, and makes a draft (`packaging/draft.sh`) only when run by hand on `main` with `draft` ticked. There is no `release` branch.
- **It never publishes a version,** (a nightly publishes itself, since 2026-12-24: `docs/nightly.md`), and only the draft job may write to the repository.
- **The Flatpak** is a job of it that calls `flatpak.yml` (`docs/flatpak.md`). **Signing** is separate work: the packaging scripts sign when a
  build job gives them the secrets.
- **Going back** is a change to this file alone, once the shared workflow can skip the Flatpak job and build an unsigned pre-release: the packaging
  scripts still fit it.

### WC-31: empty states that teach · Sonnet · done (2026-12-11)

`docs/alpha.md` §3. A new site shows three empty places, and each now says what to do first, in one line, with the key that does it.

- **An empty page** (a page whose body is nothing but an empty `main`): a line above the page, "This page is empty: add the first element
  with Insert…", and the key of the Insert… command. It goes when the page has anything in it.
- **An empty Backend area** (a site with no collections, flows, services, sign-in providers or roles): "The backend is empty: pick Collections
  or Flows in the list, then add the first one", and the key. It goes when anything is added.
- **An empty Problems list:** below "No problems found.", "When you are ready, write the site out with Export…", and the key of Export….

**The key** is never written in a sentence. `tips::with_shortcut` reads it from the keymap (`commands::keymap`) for the platform in use, the
way hover texts do, so it reads Ctrl+I on Linux and Windows and the Command form on macOS. The Backend list's Insert key was handled by the
list itself and was in no keymap, so there is now a `backend.add` entry in the keymap that records it. Its scope is the Backend area, which
the dispatcher never makes the active panel, so the list still handles the key alone and nothing runs twice; the command is also handled in
`run_command` for anything that sends it.

**Accessible:** each line is a plain label, so a screen reader reaches it in the page's reading order; nothing depends on colour.

**Tests:** `crates/ui/tests/empty_states.rs` (each line appears when the place is empty and goes when it is not; each is a label in the
accessibility tree) and a unit test in `tips.rs` for the key per platform. The words are all `tr(…)` arguments, so `strings.rs` covers them.

### WC-30: "Take the tour" · Sonnet · done (2026-12-11)

`docs/alpha.md` §3. A sample site and a side panel of seven short steps, offered on first run and always in Help. It lives in
`crates/ui/src/tour.rs`; this section follows WC-31 because WC-29 has no section in this file.

- **The steps**, each one sentence with the keys of its commands read from the keymap: pick the heading; change its words; add a page;
  add a form; send it to a flow; see the flow as blocks, then as nodes; export. The status line says the step when it begins
  ("Tour, step 3 of 7: …"), and the panel has it as text with a "Step n of 7" line.
- **Noticing, not scripting.** The editor is watched once a frame for the change a step is about, measured from the document as the step
  began: a heading selected; the first heading's words changed; more pages; more forms; more forms that send to a flow; the Backend area
  shown with the picked flow as blocks and then as nodes (blocks has to have been seen first); an export that wrote files. Nothing is
  clicked for the person, so every step works with the editor's own commands, by keyboard or pointer.
- **First run.** `App::consider_tour(TourProgress)` is called at start-up by the desktop app, next to the agents question. The offer ("Take a
  short tour?", Take the tour or Not now, Esc is Not now) opens only when no other question is open, so it comes after the agents
  question is answered and never stacks on it. The web build doesn't call it, so it makes no offer there; Help has the command on both.
- **Help.** Take the tour starts it or picks it up; Skip the tour closes the panel (also a button in the panel). Neither has a chord.
- **Remembering.** `Prefs` has `tour_offered` and `tour_step` (the step to pick up at; 0 when not started or finished), saved by
  `App::take_tour_change`, the way `agents_asked` is. A tour picked up on another day opens a sample that already has what the earlier
  steps make (the new words, the page, the form, its flow), so the next step has something to be about.
- **The open document.** The sample replaces the open document, never writing it. With unsaved changes it asks first with the same
  question as New (Save, Don't save, Cancel). Opening another site while the tour is open pauses it where it was.
- **Choices.** The sample is built from `blank_site()` in code. Keys that were handled where a view is drawn (the Backend list's Insert,
  Ctrl+1 and Ctrl+2) got entries in the keymap so the tour can say them; their scope is the Backend area, which the dispatcher never makes
  the active panel, so nothing runs twice.
- **Tests:** `crates/ui/tests/tour.rs`: the offer after the agents question, Not now remembered, Take the tour, Help's items, each step
  advancing from its action (the form step through Insert, the flow step through Properties, the export through the Export dialog), Skip
  and resume at the saved step, the unsaved-changes question, and another site pausing the tour.

### WC-32: schedules run · C · done (2026-12-11)

`docs/design.md` §25; gap 21 of `docs/dogfood/quiet-ledger.md`. `crates/serve/src/schedules.rs` runs the flows whose trigger is a schedule:
one task per service that has any, looking every 5 s.

- **The table** `_webcraft_schedules (flow, every, due, next_try, attempts, last_run)` is in the service's own database, made only when the
  service has a scheduled flow and dropped when it has none. A site whose only backend is a scheduled flow now gets a database for it.
- **Shared with messages:** the backoff, the time limit and the words for a fault (`Stop::reason` in `flow.rs`), so the two ways a flow runs
  with nobody waiting say and do the same.
- **Flows of one service run one at a time,** in the site's order; they share its one write connection anyway.
- **Status** gains `schedules` (an addition, so still version 1). **The editor** says under "Runs every" when that is.
- **Tests:** `crates/serve/tests/schedules.rs` on a test clock: once for a time, missed times, faults, a refusal, a clock that jumps back, a changed
  schedule, no collection, and a message to another service.

### WC-34a: mirrors in the model, export, the checks and `serve` · C · done (2026-12-11)

`docs/design.md` §26; gap 9 of `docs/dogfood/quiet-ledger.md`, whose site is now one file (`docs/dogfood/quiet-ledger/ledger.webcraft`).

- **Model:** `crates/model/src/mirror.rs` (`Mirror`, `mirrors_ok`, `Site::version`, `Site::published`, `Site::path_in_all`), `Site::mirrors`,
  `Element::shown_on`. `Site::mirror`, never in the file, says which mirror a plain site was made as, so its container serves that one.
- **Export:** `site_ir_for`, `export_report`, `backend::files` and `local_refs` write the main version of a design they are handed, with paths in
  the whole design, so the Code area still finds the selected element.
- **Checks:** `Problem::Mirror` and `Problem::MirrorRefused`. `Problem::place` replaces the same list kept in the editor and the command line.
- **Commands:** `addMirror`, `editMirror`, `removeMirror` (refused while an element is shown only there) and `setShownOn`.
- **Tests:** `mirrors.rs` in `crates/model`, `crates/export`, `crates/edit` and `apps/webcraft-cli`, and two servers on one data folder in
  `crates/serve/tests/onion.rs`.

### WC-35a: sealing what a visitor sends · C (the strongest model wrote every line) · **done** (2026-12-11, brief the same day)

**As built, where it differs from the brief or adds to it:**
- `crates/serve/src/seal.rs` is the cryptography and knows nothing of sites; `crates/serve/src/sealing.rs` keeps the operator's lists; `crates/model/src/seal.rs`
  judges where a sealed value may go (`seal_faults`).
- Both libraries leave out a key or subkey they don't know without saying so, so they are counted from the raw packets, and a file where one went
  missing is refused.
- Whenever the file is read, every subkey is encrypted to once, which is the only way to learn that rPGP doesn't know its curve.
- A `Seal` that comes too late, in a flow a message starts, is a problem of its own.
- An agent's undo can't take back sealing either.
- **Reviewed before the merge** by a second reader who was given the design and none of the author's reasoning, and asked to break it (Nova's call). It
  found no break in the encryption and no way for plain text to be kept when sealing fails. It found ten other faults, two of them serious: the
  spare key left out in silence, and an agent's guard that counted. Looking again at what mended them it found the guard still had ways round it, so
  the guard now says what is kept instead of what is harmful. Each fault has a test.
- **An agent can't touch a form on a site that seals,** its words and a control's name included. That is the price of the rule, and the sentence that
  refuses says the designer can.
- `secure_delete` and the cut log also clear the sender's copy of an unsealed message, which used to stay in the file. A test holds that.

The brief, as it was written:

`docs/design.md` §27, all of it; gap 17 of `docs/dogfood/quiet-ledger.md`. **Read first:** `crates/serve/src/canary.rs` (a key file of the operator's, looked at again when
it changes), `flow.rs`, `messages.rs`, `store.rs`; `crates/model/src/backend.rs` (`FieldKind`, `NodeKind`, `form_fields`, `unknown_kind`); craft-openpgp's
`PublicKey` and `secret::holds_secret`; rPGP's `MessageBuilder`.

1. **`crates/serve/src/seal.rs`,** with nothing of WebCraft's model in its interface, so it can move to craft-libs:
   - `Recipients::parse(bytes, now)`: refuses a file that holds a secret key, none or over 8 keys, and gives each key's fingerprint, its
     encryption key, when that ends, and why it can't be used if it can't.
   - `Recipients::seal(text, now)`: to every usable key; an error when there is none.
   - `layout(fields)`: the text of §27.3, padded.
   - `pgp` moves from a test dependency of `webcraft-serve` to a dependency, at the version the workspace pins. It is in the lockfile: no new crate.
   - Random numbers from the operating system only. Every call into rPGP is guarded against a panic.
2. **The model:** `NodeKind::Seal { to, fields }`, `FieldKind::Sealed`, what each may be wired to, "what is sealed goes nowhere else" as a check that export and
   `serve` refuse on, and the two words in `unknown_kind`, so an older build says what it is missing.
3. **`serve`:** the lists read at the start and watched; the node in `flow.rs`; a 503 with nothing saved when no key is usable; the warning a month ahead.
   A message's data may be 128 KiB, and so may an event's, since a sealed 64 KiB is about 88 KiB.
4. **The disk:** `secure_delete`, the checkpoints, and the inbox's day.
5. **Export:** JSON Schema, SQL, OpenAPI and AsyncAPI for `Sealed`. **Commands:** the two that only the designer may give. **Status** and its schema.
6. **The Quiet Ledger** seals its tips, on both versions, and its `take_tip` flow stores what it is sent.

**Tests:**
- **The one that matters:** a marked tip is posted, delivered and stored, and the server stopped; the mark is in no file under the data folder, the log
  or the status. It is run with services and without. It must fail on today's code.
- What is sealed opens, with real GnuPG where it is installed and with rPGP always, with each key alone, and says exactly what was sent.
- Keys: revoked, expired, an expired or revoked primary key with a good subkey, an expired subkey with a good newer one, sign-only, RSA 1024, a secret key, nine keys, none, garbage, and a key with a subkey
  another key signed.
- The last key expires while it runs: 503, no row, no outbox row, no `Notify`.
- A value that writes `contact:` on a line of its own stays inside its field. Three lengths in one step give one size.
- Every way of wiring a sealed field elsewhere is refused by name; every way of wiring plain text into a `Sealed` field is refused.

**Don't:** write code that decrypts outside tests, log or return a key's name or address, add a crate, or use a site file to name a key file.
**Stop and say so** if anything about the cryptography is unclear or fails; don't work around it. **Done when:** `just check` passes and C has read every line.

### WC-35c (first part): `webcraft-cli seal check <file>` · C · **done** (2026-12-14)

`docs/design.md` §27.6. For those who make keys with GnuPG: reads a file of public keys as `serve` reads `seal/<list>.pub.asc` at the start, by the
same code (`webcraft_serve::check_seal_keys`, which the status's `sealing` now shares), and prints each key's fingerprint and whether it can be
used and until when, or why not; that one key needs a spare; that none is post-quantum. `--json` prints the status's object for each key. It
exits 0 only when `serve` would start with the file. A secret key, a file that doesn't read whole and a file over 1 MiB are refused with their
sentence. Nothing of a key's name or address is printed. Tests: `apps/webcraft-cli/tests/seal.rs`. **Still WC-35c:** `makeKeys` and
`checkKeys`, so the journalist opens a test message before the form goes live, come with the sidecar's core (WC-37a, #130) and its window
(WC-37b).

### WC-35d: sealing in the editor · C · **done** (2026-12-14)

From `docs/design.md` §27.6; no brief of its own. What was built:

- `sealForm { flow, to }`, one command and one undo step: a Seal node becomes the flow's start and takes every value the form sends
  (followed back through Validate and Value nodes); a Store keeps a required Sealed field `sealed` and no plain one (its other fields
  stop being required); a Send does the same in the message's own flow; a Notify carries the sealed value; every other node loses its
  plain inputs. Validate and If keep theirs, as §27 allows. Refused for a flow no form starts, one no form sends to yet, a bad list
  name, or one that already seals. Open to agents (`webcraft_edit::agent_keeps_sealing` passes), since it seals more and never less.
- The editor: **Seal what this form sends** on a form's properties and on its flow's settings, with the §27.2 sentence and "Not yet
  post-quantum" beside it; Seal in both views' Insert lists; a Seal node's settings (its list of keys, its fields); a padlock glyph
  for a sealed value. Kittests: `crates/ui/tests/sealing.rs`; the command: `crates/edit/tests/seal_form.rs`.

### WC-35b (first part): a sealed value is offered as an `.asc` file · C · **done** (2026-12-14)

From `docs/design.md` §27.6. A page that shows a sealed value, on an item page or in a repeat, writes a link before its text, "Sealed message
(.asc)", whose address is the armoured message itself (`data:application/pgp-encrypted,…`, every byte but a letter or digit
percent-encoded) with `download="<field>-<id>.asc"`. Only an ASCII-armoured message gets one. No new path: whoever may read the page
gets the file, and nobody else, by the gate the page already has. Tests: `crates/export/src/fill.rs`. **Left:** putting sealed tips in a
parcel for the offline machine, which needs WC-37a (#130).

### WC-37a: the parcel, and the sidecar's core · C (cryptography and the checks of what comes back are the strongest model's) · **done** (2026-12-11, brief the same day)

**As built:**
- **Three crates, so the boundaries can be checked:** `webcraft-seal` (the sealing code of WC-35a, moved out of `serve` unchanged, encrypts and never
  decrypts), `webcraft-parcel` (the format, the one table of what each need carries, `make` and `take`; used by the command line) and `webcraft-offline` (making
  keys, opening, writing `out/`; used only by the sidecar). `cargo xtask ci` checks that `webcraft-offline` depends on no network crate, and that the command
  line, `serve`, the editor and `webcraft-parcel` don't depend on `webcraft-offline`: the code that decrypts runs only in the sidecar. It judges every
  target, not only the one it runs on, and scans every source file of the offline crate and its build script for sockets.
- **A check proves each key opened its own test:** each key's test is sealed to it alone and holds a random value; the SHA-256 of that value is in
  the online side's record (`<data>/parcels/<id>.json`), never in the parcel. Each key must answer with its own test's value, and the sidecar sends
  one only from a message that is a test word for word.
- **Reviewed before the merge** by a second reader given the design and none of the author's reasoning (Nova's call). It found nine faults, two serious:
  the check's answer was in the parcel, so anyone could make one up, and `take` believed whatever needs the parcel listed, so new keys could be slipped in
  on the way. Both are mended by the record and by `--accept`.
- **Reviewed again** after the mending, by a fresh reader (Nova's call). It found eleven more, one serious: one test sealed to every key let the main
  key's answer be copied onto the spare's line. Mended by a test for each key. Also mended: a captured tip put in a test's place had its digest sent
  back (now only a test's own value goes back); `--accept` couldn't settle a parcel of two lists; the fingerprints were printed as a command to paste;
  the boundary check saw only Linux dependencies and top-level files; `in/` could be a link; a file could be swapped after it was looked at (now opened
  with `O_NOFOLLOW`); keys that can't be sealed to counted toward the two; two takes could run at once (now a lock file), and renames weren't synced to
  the disk; the answer had two readers (now one).
- **Reviewed a third time** (Nova's call): nothing serious; two moderate faults mended. An older parcel could put back keys a newer one replaced, and
  taking a parcel again put its keys in again: the record now keeps the digest of the keys file each parcel was made over, and which lists went in.
  Two takes for one list could cross: one take at a time in a data folder now, and the lock says which process holds it. Also mended: `make` followed
  a link that led nowhere; fingerprints were still printed whole enough to paste (now four digits at each end); an error after keys went in didn't
  say they had; an answer with carriage returns was read; `--accept` with something that isn't a fingerprint got a confusing sentence; the boundary
  check's unit tests, said to be there, weren't (a script skipped them), and its scan missed `libc::{…}` and running another program.
- **Tests:** each fault above has one, the boundary check's as unit tests in `xtask`, and a FIFO in `in/` is refused without waiting. **Not tested,
  and why:** that a key that can't be sealed to doesn't count toward the two (rPGP can't make an expired key to test with: WC-37f); a file swapped
  in the instant between being looked at and opened (no way to time it in a test; `O_NOFOLLOW` and the handle's own type cover the last part of the
  path); what `parcel take` prints (the command line has no output tests yet).
- **Still open, written down:** `out/`, `in/` and `seal/` are checked to be folders and then used by their paths, so a process running on the same
  machine at that moment could swap a parent folder for a link, on reads as on writes; closing it needs directory handles (`openat`), which std
  doesn't have. The socket scan in the boundary check is a backstop, not a proof: the dependency check is the guard. A take that fails partway
  through several lists leaves the lists before it in place, each whole with the old file kept, and says so; the record knows they are in.
- **Not built yet:** the parcel's JSON Schema in `docs/schema/` (with WC-37b, when the sidecar reads it), and `seal check <file>` (WC-35c).

The brief, as it was written:

`docs/design.md` §28.2 to §28.4. No window yet: that is WC-37b.

1. **The format:** `parcel.json` (`format: "webcraft-parcel"`, `version: 1`, site, made, needs), as types in a new crate `crates/parcel`
   (`webcraft-parcel`, no network code, no async), with its JSON Schema published like the others (`docs/schema/`). Caps: 64 needs, 16 MiB a
   parcel, 4 MiB a file, names of files as page slugs are, no folder but `in/` and `out/`, no link followed.
2. **The needs** of §28.3, each with a rule for what it may bring in and what may come back, both kept in one table in the crate, so the sidecar and
   `parcel take` can't disagree.
3. **The core of the sidecar,** as a library in that crate: `makeKeys` (rPGP, version 4 Ed25519 with a Curve25519 subkey, passphrase-protected),
   `checkKeys`, writing `out/` by the table and nothing else. Opening reads compressed messages too, as GnuPG writes them.
4. **`webcraft-cli parcel make <site> --data <dir> --need <kind>[=<list>]…`** and **`parcel take <folder> --data <dir>`**. `take` installs keys into
   `seal/<list>.pub.asc` only after `Recipients::parse` (§27) accepts them, keeping the file it replaces as `<list>.pub.asc.old`, and says what it did.

**Tests:** a parcel made, worked by the core, taken back, and a site sealing to the new keys, whose test message the core opens; every way of putting a
secret key or anything else in `out/` refused by `take`; hostile `parcel.json` (unknown need, caps, paths with `..`, links); GnuPG opens a message to the
keys the core made, and the core opens one GnuPG sealed. **Don't:** add a network crate anywhere in `webcraft-parcel`'s tree; CI checks it.
**Done when:** `just check` passes and C has read every line.

### WC-37b: the sidecar's window · C · **done** (2026-12-14)

**As built:**
- **`apps/webcraft-offline`** (`webcraft-offline-app`, binary `webcraft-offline [<parcel>]`): eframe and egui with AccessKit, one screen at a time.
  Open a parcel (typed, given on the command line, or one of the `*.parcel` folders found on the sticks under `/media/<user>` and
  `/run/media/<user>`), the list of its needs, each need's steps, and a last screen that says what is in `out/`, in words, before the stick goes.
  The window is a library (`Sidecar::ui`) so kittests drive it; `main.rs` only opens it.
- **Every step says what it is for before it asks for anything.** `makeKeys` in five: what the two keys are, that each has its own passphrase to
  write down, that a lost passphrase loses everything sealed, that they aren't post-quantum, and where the key in use is kept; the key in use (made,
  or a GnuPG export read with `import_key`); the spare, to a folder on its own stick; the spare read back from that stick and unlocked whole with its
  passphrase typed again; the two fingerprints in groups of four, as `parcel take` shows them, then `make_keys`. `checkKeys`: what a check is, then
  each key found in the keys' folder by its fingerprint or pointed to (the spare), unlocked, or said not to be here (answered not opened), then
  `check_keys` and each key's answer in words.
- **Where secret keys go** (`store.rs`): `<list>.<fingerprint>.secret.asc`, the armoured secret part as it is protected, created new with mode 0600 in
  a folder made 0700, never written over. A folder in the parcel is refused, for the key in use and the spare alike. One on the same disk as the
  parcel, or a spare on the same disk as the key in use, is said and needs a tick ("the parcel was copied onto it"), since a test or a copied parcel
  can't be told from the real thing by the disk alone. Suggested: `~/Persistent/WebCraft Offline keys` on Tails, else `~/WebCraft Offline keys`.
- **The network check** (`network.rs`): `/sys/class/net`, each interface's `flags` and `operstate`; up, not loopback, and not `down`, `dormant`,
  `lowerlayerdown` or `notpresent` counts as online (a tunnel says `unknown`, and counts). Said at the start and on every screen; on a step that
  touches a secret the step's button waits until the person ticks that they'll go on, and is asked again when another interface comes up. Off Linux it
  says it can't tell. Never refuses.
- **The core gained `import_key` and `public_of`** (`crates/offline/src/import.rs`): a key read and unlocked whole by `read_secret`, armoured again
  from what was read. Passphrases in the window are wiped (`zeroize`, already in the tree through rPGP) when let go, and cleared once used.
- **`cargo xtask ci`** now checks the window as it does the core: no network crate in its tree on the six desktop targets, no socket in any of its
  files. Its tree on the web target isn't judged, since it is never built for it (eframe carries tokio there through `wasm-bindgen-futures`).
  **On Linux the tree holds `zbus`:** AccessKit talks to the screen reader over the session's D-Bus (AT-SPI), a local socket and not the network.
  It is the price of the screen reader, which §28.1 asks for.
- **Larger text and high contrast** are buttons at the top; egui's own zoom keys work too.
- **Tests** (`apps/webcraft-offline/tests/window.rs`, kittest with the accessibility check on): parcels made with `make`, keys made by the window,
  taken back with `take` and `--accept` of the fingerprints the window showed, a site sealing to them and the kept key opening it; a check with the key
  in use found and the spare pointed to, believed by `take`; a key skipped; another key's file refused; the network read from fake lists and the
  button waiting; passphrases that differ, one shared with the spare, and the parcel as a keys' folder, all refused; a GnuPG export used; focus and
  the status line on each screen. `crates/offline/tests/import.rs` for the core.

**Still open:**
- No file chooser: folders and files are typed or picked from what is found on the sticks. A native dialog would bring a D-Bus portal client on
  Linux; worth weighing with WC-37e.
- The renderer is wgpu, as the editor's. Whether Tails without a GPU draws it is WC-37e's to find out.
- The parcel's JSON Schema in `docs/schema/` still waits: the window reads `parcel.json` through `Manifest::read`, as `take` does.
- A screen reader has not been tried on it; the tests read the tree.


### WC-37c: sealed tips read on the offline machine (`openTips`) · C (cryptography and the checks of what comes back are the strongest model's) · **done** (2026-12-17)

From `docs/design.md` §28.3 and §28.6. **As built:** `webcraft-cli parcel make --need open-tips=LIST:COLLECTION.FIELD[:before=ID]` puts 256
sealed values of a sealed field in a parcel, newest first or older than `ID` (`serve::admin::sealed_values`, from the service that owns the
collection; only a sealed field, only messages sealed by their packets, only those sealed to the list's keys). The sidecar opens them with either of the list's keys, shows them one at a time, saves any as a plain file outside the parcel only, and
writes back `<list>.read.txt`: the ids the person chose to say they read, or nothing. `parcel take` believes only ids of tips its record says it
carried. Tests: `crates/offline/tests/parcel.rs` (the whole round, forged answers, saving refused into the parcel),
`apps/webcraft-offline/tests/window.rs` (the step by keyboard and accessibility tree), `crates/serve/tests/sealing.rs` (real tips from a running
server, one service and split), `apps/webcraft-cli/tests/parcel.rs`. **Left:** reading tips in the editor is not planned: they are read offline.
Reviewed by a separate agent at Nova's word (2026-12-17): eleven findings, none serious, all mended; what stays (best-effort wiping, a
256-bit channel the person chooses, tips not authenticated) is said in §28.6.
### #17a: translations, the wiring · C · **built** (2026-12-14, held for Nova's review after the Dec 16 deploy)

`docs/design.md` §31.4, first slice. `tr()` now looks the English text up in craft-i18n (`crates/ui/src/i18n.rs`), with the catalogs
`crates/ui/build.rs` embeds from `CRAFT_I18N_DIR` (none when it is unset, so every build today is English only), and the language chosen
in Preferences (**Language**: "Same as the system", then each offered language by its own name) is kept as `Prefs.language` by both builds.
No language but English is offered yet (`OFFERED` is empty). Tests: `crates/ui/tests/preferences.rs` (the box, the change, the saved
default), the unit test in `i18n.rs`, and the strings test as before. **Since #17b2** the catalogs are `locales/<language>/webcraft.tsv` in this
repository, so every build has them and no CI file changes. **Left:** #17c (whole sentences); the words `webcraft-catalogue` makes (a rating, its
age), which are English only.

### #17b: translations, the translator's tools · C · **built** (2026-12-14; #17b2 2026-12-27)

`docs/design.md` §31.3. `webcraft-cli strings` prints every English string the editor shows as a `webcraft.tsv` to fill in, and
`webcraft-cli strings --compare FILE [--json]` says which rows are gone, which strings are missing and which lines can't be read
(`crates/strings`, a new crate whose `build.rs` reads the list from `crates/ui/src`). Tests: the unit tests in `crates/strings`,
`apps/webcraft-cli/tests/strings.rs`, and a new check in `crates/ui/tests/strings.rs` that the list misses nothing. **#17b2:** Try
a translation file… in Preferences reads a `.tsv` while the editor runs and shows it, with the rows that can't show by line, saving
nothing; `tc(context, …)` gives a word with two meanings two rows; the guide's "Translating WebCraft". Tests: `crates/ui/tests/translation.rs`.

### #17c: translations, whole sentences · C · **started** (2026-12-14; merged 2026-12-16)

`docs/design.md` §31.2. `tf()` writes one sentence with placeholders where `format!` joined `tr()` pieces, and
`crates/ui/tests/strings.rs` holds a per-file count of the joins left (`PIECED`), which may only go down. `files_area.rs` is moved, and
`problems.rs` (2026-12-16, all 14); 110 joins are left in 24 files (`publish.rs`, `control.rs` and `publish/status.rs` have the
most). **Left:** those files, one or a few to a pull
request, and counts through `trn` with `webcraft-strings` listing their `@plural` rows.

### WC-20a: editing text in the browser, the edit build · C · **built** (2026-12-14, held for Nova's review after the Dec 16 deploy)

`docs/design.md` §33. `webcraft_export::edit_build`: the live export plus `data-wce-path` and `tabindex="0"` on each element whose words are
its own (and that holds no element), `data-wce-page` on `<body>`, and the layer, `edit/edit.css` and `edit/edit.js`. Tests:
`crates/export/tests/edit.rs` (the paths are the model's, the build without its marks is the live export byte for byte, an element that
holds elements isn't offered, hostile words stay text, the onion profile refuses it, the layer never touches HTML) and one in
`tests/mirrors.rs` (paths are the whole design's). **Left:** WC-20b (the loopback server and `SetText`), WC-20c (the View menu item), and
the "Change this in WebCraft" outline on islands, page code and form values.

### WC-20b: editing text in the browser, the server and the commands · C · **built** (2026-12-14, held for Nova's review after the Dec 16 deploy)

`docs/design.md` §33. `crates/live` (`webcraft-live`): a `std::net` server on `127.0.0.1` at a free port, one request a connection, everything
under a random 128-bit token; `Host` must be this address, a change must be a JSON POST from this `Origin`, bodies at most 64 KiB, no CORS,
`no-store` and `webcraft-serve`'s `PAGE_CSP`. `crates/ui/src/live_edit.rs` (feature `live-edit`, desktop only): `App::start_live_edit`,
`stop_live_edit`, `live_edit_address`, `live_edit_step`; a change is checked against the document's version and applied as `SetText` through
`App::apply`, grouped with the next change of the same element. Tests: `crates/live/tests/server.rs` (11, over a real socket: a rebinding
`Host`, a foreign `Origin`, a body too large, a wrong token, a stale version) and `crates/ui/tests/live_edit.rs` (6: one undo step, 409 on a
stale version or a missing element, another page leaves the editor's page and selection, the browser follows editor changes, it stops with
the site). **Left:** WC-20c (the View menu item, opening the browser, Stop, the status line; driven by hand on the laptop), serving pictures
and other site files, and the "Change this in WebCraft" outline.

### WC-20c: editing text in the browser, in the editor · C · **built** (2026-12-14, held for Nova's review after the Dec 16 deploy)

`docs/design.md` §33. View > Edit in browser: starts the server, opens the open page with `Files::open_link`, says where in the status
line (the port, never the token), and stops when chosen again or when the browser can't be opened. Test: `crates/ui/tests/live_edit.rs`
(the item, the address opened once, the status line, stopping). **Left:** driving it by hand on the laptop (the cloud session has no
browser), pictures in the edit build, and the "Change this in WebCraft" outline.

### WC-36: catalogue parts for cryptography and identity · **first group built** (2026-12-30, `docs/design.md` §48), in five parts

From Nova, 2026-12-11: sealing and identity are for general users and developers as much as for journalists. The design settles the five questions that this brief had. `ROADMAP.md` has the parts that come after the
first group. The five briefs below are in Simplified Technical English. Do them in this order. Each is one pull request, and a second reader examines it before the merge.

**For each brief:** the checks and the cryptography stay in `crates/serve`. The part works with no script and under the onion profile. The entry has `protects`, `doesNotProtect` and `evidence`. `cargo xtask rate <id>`
makes its record. Kittests operate each new control with the keyboard. No password, code, hash or name goes into a log.

#### WC-36a: the served part, sign-in and sign-up · **done**

1. **Model:** `Tag::Served { part: ServedPart }` with `signIn` and `signUp`, and the rules of §48.1. A file with one is version 2 or more. `unsealing` counts a part as a form.
2. **Writer:** `crates/export/src/served.rs` changes data into lines of HTML: sentences, a form with its fields and errors, links, and a code that is shown one time. `fill::PageFill` gets the parts of a page by path.
3. **Serve:** the plain pages use the writer. A form that comes from a page goes back to that page (§48.2). All errors in one pass, with the name and the code kept (§48.3). An old token gives a new form, not a dead
   end. `turn_away` and the links go to the site's own page when there is one. On `closed` and `invite` sites, examine the code before the name.
4. **Catalogue:** `protects`, `doesNotProtect`, `evidence`; the entries `sign-in` and `sign-up`; the fixture server sends the cookie that `serve` sends.
5. **Editor:** Insert has the parts, the canvas shows an example of the part, and Properties says in words what the part protects.

**Tests:** a hostile name comes back as text only; a password never comes back; a page name that is not a page of the site changes nothing; the page's access rule applies to the answer; the onion profile; an old token.

#### WC-36b: the recovery code · **done**

`recover`, `password` and `recoveryCode`. `recoveryCode` asks for the password and then shows a new code one time. A code can be used one time, also when two requests come at the same moment (one `UPDATE` that names the
old hash). The guess limit of the name applies. **Tests:** two requests at the same time; the old code after a new one; a session that is not a local account.

#### WC-36c: the list of sessions · **done**

`sessions`. A form names a session by a value that is not its hash and that is useful only to the same person. One button ends one session, and one ends all others. Dates are in the language and the time zone of the
site, as days only. **Tests:** a value of a different person's session; the session that asks; a session that ended.

**Left from the reviews:** the words of the parts are in English on a site in each language, as the words of all pages that `serve` writes are. A list of sessions has a day in the language of the site in an English sentence.
Translate these words with the site's language (WCAG 3.1.2).

#### WC-36d: the sealed form · **done**

`sealed` and `sealedKeys`. They read which list the forms of their page are sealed to, and the state of its keys from `sealing.rs` at each request. If no key can be used, the part says that the form is closed and that nothing
is kept. The export refuses the part on a page where a form sends something that is not sealed. It is in the tipline sample, in place of the words that said the same thing. **Tests:** two keys, one ended key, no
usable key, a key file with a name in it (the name is not on the page).

**Left from the review:** two services on different machines can use one list name for different keys. The page could then show the keys of the machine that draws it, not those of the machine that seals. Say nothing about
the keys if a different service has the flow. Also, a flow that keeps who the person is cannot have the part at all. The part could say "This site also keeps who you are" in place of that.

#### WC-36e: the canary · **done**

`canary`. It reads the state from `canary.rs`, which also makes the status: no file, correct and recent, correct and too old, not confirmed. The words say that the same site makes this statement, and how to examine the file.
**Tests:** each state, and the last second of the days at the limit (`canaryDays`).

### #85a: island scripts, the setting and the hashes · C · **built** (2026-12-14, held for Nova's review after the Dec 16 deploy)

`docs/design.md` §29.3, first slice. `Site.islandScripts` (`blocked`, the default and left out of the file, or `hashed`) and
`setIslandScripts`, open to agents and the designer's while handed over. `webcraft_export::island_scripts` reads each page's HTML islands as
the plain export writes them and gives the `sha256-…` source of each inline script that runs, and once per island what won't (a script by a
full address, an event-handler attribute, a `javascript:` address); `island_script_hashes(site, page)` is one page's sources. A page past 32
different scripts is `Problem::TooManyIslandScripts` when the setting is on. Nothing serves the hashes yet. Tests:
`crates/export/tests/island_scripts.rs` (the drift test), `crates/edit/tests/island_scripts.rs`. **Left:** #85b (`serve`), #85c (the editor).

### #85b: island scripts under `serve`'s page policy · C · **built** (2026-12-14, held for Nova's review after the Dec 16 deploy)

`docs/design.md` §29.3, second slice, stacked on #85a. With `hashed`, a page's answer carries the site's policy with that page's script
hashes added to `script-src`, and no other answer names them; a page past 32 is refused at start by name; start says how many scripts may run,
or how many are blocked, and each thing that still won't run by page and island; the status document gains `site.island_scripts` (`allowed`,
`blocked`). Onion sites are unchanged. Tests: `crates/serve/tests/island_scripts.rs`. **Left:** #85c (the editor).

### #85c: island scripts in the editor · C · **built** (2026-12-14, held for Nova's review after the Dec 16 deploy)

`docs/design.md` §29.3, last slice, stacked on #85b. Site settings has "Let island scripts run when served", a check box with the sentence
from §29.1, greyed out under the onion profile with the reason. An HTML island's inspector says how many of its inline scripts will run when
served, or that the setting blocks them, and each kind of thing that won't run, never quoting the code
(`webcraft_export::island_summary`). Tests: `crates/ui/tests/island_scripts.rs` and the unit test in `crates/ui/src/island.rs`. #85 is
done once the three are merged.

### WC-22e1: alerts' conditions and their state · C · **built** (2026-12-14, held for Nova's review after the Dec 16 deploy)

`docs/design.md` §30.3, first slice. `crates/serve/src/alerts.rs`: a `Reading` of the counts in a status document, a `Checker` that is
called once a minute and says which of the nine lines of §30.1 started, are still crossed after 6 hours (a day for the canary) or cleared,
in fixed sentences around ids, counts and times, and a `Cap` of 10 alerts an hour per channel. Nothing calls it yet and nothing is sent.
Tests: the unit tests in the module, with a clock and counts set by the test. **Left:** WC-22e2 (the channels), WC-22e3 (the guide).

### WC-22e2: alerts' channels · C · **built** (2026-12-14, held for Nova's review after the Dec 16 deploy)

`docs/design.md` §30.3, second slice. `crates/serve/src/channels.rs`: `--data/alerts.toml` (ntfy, ntfy_token_file, mail, db_alert_mb),
the topic's address rules (https, or http to this machine; under `--onion` an `.onion` host or this machine), the token file's mode check
and re-read, ntfy over `ureq` with a 10 s limit and no redirect followed, the mail channel as a file in the mail folder, the minute's check
on a task of its own, a second try then a count of the failure, `alerts` in status, and `serve --alerts-test`. One start line names the ntfy
host and whether mail is on; none when there is no `alerts.toml`. Tests: `crates/serve/tests/alerts.rs` against a stand-in ntfy server on
a loopback port (the token in the header and nowhere in logs, errors or status; a 0644 token file refused; a redirect not followed and
counted failed after its second try; a refused token; no file, nothing said), the module's unit tests, and
`apps/webcraft-cli/tests/alerts.rs`. **Left:** WC-22e3 (the guide). Not tried against a real ntfy server.

### WC-22e3: the alerts guide · C · **done** (2026-12-14, held for Nova's review after the Dec 16 deploy)

`docs/design.md` §30.3, last slice. `docs/status.md` gains "Alerts": setting up `alerts.toml` with an ntfy example, the token file,
`--alerts-test`, the nine lines in a table, example sentences, how often alerts come, status's `alerts`, and what an alert never says.
`docs/guide/serving.md` points to it. WC-22e (issue #68) is built once #174, #175 and this are merged.

### WC-34b (first part): "Shown on" in Properties, and which version you see · C · **done** (2026-12-14)

Items 2 and 3 of the brief below.

- **Shown on:** Properties has the group only when the site has mirrors: a check box for the site ("The site") and for each mirror (its
  name and id, or its id), all ticked when the element names none. Every box ticked is written as an empty list; the last ticked box is
  disabled, its tip saying why. Changes go through `setShownOn`.
- **Which version you see:** a Version box beside the canvas width, only when the site has mirrors: "Everything" (as before) or one version.
  The canvas lays out that version's own plain site (`Site::version`) and puts each box's path back as one in the whole design
  (`Site::path_in_all`), so selecting and editing work as for any element; the Code area writes it with `export_version_with_map`, new in
  `webcraft-export`, whose map also has the whole design's paths. The Layers tree keeps every element; one the version doesn't show, or
  inside one, ends its name with "(not shown here)". Not in the file.

Tests: `crates/ui/tests/mirrors.rs`, `crates/export/tests/mirrors.rs`. **Left:** item 1 (the Mirrors group in Site settings) and item 4
(the Export dialog).

### WC-34b (second part): the Mirrors group in Site settings · C · **done** (2026-12-14)

Item 1 of the brief below. Under Profile: a radio group of the mirrors ("Mirror: " and its name and id, or its id), **Add a mirror** (the
first free id of `mirror`, `mirror-2` and on; no profile; the site's sign-in), and for the chosen mirror its **Mirror id** and **Mirror name**
fields (an empty name is the site's), a **Mirror profile choice** with the profile's rules in words, and a **Mirror sign-in** choice: "the
site's" or "its own". Its own list has each way's label, kind (a combo box) and Remove, and **Add a way to sign in** (accounts on the
version, or n3xu5 when it has those); an OpenID issuer is shown, and changed with `editMirror` for now. **Remove this mirror** shows the
refusal under it when an element is shown only there. Each change is one `editMirror`, `addMirror` or `removeMirror`.

Tests: `crates/ui/tests/mirrors.rs`. **Left:** item 4 (the Export dialog).

### WC-34b (third part): which version the Export dialog writes · C · **done** (2026-12-14)

Item 4 of the brief below, which is then all done. The Export dialog's first step has **Write this version:**, only when the site has mirrors:
"The site" (chosen to start with) or a mirror. The folder export, writing into a project and a review draft then write that version's own plain
site (`Site::version`), so nothing only another version shows is in the files. A kittest exports both and looks for a mirror-only sentence.

### WC-34b: mirrors in the editor · Sonnet (reviewed by the strongest model) · **done** (2026-12-14, in three parts above; brief C, 2026-12-11)

`docs/design.md` §26.3, on WC-34a's commands. The canvas shows every version's elements together until this is built.

1. **Site settings** gets a Mirrors group: a list, Add a mirror, and for the chosen one its id, name, profile (the Profile group's choices and its
   rules in words) and sign-in ("The site's", or its own, edited as Backend › Sign-in edits providers). Remove says why when it is refused.
2. **Properties** gets "Shown on" for an element, only when the site has mirrors: a check box for the site and for each mirror, all on by
   default. All on is written as an empty list. The last one can't be switched off.
3. **Which version you see:** a choice beside the canvas width, "Everything" (as now) or one version. The canvas and the Code area then show that
   version; the layer tree keeps every element, with the ones left out said to be ("not shown here"), never by colour alone.
4. **Export dialog:** which version to write, when there are mirrors.

**Don't:** change the model, or add text for each mirror. **Tests:** kittests for each, by keyboard, with roles, names and announcements. **Done when:**
`just check` passes.

### WC-33: Astro layouts with a renamed or defaulted prop · any · **done** (2026-12-14, brief C, 2026-12-11)

The importer follows an Astro layout whose code is `const { title } = Astro.props;`. A layout that renames the prop (`const { title: heading }
= Astro.props;`) isn't followed: the page opens as one piece of code. Nothing is lost, but nothing can be edited on the canvas either, and the
report says only "kept as code".

1. Follow a layout that renames its title prop.
2. When a layout isn't followed, say why in the report: it holds code of its own, a prop stands somewhere other than alone in `<title>`, it has
   no `<slot />`, or the tag gives it code or a prop it doesn't take.

**Read first:** `crates/import/src/project.rs` (the Astro layout), `crates/import/tests/astro_projects.rs`. **Tests:** a layout for each reason, and the
renamed prop with a string and with a `const`. **Done when:** `just check` passes.

**Done:** `const { title: heading } = Astro.props;` with `<title>{heading}</title>` is followed; the tag still says `title`, and a tag that
gives `heading` gives a prop the layout doesn't take. A layout that isn't followed adds one line to the report, "its layout: it wasn't
followed, so the page stays code: …", with the reason: its props are taken with a default or a type, its markup isn't a plain document, a
prop stands somewhere other than alone in `<title>` (in the title beside text, or in the body), it has no `<slot />` or more than one, it
holds code of its own, or the tag gives it code, a name the page doesn't set as text, or a prop it doesn't take. A prop with a default
is still code: following it would need the default in the site. Tests: `crates/import/tests/astro_projects.rs`.

### WC-13: the backend · design (`docs/design.md` §11.4)

WC-13a forms in the model; 13b the backend as data, with OpenAPI and JSON Schema out (its data model
designed by the strongest model first); 13c `webcraft serve` (axum and SQLite through sqlx, as
n3xu5 does); 13d the node graph's design. Briefed in turn.
---

### WC-09: reading FigCraft documents · waiting on the maintainers

See `docs/design.md` §6. Nothing to do until they answer how a candidate app may use FigCraft's
model.

## WC-37f: keys that expire (open)

- **Now:** keys the sidecar makes don't expire, because rPGP's key builder can't set an expiry (checked 0.21.0, 0.22.1 and main, 2026-12-11; no
  upstream issue). The workaround is `rotateKeys`, on the schedule the guide gives.
- **Fix:** an upstream rPGP pull request adding an expiry option to `SecretKeyParamsBuilder`, written into the primary key's self-signature and each
  subkey's binding signature as a key expiration time subpacket, with tests that GnuPG and Sequoia read it. It goes up only with Nova's go. Once it is
  released, pin that rPGP, make sidecar keys expire after two years, and warn the operator when a list's key has under ninety days left.
- **Not to do:** re-sign keys with hand-built signatures in our own code. That is a second way of making keys, and cryptography that belongs upstream.

## Found while the guide was rewritten (open, 2026-12-31)

- **Behind a reverse proxy, all visitors share one limit on posts.** `serve` counts by the address of the connection, and that is the proxy. So one visitor can
  block all others. **Fix:** a setting that names the proxy that `serve` trusts, and then the address from its header. Without the setting, `serve` must
  ignore the header, because a visitor can write any address in it. `docs/guide/serving.md` tells the operator to set a limit in the proxy until then.
- **`messages.wait_seconds` has no effect.** Only `crates/serve/src/limits.rs` has the key. The real time is the fixed 7 days in the code for messages.
  **Fix:** use the key, with 7 days as its default, or remove it.
- **A canary that is gone gives a wrong "cleared" alert.** If the operator removes a stale canary, the alert says "the canary is fresh and verifies"
  (`crates/serve/src/alerts.rs`: a missing file counts as `Canary::Fine`). There is also no alert when the file goes away. **Fix:** a state of its own for
  "missing after it was there", with a sentence that says so.

## WC-50: the parts of n3xu5, for each site · **designed** (2026-12-31, [`n3xu5-parts.md`](n3xu5-parts.md))

Nova wants each part of n3xu5 to be a component, or something that a person can build with WebCraft. The design has the map of all parts, the gaps (G-0 to G-6) and the order.
The first brief is the calendar: WC-50a in n3xu5-rs, then WC-50b to WC-50d here. It starts after the n3xu5 update of 2027-01-06.
