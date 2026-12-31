# WebCraft

**Make a website as you make a poster, and get clean code that belongs to you.** WebCraft is a visual editor for web pages, and for the
backends behind them. You put real HTML elements on a canvas. You connect forms to flows, which you build from blocks or nodes. Then
you run all of it with one command, or export plain HTML and CSS, or export a project for the framework that you use.

![The WebCraft editor with a site open: pages on the left, the canvas in the middle, properties on the right, and the code below.](docs/images/editor.jpg)

> **Alpha.** WebCraft is new, and it is for people who like to try unfinished things. The sites that you make are yours and continue
> to work, but some functions are not there yet, and others will change. Do not run an important site on it now. If something does not
> work, tell us in the [issues](https://github.com/n3xu5-art/webcraft/issues).
>
> AI agents write most of WebCraft's code, and a person decides what goes in. You can help with an AI tool or without one.

## What it makes

| You want | WebCraft gives you | Today |
|---|---|---|
| A homepage, a portfolio, a zine | Pages on a canvas, with breakpoints, a light and a dark theme, and accessible markup | Works |
| The same site in your framework | A project for Eleventy, Hugo, Jekyll, Astro, askama, Zola, React, Solid, Vue, Svelte or Web Components, with Tailwind if you want it | Works |
| Forms that do something | Collections and flows from blocks or nodes. `webcraft-cli serve` runs them with SQLite | Works |
| Members and roles | Sign-in with n3xu5, Google or any OpenID provider, or accounts of the site itself. Some pages are only for some people | Works. Sign-in with GitHub does not run yet |
| A site that must work over Tor | The onion profile: no script, nothing from other sites, a signed canary, and limits for each Tor circuit | Works |
| A site that is too large for one server | Services that send signed messages to each other, with a `Containerfile` and a `compose.yaml` | Works |
| Pages that show data, such as the list of a blog | Rows and item pages that `serve` fills | Works |
| Something that the blocks cannot do | Your own nodes, as WebAssembly components in a sandbox | We build it now |

Everything that WebCraft writes has a standard form: HTML and CSS, OpenAPI and JSON Schema, AsyncAPI, SQL migrations, CloudEvents, OCI and
Compose files. You can stop using WebCraft at any time and keep what you made.

## Install

### Download

The downloads are on the [releases page](https://github.com/n3xu5-art/webcraft/releases). The versions with the name "nightly" have the
newest code. GitHub builds them each night, and no person tried them. Read [what that means for your files](docs/nightly.md) first.

| System | File |
|---|---|
| macOS, Apple silicon and Intel | `.dmg` |
| Linux, x86_64 and aarch64 | `.AppImage`, `.flatpak` or `.tar.gz` |
| Windows, x64 and arm64 | `-portable.zip` |
| A web server, for the browser version | the `.zip` that starts with `webcraft-web-` |

Each download for a desktop has the editor, `webcraft`, and the command line, `webcraft-cli`.

**The files of the alpha have no paid signature.** Thus your system shows a warning the first time. Compare your file with
`SHA256SUMS.txt`, which is beside it. Releases after 0.1.0-alpha.1 also have a proof from GitHub that the release workflow of this repository
built the file. To check it, use [GitHub's command line](https://cli.github.com): `gh attestation verify <file> -R n3xu5-art/webcraft`. Then:

- **macOS:** move WebCraft to Applications and open it one time. macOS refuses. Select **Done**. In System Settings, open Privacy &
  Security, go down, and select **Open Anyway**. On macOS 14 or older, you can Control-click WebCraft and select **Open**.
- **Windows:** unzip the file and run `webcraft.exe`. If SmartScreen says "Windows protected your PC", select **More info**, then **Run anyway**.
- **Linux:** run `chmod +x webcraft-*.AppImage`, then open the file. As an alternative, unpack the `.tar.gz` and run `bin/webcraft`. For a
  `.flatpak`, read [`docs/flatpak.md`](docs/flatpak.md).

### Build it from the code

You need Rust 1.98 or newer. On Linux, you also need some system packages: [`docs/develop.md`](docs/develop.md) lists them.

```sh
git clone https://github.com/n3xu5-art/webcraft
cd webcraft
cargo run --release -p webcraft          # the editor
cargo install --path apps/webcraft-cli   # the command line, as webcraft-cli
```

There is a version for the browser too, in `apps/webcraft-web`. It is a preview. It cannot open folders, add picture files, publish or run
agents. A person with a screen reader cannot use it yet, because its canvas gives no information to the screen reader
([more](docs/upstream/egui-web-accesskit.md)). The desktop app does all of this.

## Five minutes with it

1. Open the editor and select **File › Open…**, then a site from `docs/examples/`. Or start with the empty page.
2. In **Layers**, select the heading. Type new words in **Properties**, and look at the canvas and the **Code** panel.
3. **Site › Add page…** adds a page. **Insert** adds elements in the element that you selected, or after it.
4. **View › Backend** shows the collections and flows of the site. Select a flow to see it as **Blocks** or as **Nodes**.
5. **File › Export…** writes the site as files. `webcraft-cli serve site.webcraft` runs it at `http://127.0.0.1:8080`.

You can do everything with the keyboard, and undo each change. The **Problems** panel says what to correct before a site is ready. It
checks accessibility too.

## The guide

[The guide](docs/guide/index.md) has one page for each thing that you do. Start with [Getting started](docs/guide/getting-started.md).

## For developers

- [`docs/develop.md`](docs/develop.md): set up a computer, run, test, change and release WebCraft
- [`docs/code.md`](docs/code.md): the parts of the code, and the reasons for them
- [`docs/design.md`](docs/design.md): the full design
- [`ROADMAP.md`](ROADMAP.md): what comes next. [`docs/alpha.md`](docs/alpha.md): what the first alpha still needs
- [`CONTRIBUTING.md`](CONTRIBUTING.md): how to help. Issues with the label
  [`good first issue`](https://github.com/n3xu5-art/webcraft/labels/good%20first%20issue) or
  [`help wanted`](https://github.com/n3xu5-art/webcraft/labels/help%20wanted) are ready for you. Write a comment there before you start
- [Your first change](docs/first-change.md): from the download to your first merged change

WebCraft wants to become a part of the [ArtCraft](https://github.com/storytold) suite, and follows its house rules ([`AGENTS.md`](AGENTS.md)).

## License

MIT or Apache-2.0, as you choose.
