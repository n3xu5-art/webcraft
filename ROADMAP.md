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

**Next: the first alpha** (`docs/alpha.md`): the dogfood run's small fixes, a README and user guide for people, tooltips and a tutorial, and downloadable builds.

## Where things stand (2026-12-09)

WebCraft now works end to end in each of the three areas opened on 12-03 (`docs/design.md` §16):

- **The canvas is the editor:** text in place, moving, and sizes and spacing handles.
- **The backend is built in the editor:** collections and flows in the Backend area, with a block view and a
  node view of each flow. `webcraft-cli serve` runs it.
- **Live sites can be watched:** the health check (`webcraft-cli check <url>`), the Status tab, the client's
  status page, and an operator status listener on `serve`.

Next is **tier 3** (§17.2, §20): sign-in through OpenID Connect providers, roles, and pages and flows for
signed-in people (WC-24). After that came the onion profile (§21, done). Next is **tier 5** (§22): one site as several services, with messages between them that don't get lost, and AsyncAPI, OpenAPI, SQL and OCI out.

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
| **Backend nodes** (`crates/model/src/backend.rs`, `crates/serve`) | The node library of §18.3: a kind in the model, its checks, its export (OpenAPI, SQL), its run in `serve`, its block and node drawing | A node a common site needs (sort a list, count rows, format a date, a page of results), with a test in each layer |
| **Operator tools** (`crates/serve`, `docs/status.md`) | The status listener (WC-22d) | Something an operator needs to keep a served site healthy, without tracking visitors (#68 alerts, #69 the Status tab reading it) |
| **Accessibility of the editor** | `AGENTS.md`, Accessibility; kittests that drive by keyboard | A keyboard path or screen-reader name that's missing or wrong, with a test |

## Designed: slices to claim

A narrow-screen menu, carousels and an events calendar (#206, `docs/design.md` §36.6); math, LaTeX pages, a sitemap, feeds and
OPML (#203, §37.7). Comment on the issue to claim a slice; a briefed issue follows for each.

Sample sites from one page to a platform (`samples/`), and what a CRM still needs: changing and removing rows, rows that link to each
other, a board, search and CSV (#217, `docs/design.md` §39.7).

The editor on a phone and with a finger (WC-18b1 to WC-18b5, `docs/editor.md` §13.8).

## Needs a design first (comment, don't code yet)

Live-preview editing (#3), sign-in and roles (WC-24, `docs/design.md` §20: the slices are taken by the maintainers; ideas welcome), the onion profile (#28), reading FigCraft
documents (WC-09, waiting on the ArtCraft maintainers).

## Out of scope (an issue for these will be closed)

- Telemetry, analytics, or anything that phones home; network access in tests that aren't `#[ignore]`.
- Handwritten JavaScript or TypeScript in the app, webviews, Electron, Tauri (Rust house rule 4). Pages
  WebCraft *writes* may carry the small, rated scripts the catalogue allows.
- Depending on another Craft app's crates (FigCraft's included); shared code comes from `storytold/craft-libs`.
- Dependencies or assets under a licence outside the allowlist in `AGENTS.md`.
- Output that isn't the designer's choice: wrapper `div`s, `position: absolute` layouts, classes with no rules.
- Another company's product names in the interface (`standards/naming.md` in `storytold/craft-contrib`).

## Later (on the list, not open yet)

**Parts for cryptography and identity, rated like every other part** (Nova, 2026-12-11). Sealing (`docs/design.md` §27) began with a journalist's
tipline, and the need is everyone's: a clinic's intake form, a job application, a club's member list, a developer's security contact, anyone
signing in. These are the screens people most often get wrong and most often lock disabled people out of, so they belong in the catalogue,
each with its accessibility and security rating (§15):
- **Identity:** signing in and making an account, a passkey, a one-time code, a recovery code shown once, the list of places you're signed in,
  leaving for good;
- **Cryptography:** a form that says it is sealed and to whom, comparing a key's fingerprint, offering a public key, checking a signature or a
  signed file, the state of a canary;
- **Consent:** what a site asks for, what it keeps and until when.

A rating says a part can be used by everyone and contacts no one it doesn't name. It **doesn't say the cryptography is right**, so each of these also
says in a sentence what it protects against and what it doesn't. The parts work with any provider and any key. n3xu5 is one provider that will
offer the services behind them, beside the others and never required. WC-36 in `docs/gaps.md` is the design.

**Crypto nodes, and guided setup for anything sensitive** (Nova, 2026-12-10; see `docs/dogfood/quiet-ledger.md` gap 23). People will
want nodes for cryptocurrency:
- accepting a payment, with a fresh address per order;
- watching for it;
- escrow states and release;
- refunds;
- verifying a signature.

Monero comes first, since it fits the privacy and onion sites WebCraft is aimed at. Other chains follow as the same node shapes over
other wallets.

These need **guided setup**: a step-by-step assistant for anything that holds a secret. It is the sidecar (`docs/design.md` §28): a small
app for the offline machine, which a parcel of needs is carried to and only public material comes back from.
- What it covers:
  - a wallet, and its watch-only view key;
  - the operator's canary signing key;
  - the dead-man switch's held secret;
  - a tipline's encryption key.
- The rule throughout: **secrets are made offline and never reach the server**. The guide prepares a key ceremony on an air-gapped
  machine, a live USB or an offline laptop. It moves only public material to the server: a watch-only wallet, a public key, a signed
  statement. It checks each step before going on, and says in plain words what each piece is and what losing it means.

**Fiat money is never handled by the site itself** (Nova, 2026-12-10). Card payments, bank transfers and other regulated money go
through a provider that carries the regulation:
- a **hosted checkout redirect**: the buyer goes to the provider's page and comes back, and the site checks the result with the
  provider before trusting it;
- or the **provider's own embedded widget**.

No card number or bank detail ever reaches a WebCraft site or `serve`. Crypto, handled well first, is where WebCraft learns to do
payments; fiat stays a hand-off.

These are designed first. They'll be shaped by the payments gap and by §23's grants, since a wallet RPC on the same machine needs a
narrow local grant, and they'll be built once data pages (§24) land. Schedules (§25) have.

A component library people share (built on the ratings), editing a live site as a temporary content editor,
and a mobile layout of the web build. Ideas toward these are welcome as Proposals; they'll be briefed when
what they stand on is done.
