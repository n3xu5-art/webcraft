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

### WC-06: turning a freely drawn layout into flow, stacks and grids · design

The hardest piece (`docs/design.md` §3). Given children with positions and sizes, propose a stack
(one row or column, with gap and alignment), a grid, or nesting, and say when it can't tell.
Needs a written algorithm with worked examples and tests from hand-drawn layouts before any code.
Works on the model's own types plus positions, so it doesn't wait on §6 of the design.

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
