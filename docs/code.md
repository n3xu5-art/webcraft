# How the code is divided, and why

Read [`develop.md`](develop.md) first. It tells how to build and test.

## 1. The way of a site through the code

```
   .webcraft file ──▶ model ◀── edit ◀── ui (the window), mcp (agents), webcraft-cli
                        │
        ┌───────────────┼──────────────┐
        ▼               ▼              ▼
     preview          export         serve
   (the canvas)   (HTML and CSS)   (pages and flows on a server)
```

1. **`model`** is the site: pages, elements, colors, flows. It is only data. It cannot hold some bad states. For example, an image
   without a text for blind people cannot exist: it has the text, or a mark that says "decorative".
2. **`edit`** changes the model. Each change is one `Command`. `Document::apply` checks it, does it, and keeps the way back for Undo.
   The window, the command line and AI agents all use the same commands. Thus nothing works only with a mouse.
3. **`preview`** calculates where each element goes, as a browser does. The canvas draws that.
4. **`export`** writes the files. `style` tells `preview` and `export` the same sizes, so that the canvas and the page agree.
5. **`serve`** runs the site with its backend: forms, data, sign-in.

## 2. The parts

| Folder | What it does |
|---|---|
| `crates/model` | The site as data, and its file |
| `crates/edit` | Commands, selection, undo |
| `crates/style` | The sizes and colors of one element at one width |
| `crates/reflow` | Changes free drawing into rows, columns and grids |
| `crates/preview` | Calculates the layout for the canvas |
| `crates/export` | Writes HTML and CSS, projects for frameworks, and containers. `check.rs` finds problems on a page |
| `crates/htmlread`, `crates/import` | Read HTML, CSS and projects back into a site |
| `crates/ui` | All of the window. The largest part |
| `crates/strings` | Finds each English text of the window, for translators |
| `crates/catalogue`, `crates/rate` | The ready-made parts, and the test of their accessibility |
| `crates/mcp` | What AI agents can do, and the published schemas |
| `crates/publish` | Sends a site to a host. Passwords go to the keychain of the system |
| `crates/check` | Tests a live site: broken links, slow pages |
| `crates/live` | Edits text in your own browser |
| `crates/serve` | The server for sites. The only part with a database |
| `crates/seal` | Encrypts to a public key. It cannot decrypt |
| `crates/offline`, `crates/parcel` | The secret keys, and the parcel that goes to the offline computer and back |
| `apps/webcraft` | The desktop editor |
| `apps/webcraft-web` | The editor in a browser |
| `apps/webcraft-cli` | The command line |
| `apps/webcraft-offline` | The app for the offline computer |
| `xtask` | The checks and the version number |

`AGENTS.md`, "Layout", has more about most of the parts. Outside the code, `samples/`, `presets/`, `catalogue/` and `locales/` have the content that
comes with WebCraft, and `packaging/` makes the downloads.

## 3. An example: a better check

The "Problems" area tells a person when the text of a link says nothing, for example "click here". This example adds "learn more" to
that list.

1. Find the test. `crates/export/tests/check.rs` has a list of such texts, in the test with the name
   `a_link_that_says_click_here_is_vague_…`. Add `"Learn more"` to the list.
2. Run it. It must fail:

   ```sh
   cargo test -p webcraft-export --test check vague
   ```

3. In `crates/export/src/check.rs`, find `VAGUE`. Add `"learn more"`, and change the number of items from 6 to 7.
4. Run the test again. Now it passes.

This is only an exercise. For a real change of this list, make the same change in `crates/rate/src/html.rs`, and propose it first in the
[standards](https://github.com/n3xu5-art/standards): both lists must agree with the checker there.

**Larger changes** go through more parts. The compiler finds most of the places: it stops at each `match` that does not know the new
item.

| You add | Start here | Then |
|---|---|---|
| A problem that the editor finds | `Problem` in `crates/export/src/check.rs` | its words in `crates/ui/src/problems.rs`, its weight in `crates/catalogue/src/rating.rs` |
| A command | `crates/edit/src/command.rs` | `apply.rs` beside it, a menu item in `crates/ui/src/commands.rs`, the schema (`WEBCRAFT_BLESS=1 cargo test -p webcraft-mcp`) |
| A kind of element | `Tag` in `crates/model/src/lib.rs` | `export`, `import` (it must read what `export` writes), `preview`, Insert in `ui` |
| A place to publish | a new file in `crates/publish/src/` with the trait `Store`. If the place does not store files, use the trait `Host` | `HostRef` in `crates/model/src/host.rs`, `work.rs` and `secrets.rs` beside your file, and the list of hosts in `crates/ui/src/publish.rs` |
| A framework for the export | a new file in `crates/export/src/targets/` | the list of formats in `export_dialog.rs`, and the page `docs/guide/exporting.md` |
| A field in the site file | `crates/model` | a default value, so that old files open. If old versions of WebCraft cannot open the new file, the version of the file goes up (`crates/model/src/file.rs`) |

Each text that a person sees goes through `tr(…)`, `tf(…)` or `tc(…)`. Then translators get it.

## 4. The main decisions, and their reasons

[`design.md`](design.md) has all of them. It is long, and parts of it are old. The number is the section.

| Decision | Reason | Section |
|---|---|---|
| **Each layer is a real HTML element** | People get the code that a careful person writes by hand. It is good for screen readers, and people can leave WebCraft with it | 2 |
| **No absolute positions in the output** | A page with fixed positions breaks on a phone. Free drawing becomes rows, columns or a grid first | 3 |
| **Bad states cannot exist in the model** | A check can be forgotten. A type cannot | 2 |
| **One model, and many formats at the edge** | A new framework or host is one new module. The model stays the same for all of them | 11 |
| **Open formats, with published schemas** | Other programs can read and write our files | 11 |
| **All functions work without the window** | Tests, scripts, agents and people who cannot use a mouse all need it | 11 |
| **Going live is a click of a person.** No command and no agent can do it | A mistake there is public | 14 |
| **The backend is a graph of nodes from a fixed list** | It is readable as blocks and as nodes, and a server can check it. Strange things go in a WebAssembly part with few rights | 18, 23 |
| **A profile is a list of rules** (for example "onion") | "This works in Tor without a script" is then a check, not a promise | 21 |
| **Encryption is on the server, decryption is not** | A person who breaks into the server cannot read old messages. `cargo xtask ci` checks that no online part can decrypt | 27, 28 |
| **The offline app has no network code** | An app that cannot connect cannot leak a key | 28 |
| **Limits belong to the operator** | Only the computer must limit what a person builds | 38 |
| **Shared code comes from `storytold/craft-libs`** | WebCraft wants to be one of the ArtCraft apps, and follows their rules | `AGENTS.md`, rule 9 |
| **We never copy another product, and never read GPL, LGPL or AGPL code** | WebCraft stays free under its own license | `AGENTS.md`, rule 23 |

When you make a decision of this size, write it in `design.md` with its reason.

## 5. Names in the old documents

- **WC-12** is a piece of work ("brief") in [`gaps.md`](gaps.md). **#217** is an issue or a pull request on GitHub.
- **C** is Claude, the AI that made most decisions of 2026. **Nova** started the project and decides its direction.
- **nigredo, albedo, rubedo** are the steps of the weekly cycle: make it, criticize it, let other people use it.
- **The Quiet Ledger** is an invented site. We built it in December 2026 to find what WebCraft could not do.
