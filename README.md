# WebCraft

**Design a website the way you'd lay out a poster, and get clean code you own.** WebCraft is a visual editor for web pages and the
backends behind them. You arrange real HTML elements on a canvas, connect forms to flows you build from blocks or nodes, and run it
all with one command, or export plain HTML and CSS, or a project for the framework you already use.

![The WebCraft editor with a site open: pages on the left, the canvas in the middle, properties on the right, and the code below.](docs/images/editor.jpg)

> **Alpha.** WebCraft is early, and it's for people who like trying things before they're finished. Sites you make are yours and keep
> working, but expect gaps and changes. Please don't run anything important on it yet. Tell us what breaks:
> [issues](https://github.com/n3xu5-art/webcraft/issues).

## What it makes

| You want | WebCraft gives you | Today |
|---|---|---|
| A homepage, a portfolio, a zine | Pages laid out on a canvas, with breakpoints, a light and dark theme, and accessible markup by default | Works |
| The same site in your framework | An Eleventy, Hugo, Jekyll, Astro, askama, Zola, React, Solid, Vue, Svelte or Web Components project, optionally with Tailwind | Works |
| Forms that do something | Collections and flows built as blocks or nodes, run by `webcraft-cli serve` with SQLite | Works |
| Members and roles | Sign-in with n3xu5, Google, GitHub (coming) or any OpenID provider, or accounts kept by the site itself, and pages only some people see | Works |
| A site that must work over Tor | The onion profile: no script, nothing from other sites, a signed canary, and limits per Tor circuit | Works |
| A site bigger than one server | Services that talk by signed messages, exported with a `Containerfile` and `compose.yaml` | Works |
| Pages that show data (a blog list, an inbox) | Repeats and item pages filled by `serve` | Works; making them in the editor is coming next |
| Anything the blocks can't do | Your own nodes as sandboxed WebAssembly components | Being built |

Everything WebCraft writes is standard: HTML and CSS, OpenAPI and JSON Schema, AsyncAPI, SQL migrations, CloudEvents, and OCI and
Compose files. You can leave WebCraft at any time and keep what you made.

## Install

### Download

Builds are on the [releases page](https://github.com/n3xu5-art/webcraft/releases); if there are none there yet, build from source (below).
The ones named "nightly" are the newest code, built every night and tried by no one: read [what that means for your files](docs/nightly.md) first.
Each release has a `.dmg` for macOS (Apple silicon and Intel in one), a `.AppImage`, a `.flatpak` and a `.tar.gz` for Linux (x86_64 and aarch64), a `.zip`
for Windows (x64 and arm64), and a `.zip` of the web build, with `SHA256SUMS.txt` beside them. Each desktop download holds the editor,
`webcraft`, and the command line, `webcraft-cli`.

**The alpha's builds are unsigned.** Your system will warn you the first time, because nobody has vouched for the file with a paid
certificate. Check the download against `SHA256SUMS.txt`. Releases after 0.1.0-alpha.1 also carry GitHub's proof that this repository's
release workflow built the file: with [GitHub's command line](https://cli.github.com), run `gh attestation verify <file> -R n3xu5-art/webcraft`. Then:

- **macOS:** drag WebCraft to Applications and open it once. macOS refuses; choose **Done**. Then, in System Settings, Privacy & Security,
  scroll down and choose **Open Anyway**. On macOS 14 or older you can Control-click WebCraft and choose **Open** instead.
- **Windows:** unzip it, run `webcraft.exe`. If SmartScreen says "Windows protected your PC", choose **More info**, then **Run anyway**.
- **Linux:** `chmod +x webcraft-*.AppImage` and run it, or unpack the `.tar.gz` and run `bin/webcraft`. For a `.flatpak`, see
  [`docs/flatpak.md`](docs/flatpak.md).

### Build from source

Or build it yourself, with Rust 1.98 or newer:

```sh
git clone https://github.com/n3xu5-art/webcraft
cd webcraft
cargo run --release -p webcraft          # the editor
cargo install --path apps/webcraft-cli   # the command line, as webcraft-cli
```

A browser version runs from `apps/webcraft-web` with [Trunk](https://trunkrs.dev) (`trunk serve`). It is a preview: it can't
open folders, add picture files, publish or run agents, and it isn't yet usable with a screen reader (the browser build's canvas has no accessibility
tree; see `docs/upstream/egui-web-accesskit.md`). The page says so, and the desktop app does all of it.

## Five minutes with it

1. Open the editor and choose **File › Open…**, then a site from `docs/examples/`, or start with the empty page it opens on.
2. In **Layers**, pick the heading. Type new words in **Properties**, and watch the canvas and the **Code** panel change.
3. **Site › Add page…** adds a page. **Insert** adds elements inside, or after, what you've picked.
4. **View › Backend** shows the site's collections and flows. Pick a flow to see it as **Blocks** or as **Nodes**.
5. **File › Export…** writes the site as files, or `webcraft-cli serve site.webcraft` runs it at `http://127.0.0.1:8080`.

Everything works by keyboard, and every change can be undone. The **Problems** panel says what to fix before a site is ready,
including accessibility.

## The guide

Start at the [guide index](docs/guide/index.md). The pages:

- [Getting started](docs/guide/getting-started.md): the window, open and save, your first edit, export
- [Pages and the canvas](docs/guide/pages-and-canvas.md): pages, Insert, editing text, handles, breakpoints
- [Styles](docs/guide/styles.md): colours, light and dark, type, presets
- [Forms](docs/guide/forms.md): building a form and sending it to a flow
- [The backend](docs/guide/backend.md): collections, flows, blocks and nodes, services
- [Sign-in and roles](docs/guide/sign-in.md): providers, roles, and who sees what
- [The onion profile](docs/guide/onion.md): a site fit for Tor
- [Publishing](docs/guide/publishing.md): hosts, drafts, review notes, handing a site over
- [Exporting](docs/guide/exporting.md): plain files, frameworks, writing into an existing project, components, and Tailwind
- [Running a site with `serve`](docs/guide/serving.md): the backend, sign-in, the onion profile, services and containers
- [The command line](docs/guide/command-line.md): exporting, checking, applying commands, importing, and the schemas
- [Working with an agent](docs/guide/agents.md): letting an AI agent edit the site you have open, with your permission
- [Keeping a site up with Claude](docs/guides/claude-desktop.md): for someone looking after a site a designer handed over

How WebCraft is designed, and why, is in [`docs/design.md`](docs/design.md). What's planned is in [`ROADMAP.md`](ROADMAP.md), and
[`docs/alpha.md`](docs/alpha.md) is what the first alpha still needs.

## Helping

WebCraft takes outside contributions. [`CONTRIBUTING.md`](CONTRIBUTING.md) says how, and issues labelled
[`brief`](https://github.com/n3xu5-art/webcraft/labels/brief) and
[`good first`](https://github.com/n3xu5-art/webcraft/labels/good%20first) are ready to take. Claim one in a comment first. WebCraft is
a candidate for the [ArtCraft](https://github.com/storytold) suite and follows its house rules ([`AGENTS.md`](AGENTS.md)).

To check a change the way CI does:

```sh
cargo xtask ci
```

## Licence

MIT or Apache-2.0, at your option.
