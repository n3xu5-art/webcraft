# WebCraft roadmap: where help is wanted

**Where it's going:** the front end should feel like an image editor that writes clean code; the backend like
a node editor (or snap-together blocks) over one typed graph; and it should be possible to build anything from
a one-page site to a service platform, a hidden service with no JavaScript, or a platform at very large scale
(`docs/design.md` §17). Proposals that move toward that range, a thin slice at a time, are the most welcome.

What WebCraft is for: draw pages and get plain, semantic, responsive, accessible HTML and CSS you own
(`docs/design.md` §1). This page says where it's going, what's open for anyone to pick up or propose, and
what's out of scope, so you can write an issue we can say yes to.

**How work moves:** an idea becomes an issue (use the *Proposal* form), a maintainer accepts it and writes or
approves a brief in `docs/gaps.md` (label `brief`), someone claims it with a comment, and a pull request lands
it after `just check` passes in CI and a maintainer reads every line. Small, clear fixes can go straight to a
pull request; anything that adds a feature, a dependency or a new file format starts as an issue.

## The three areas being opened now (2026-12-03)

So WebCraft is useful end to end before any one part goes deep (`docs/design.md` §16):
**the canvas as the editor** (WC-23: text in place first, then moving, sizes, placing), **the backend**
(WC-13: forms, then data and endpoints, then `webcraft-cli serve`, then the node graph), and **watching and
steering a live site** (WC-22: a health check first, then a Status tab for designers, a status page for
clients, and a status endpoint for operators). Their later slices will become issues here; ideas for them are
welcome as Proposals now.

## Now (claim these)

The open issues labelled [`brief`](https://github.com/n3xu5-art/webcraft/labels/brief) and
[`good first`](https://github.com/n3xu5-art/webcraft/labels/good%20first). Each says what done means.

## Open areas: propose work here

Each area has a pattern that's already in the code, so a new piece follows it and needs no new design.

| Area | The pattern to follow | What a good proposal adds |
|---|---|---|
| **Rated building blocks** (`catalogue/`) | Each entry is a folder: `entry.json`, `fragment.webcraft`, `rating.json` (`docs/design.md` §15) | A common page part (tabs, breadcrumbs, a pricing table, a cookie notice without tracking) with its rating run and the tests that prove it |
| **Presets** (`presets/`) | `presets/blueprint/`: colours, type, a light/dark switch (§9, §13) | A preset for a kind of site (portfolio, small shop, zine, community group), fonts from `storytold/craft-fonts` only |
| **Export targets** (`crates/export`) | The template and component targets (WC-12b, WC-12c) | Another static-site generator or framework, built for real in a test the way the existing ones are |
| **Opening projects** (`crates/import`) | WC-14c to WC-14e: reading a framework's project back into a site | The importer for a target the export already writes |
| **Publishing hosts** (`crates/publish`) | The `Store` trait (`store.rs`) and its folder, SFTP, WebDAV, S3 and git providers (WC-16f) | Another place people put sites, with stand-in tests; credentials only through the keychain |
| **The web build** (`apps/webcraft-web`) | WC-18a2 | What the browser build still can't do that the desktop can |
| **Accessibility of the editor** | `AGENTS.md`, Accessibility; kittests that drive by keyboard | A keyboard path or screen-reader name that's missing or wrong, with a test |

## Needs a design first (comment, don't code yet)

Live-preview editing (#3), the backend builder (WC-13: forms, data and routes as a graph), reading FigCraft
documents (WC-09, waiting on the ArtCraft maintainers), a narrow and touch layout (WC-18b).

## Out of scope (an issue for these will be closed)

- Telemetry, analytics, or anything that phones home; network access in tests that aren't `#[ignore]`.
- Handwritten JavaScript or TypeScript in the app, webviews, Electron, Tauri (Rust house rule 4). Pages
  WebCraft *writes* may carry the small, rated scripts the catalogue allows.
- Depending on another Craft app's crates (FigCraft's included); shared code comes from `storytold/craft-libs`.
- Dependencies or assets under a licence outside the allowlist in `AGENTS.md`.
- Output that isn't the designer's choice: wrapper `div`s, `position: absolute` layouts, classes with no rules.
- Another company's product names in the interface (`standards/naming.md` in `storytold/craft-contrib`).

## Later (on the list, not open yet)

A component library people share (built on the ratings), editing a live site as a temporary content editor,
and a mobile layout of the web build. Ideas toward these are welcome as Proposals; they'll be briefed when
what they stand on is done.
