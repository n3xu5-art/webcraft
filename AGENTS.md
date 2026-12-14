<!-- craft-house-rules:start core source=f845d663f0a5d26a5cfd08854ad387d23bd9a037 (copied by hand; regenerate with the house-rules tool if this repository is adopted) -->
## House rules

These apply in every Craft repository. A later rule may be stricter, not weaker. The source is `standards/house-rules-core.md` in `storytold/craft-contrib`. Propose changes there, not in a copy.

1. **A person is accountable.** Whoever runs an agent answers for what it opens and for its review comments.
2. **Check, then claim.** Before writing code, read the issue comments, search pull requests for `#N` and the keywords, and check recent commits on `main`. Comment on the issue first. Release a claim you will not finish.
3. **Verify, don't guess.** Open a definition before using it. Confirm the cause in the code, even when someone names a location.
4. **Keep fixes narrow and tested.** Fix what the issue describes, where the bug is. Add a test that fails without the fix.
5. **Review the diff before opening a pull request.** Identifiers exist as used, the test fails without the fix, nothing unrelated changed, and the description is true.
6. **Look for a better pull request.** If another fixes the same thing, close yours when it is better or equal, and say why.
7. **Report only what ran.** Say what you tested and what you could not run. Without a local build or test, say so and rely on CI before marking ready.
8. **`main` changes through a pull request.** Do not push to it. Branch protection enforces this. There is no exception.
9. **Stop and ask only about** licensing outside the allowlist, publishing, releases, a new remote, secrets, spending money, destructive git, and anything else hard to undo. Otherwise keep working. `plan/` is a gitignored notebook, not rules. Without it, do not ask for it and do not stop.
10. **Keep secrets and personal details out** of the repository, logs and requests.
11. **CI stays shared.** Workflows call `storytold/craft-common-actions`. Do not change CI in a feature or fix pull request. If CI cannot cover a change, open an issue there.
12. **Guards say why.** A check that looks removable says what it prevents. Read that before changing it.
13. **Instructions must be readable by everyone.** No notes about one machine, and no links to files a reader cannot open. `craftrules` is retired. Do not link to it.
14. **Keep pull requests moving.** Concurrent pull requests are fine; unanswered actionable feedback is not. Respond in 7 days, a reminder at 14, closure eligible at 30, from when an actionable request waits on the author. Suggestions and unconfirmed bot findings do not start the clock. A fix, explanation or agreed plan resets it; unrelated activity does not. Waiting on a reviewer or maintainer pauses it and does not count against the author. A maintainer decides closure; it is never automatic. Reuse search results, do not poll, and stop at a rate limit.
15. **No agent attribution.** A pull request does not say an agent wrote it. A repository rule may not require that.
16. **Shared libraries first for Craft apps.** Before adding or changing reusable file-format, codec, protocol or UI code, check `storytold/craft-libs` and relevant open pull requests. Reuse its public APIs or extend the appropriate shared library instead of duplicating an implementation in an app. Keep app-specific policy and model mapping local; preserve behavior, security and resource limits, attribution, layering and regression coverage. Document API gaps and maintainer-approved exceptions rather than silently dropping behavior. This does not authorize dependencies on sibling application crates or override existing platform, licensing or dependency-source requirements.
<!-- craft-house-rules:end -->
<!-- craft-house-rules:start rust source=f845d663f0a5d26a5cfd08854ad387d23bd9a037 -->
## Rust Craft repositories

These apply to native Craft apps and to shared Rust libraries. Select them by repository type. A repository that merely contains some Rust does not take this block. Rules later in a repository's file may be stricter, but not weaker. The source is `standards/house-rules-rust.md` in [storytold/craft-contrib](https://github.com/storytold/craft-contrib).

