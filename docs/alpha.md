# The first alpha (0.1.0-alpha.1)

What has to be true before real people use WebCraft: in their hands, on their own sites, telling us what's wrong. This is the
checklist. Each line is done when its PR is merged.

**Who it's for.** People who make websites and are happy to try something early: designers, small studios, and people who run their
own corner of the web. It isn't for production sites yet. The README says so on its first screen.

**What it promises.**
- Pages built on a canvas, exported as clean HTML and CSS or as a project for eleven frameworks and static-site generators.
- A backend made of blocks and nodes, run by `webcraft-cli serve`, with sign-in, an onion profile, and services in containers.
- Every one of those works by keyboard, and the desktop app works with a screen reader.

**What it doesn't promise yet:**
- making pages that show data in the editor (§24; `serve` fills them already, WC-28b);
- payments;
- making mirrors in the editor (§26; the command line and agents can);
- custom nodes that run (§23).

These are listed as known gaps, linked to their issues.

## 1. Fix what the dogfood run found first (`docs/dogfood/quiet-ledger.md`)

These are small, and a first-time user meets them in the first ten minutes:
- [x] A form chooses its flow in Properties (gap 1).
- [x] Insert puts the new element after the selection, or last in a container (gap 2).
- [x] The Insert menu is grouped and searchable (gap 3).
- [x] The web build repaints after typing (gap 5).
- [x] File errors and refusals say where, and why (gaps 10 and 11).
- [x] Insert › Form starts empty, with a Send button (gap 18).
- [x] `people add <name> --role <role>` (gap 24).
- [x] The canary and mirrors links pass the file check (gap 14).
- [x] Status counts message-run flows, and the two "outbox" words are told apart (gap 25).
- [x] The Backend area opens wide enough to use (gap 16).
- [x] **The web build's accessibility (gap 8): labelled preview.** It is fixed if the egui fork's web AccessKit adapter can be turned on. If it can't, the
      web build ships as a labelled preview: "not yet usable with a screen reader", and the desktop app is the alpha.

## 2. Say what it is (README and guide)

- [x] **The README, rewritten for people, not agents.**
  - What WebCraft is, in two sentences.
  - A screenshot.
  - What alpha means here.
  - How to install it.
  - A five-minute start (open the sample, change a heading, export).
  - What it can build, in the five tiers (§17.2), each with what works today.
  - Links to the guide.

  The command-line and agent reference moves to `docs/guide/command-line.md` and `docs/guide/agents.md`.
- [x] **A user guide** in `docs/guide/`, in plain words, one page per thing a person does:
  1. getting started;
  2. pages and the canvas;
  3. styles, type and colour;
  4. forms;
  5. the backend: collections, flows, blocks and nodes;
  6. running a site with `serve`;
  7. sign-in and roles;
  8. the onion profile;
  9. services and containers;
  10. publishing and handing over;
  11. working with an agent;
  12. the command line.

  Each page says what's there today and links its known gaps. Screenshots come from the desktop app.
- [x] `SECURITY.md`: how to report a vulnerability privately, and what's in scope (`serve`, sign-in, the onion profile).
- [x] `CHANGELOG.md`, starting at 0.1.0-alpha.1, in plain words, and kept up from then on.

## 3. Help in the app (tooltips and a tutorial)

- [x] **Tooltips everywhere.** Every button, choice, checkbox and field in the editor gets a hover text through `tr()`: what it does,
      and its shortcut when it has one. Today there are 3 hover texts for about 116 controls. A test fails when a control is added
      without one, the way `strings.rs` guards the words. The hover text also becomes the control's accessible description, so a
      screen reader hears it too.
- [x] **A tutorial: "Take the tour".** It is offered on first run beside the agents question (WC-21) and stays in Help. It opens a
      sample site and a side panel of short steps that notice what you do:
      1. pick the heading;
      2. change its words;
      3. add a page;
      4. add a form;
      5. send it to a flow;
      6. see the flow as blocks, then as nodes;
      7. export.

      Every step works by keyboard and is said in the status line. It can be skipped, and picked up again where you left off. It is
      built on the editor's own commands, so it never drifts from what the editor does.
- [x] **Empty states that teach.** An empty page, an empty Backend area and an empty Problems list each say what to do first, in one
      line, with the key that does it.

## 4. Builds you can download

- [x] Version 0.1.0-alpha.1 across the workspace.
- [x] Release builds for Linux (x86_64 and aarch64: a tarball and an AppImage), macOS (universal, unsigned for the alpha, with the
      README saying how to open it) and Windows (x64 and arm64 zip), plus the web build's zip (`packaging/web`). `packaging/` follows
      FigCraft's. The alpha is unsigned, so `SHA256SUMS.txt` is not signed either.
- [x] A release workflow, `.github/workflows/release.yml`. It is our own for now: the suite's shared one can't finish for this app, and
      Nova decided on 2026-12-24 to stop waiting (WC-29 in `docs/gaps.md`). It builds every download, opens each on a machine that
      didn't build it, and, run by hand on `main` with `draft` ticked, puts them in a draft with the words in `docs/releases/`.
- [x] **The release itself: asked first.** Publishing a release is one of the things house rule 9 says to stop and ask about. Nova
      gave the go on 2026-12-24, once the sealing review's one finding was fixed (`docs/cycle/critiques/2026-12-20-sealing.md`).
      Announcing it anywhere is a separate question, and still Nova's.

## Not in this alpha

Making pages that show data in the editor (WC-28c), payments and crypto nodes, mirrors in the editor, running custom nodes (WC-27b to e),
code signing for macOS and Windows, and the promo video. The video is planned once the alpha is out.
