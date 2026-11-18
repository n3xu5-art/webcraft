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

### WC-04: `webcraft export` on the command line · any · **done** (`c6fb11c`, item 3 in `4e3826b`)

**May change:** new `apps/webcraft-cli/` (add `"apps/*"` to the workspace members), workspace
`Cargo.toml`.

**Crates allowed:** `clap = { version = "4", features = ["derive"] }` (the suite's convention,
craft-contrib RFC-0012).

1. A binary `webcraft` with one subcommand: `webcraft export <SITE.webcraft> <OUT_DIR>`, which
   reads with `webcraft_model::file::from_json` and writes with `webcraft_export::write_to`.
2. Errors print one line to stderr, `webcraft: <error>`, and exit 1. No panics. (As built: a
   usage mistake, such as a missing argument, keeps clap's own message and exit code 2.)
3. After writing, print one line per file written, then any `check` problems (WC-01) prefixed
   `warning: `.

**Tests:** `apps/webcraft-cli/tests/cli.rs` runs the built binary (`env!("CARGO_BIN_EXE_webcraft")`)
on a saved slice site into a folder under `std::env::temp_dir()` and compares the files with the
golden files; a missing input file exits 1 with one line on stderr.

**Done when:** `cargo xtask ci` passes.

---

### WC-05: design tokens as CSS custom properties · design, then any

Colours and sizes chosen once and reused (the suite's "variables") should be written as
`:root { --name: value; }` and used as `var(--name)`. Needs a decision first: where tokens live in
the model (`Site.tokens`?), how an element refers to one, and how modes (light/dark) map to
`@media (prefers-color-scheme)`. Write that into `docs/design.md`, then split into an *any* brief.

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

### WC-07: the editor shell · design

An egui window with the shared craft-libs shell (`craft-ui`, `craft-window`, `craft-menu`,
`craft-keymap`), a layer tree, a properties panel for tag, alt, link, layout and size, a canvas
showing the page at a breakpoint's width, and the code view (read-only HTML and CSS of the
selection). Accessibility rules in `AGENTS.md` apply from the first control. Needs its own design
note: which shell crates at which craft-libs revision, and how the canvas renders (the suite's
renderers are in app crates; see §6 of the design).

---

### WC-08: an HTML and CSS reader in craft-libs · design · upstream

Opening existing pages (and the later live-site editing) needs a DOM and CSS reader. It belongs
in `storytold/craft-libs` beside `craft-html`'s tokenizer, proposed there first (house rule 16).

---

### WC-09: reading FigCraft documents · waiting on the maintainers

See `docs/design.md` §6. Nothing to do until they answer how a candidate app may use FigCraft's
model.