1. **Never crash.** Non-test code does not panic and has no `unsafe`, except where the repository file names an exception. Return errors, treat input as hostile, and bound recursion and allocations. New production crate roots copy the `deny` attribute from an existing crate: `clippy::unwrap_used`, `clippy::expect_used`, `clippy::panic`, `clippy::unimplemented`, `clippy::todo`, `clippy::unreachable`. Every crash fix comes with a test that panicked before the fix.
2. **Clean room.** Learn from observed behaviour and public specifications. Do not copy another product's code, assets, strings or artwork. Check a dependency's licence before adding it.
3. **Assets and fonts.** Every asset is original or suitably licensed, and is recorded in `ATTRIBUTION.md` in the same change. Font files live in [storytold/craft-fonts](https://github.com/storytold/craft-fonts), not in the app repository.
4. **Rust only for native Craft apps.** No handwritten JavaScript or TypeScript, and no Tauri, Electron or webview shell, in those apps. Shared tooling follows its documented technical scope and maintainer-approved exceptions. Craft PR Review's existing Tauri and TypeScript UI is one such exception. It does not relax this rule for native apps. Preserve any existing web build.
5. **Time goes through `chrono`.** Do not hand-roll calendar conversion. For dates beyond what `chrono` can represent, follow [standards/time.md](https://github.com/storytold/craft-contrib/blob/main/standards/time.md).
6. **Contributor credits.** Add or edit only your own person's entry in `contributors/people.toml`, and only after asking them. Never guess a name or hand-edit `contributors.json`.

## Licence allowlist

Dependencies and assets use SPDX identifiers. An expression is allowed when every identifier is in this list. A repository may name a shorter list. It may not add an identifier here by editing its own copy of these rules.

- `ISC`
- `MIT`
- `BSD-2-Clause`
- `BSD-3-Clause`
- `Apache-2.0`
- `Unicode-3.0`
- `OFL-1.1`
- `Ubuntu-font-1.0`
- `Bitstream-Vera`
- `CC0-1.0`
- `CC-BY-4.0`
- `CC-BY-SA-4.0`
- `Zlib`
- `BSL-1.0`
- `0BSD`
- `Unlicense`
- `IJG`
- `NCSA`
- `CDLA-Permissive-2.0`
- `Apache-2.0 WITH LLVM-exception`
- `LicenseRef-Public-Domain`

`MPL-2.0` is allowed for third-party dependencies used unmodified; vendoring, patching or copying its code needs a maintainer's approval. `MPL-2.0+` counts as `MPL-2.0`.

`LicenseRef-Storyteller-Trademark` is not in this list. It covers Storyteller brand marks only, where a repository already says so.
<!-- craft-house-rules:end -->
<!-- craft-house-rules:start accessibility source=f845d663f0a5d26a5cfd08854ad387d23bd9a037 -->
## Accessibility

These apply to native Craft apps and to shared libraries that draw interface. The source is `standards/house-rules-accessibility.md` in `storytold/craft-contrib`. The full rules are [standards/accessibility.md](https://github.com/storytold/craft-contrib/blob/main/standards/accessibility.md).

People use the apps with screen readers, braille displays, magnifiers, high contrast, large text, voice control or only a keyboard. They reach the interface only through its AccessKit tree, keyboard focus and colours. A UI change is not done until it works for them. The bar is WCAG 2.2 AA as applied to software.

1. **Design first.** Name the pattern (menu, tab list, toolbar, tree, grid, list, dialog, slider, canvas) and follow its keyboard model and roles from the WAI-ARIA Authoring Practices Guide and the platform's guidelines. Observe how the reference app exposes it with Accessibility Insights, Accessibility Inspector or Accerciser.
2. **Keyboard.** Every action works from the keyboard, in visual order, with no trap. Esc closes and returns focus. Alt or F10 and F6 behave as on the platform. Move egui's focus (`request_focus`), never only a highlight.
3. **Semantics.** Every control has a role, a translated name that starts with its visible label, and its state and value. Shortcuts and access keys are set on the node, in the current platform's form. A drawn surface publishes nodes for its content, with caret, selection and correct editability.
4. **Feedback.** Announce changes away from focus through a live region.
5. **Seeing.** Contrast at least 4.5:1 for text and 3:1 for controls and focus, in both themes. Never colour alone. Follow the system's high contrast, text size and reduced motion settings.
6. **Pointer.** Anything done by dragging can be done without dragging.
7. **Check the tree, not only the screenshot.** Each new or changed control, dialog or keyboard path gets a kittest test that drives it by keyboard and asserts roles, names, states, focus and announcements. If the helpers do not exist yet, say so in the pull request. Keep `with_accessibility_check` on and CI's platform checks green. With `ui.screenshot`, also read the accessibility tree.
8. **Rule out known failures:** focus left in the document behind a menu, ribbon or KeyTips; editable surfaces reported read-only; dialogs that do not take or return focus, or leave controls behind them reachable; painted rows with no node; identical names; another platform's shortcut text in a name; silent state changes; drag-only actions.
9. **Be honest in the pull request.** Its Accessibility section says what the tests and the tree cover. Tree tests never prove "works with screen readers". Ask for `needs screen reader test` only for an accessibility fix or accessibility logic of its own, and never hold a pull request back for that test.
<!-- craft-house-rules:end -->

# WebCraft: instructions for agents

WebCraft is a clean-room, pure-Rust visual web design app: you draw pages and get plain, semantic,
responsive, accessible HTML and CSS files that you own. It is a candidate Craft app, not yet
accepted; see `docs/design.md` for the plan and the open questions put to the ArtCraft maintainers.

## Start every session here

1. Read `docs/design.md` (what the MVP is) and `docs/gaps.md` (the ranked work, as briefs).
2. Run `cargo xtask ci` (or `just check`, the same thing) before and after a change. It runs
   `cargo fmt --check`, `cargo clippy -D warnings` and every test.
3. Unless you're given a task, take the first brief in `docs/gaps.md`.

## Layout

| Crate | What |
|---|---|
| `crates/model` (`webcraft-model`) | The site as WebCraft edits it: pages, real elements, layout, breakpoints. Plain data. |
| `crates/export` (`webcraft-export`) | Writes a site as one HTML file per page and one `style.css`. Golden files in `tests/golden/`. |
| `crates/htmlread` (`webcraft-htmlread`) | An element tree from HTML (tag soup, implicit closes, capped). With a stylesheet reader and cascade over it (`css`). Written to move into craft-html as its `tree` and `css` features; see `docs/upstream/craft-html-tree-and-css.md`. |
| `crates/import` (`webcraft-import`) | Reads HTML files and a stylesheet into a site and lists what the model can't hold (`import`, `ImportReport`). Layout and sizes come back through `export::read_decls` and `style::unresolve`, the inverses of what export writes; a property test exports a site and reads it back. |
| `crates/catalogue` (`webcraft-catalogue`) | The rated catalogue as the editor, the CLI and the agent tools read it: the entries of `catalogue/` and their records embedded at build time, the structural signature, `rate_page`/`rate_site`, and the words of a rating. No browser or network code. |
| `crates/edit` (`webcraft-edit`) | The document being edited: the site, the open page, the selection, commands (`Command`, also JSON data) and undo. `Document::apply` judges every command. |
| `crates/publish` (`webcraft-publish`) | Publishing: the `Host` trait, a folder provider and a Cloudflare provider (with its Worker). The only crate that does network and keychain work; secrets only through `craft-suite-account`. `Approve` (go live, put back) is named only by the editor window. |
| `crates/mcp` (`webcraft-mcp`) | What agents are told: the JSON Schemas of a command and of a `.webcraft` file, built with `craft-mcp-server`'s helpers and published in `docs/schema/` (bless with `WEBCRAFT_BLESS=1 cargo test -p webcraft-mcp`). The MCP server comes in WC-11b. |
| `crates/check` (`webcraft-check`) | A live site's health (WC-22a, `webcraft-cli check <url>`): finds pages (sitemap, else links, at most 500), fetches them one at a time with `robots.txt` obeyed, reports status, time, size, `main` and title, broken links and images; its JSON schema is `docs/schema/webcraft-site-check.schema.json` (built in `webcraft-mcp`). Network code, so it sits with `webcraft-publish` as the only crates that do any. Certificate expiry is "not available": `ureq` doesn't hand the certificate back. `webcraft-publish` runs it on its worker for the Status tab (`Request::Check`, WC-22b). |
| `crates/serve` (`webcraft-serve`) | `webcraft-cli serve` (WC-13c): serves a site's pages and runs its backend flows on axum and SQLite (sqlx), against the export's own schema and migration. The only crate, with the CLI through it, that depends on the HTTP server and the database; never in the web build. Outbox files for `Notify`; no request value or address in a log. `--onion` (WC-25b, `proxy.rs`): Tor's PROXY v1 line read by hand before axum, rate limit per circuit, no circuit id or address logged. The operator's signed canary and mirrors list (WC-25c, `canary.rs`): `canary.txt.asc`, `mirrors.txt.asc` and `operator.pub.asc` in the data folder, served byte for byte, checked only by craft-libs' OpenPGP crate; WebCraft never holds a secret key. Local accounts (WC-25d, `local.rs`): name and password forms under `/_webcraft/auth/local/`, Argon2id, a recovery code kept as its SHA-256, codes from `people add` and `people invite` (`admin.rs`); never log a password, code, hash or failed name. Sealing (WC-35a, `seal.rs`, `sealing.rs`): what a `Seal` node takes is encrypted to the operator's OpenPGP keys before the flow writes anything; no code here decrypts, and a change to `seal.rs` is written or read line by line by the strongest model. |
| `crates/seal` (`webcraft-seal`) | Sealing (WC-35a): encrypting to the operator's OpenPGP keys and judging a file of them. Encrypts, never decrypts. Changes are written or read line by line by the strongest model. |
| `crates/parcel` (`webcraft-parcel`) | The parcel for the offline machine (§28): its format, the one table of what each need may bring in and send back, and `make` and `take` for the command line. No decryption. |
| `crates/offline` (`webcraft-offline`) | The sidecar's core (§28): makes and holds secret keys, opens what was sealed. **No network code, and nothing online depends on it**; `cargo xtask ci` checks both. |
| `apps/webcraft` | The desktop editor; its binary is `webcraft`. |
| `apps/webcraft-offline` (`webcraft-offline-app`) | WebCraft Offline, the sidecar's window (§28, WC-37b); its binary is `webcraft-offline`. Opens a parcel and walks each need a step at a time; keeps secret keys outside the parcel (`store.rs`); says when the machine is online (`network.rs`, reading `/sys/class/net`, no sockets). **No network code**: `cargo xtask ci` checks its tree on the desktop targets and every source file. |
| `apps/webcraft-cli` | The command line; its binary is `webcraft-cli`: `export`, `check` (a site file, or a live site's address), `apply`, `import`, `schema`, `serve`. |
| `xtask` | `cargo xtask ci`, the gate. |

## Rules for this repository (stricter than, never weaker than, the blocks above)

- **Don't depend on another Craft app's crates** (FigCraft's included). Shared code comes from
  `storytold/craft-libs`. Reading FigCraft documents waits on the maintainers' answer about how;
  `docs/design.md` §6 has the options. Until then nothing here names a FigCraft crate.
- **The output is the product.** Every element in the HTML is one the designer chose. No wrapper
  `div`s, no `position: absolute`, no class on an element without rules, one class for identical
  rules. A change to the output updates `crates/export/tests/golden/` (bless with
  `WEBCRAFT_BLESS=1 cargo test -p webcraft-export`) and the diff is read before committing.
- **Accessible by construction.** An image can't exist without alt text or being marked
  decorative; a link can't exist without a target. Keep invalid states unrepresentable in the
  model rather than checking for them later.
- **Hostile input.** Designs come from files people send. Refuse unsafe link schemes, bad page
  names, non-numbers and over-deep trees with an `ExportError`; never panic.
- **Names users see** follow `standards/naming.md` in `storytold/craft-contrib`: no other
  company's product names in the interface, only factual format statements ("opens .html files").
- No new crates without saying why in the commit; check craft-libs first (rule 16).
