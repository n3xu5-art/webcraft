# WebCraft roadmap: where we want help

**What WebCraft is for:** you draw pages, and you get simple, semantic, responsive and accessible HTML and CSS that belongs to you (`docs/design.md` §1).

**Where it goes.** The editor for pages must feel like an image editor that writes clean code. The editor for the backend must feel like a node editor, or like blocks that you
put together. The nodes and the blocks show the same graph. You must be able to build all kinds of sites: a page, a service, an onion site with no JavaScript, or a very large
platform (`docs/design.md` §17). We like proposals that go in this direction in small steps.

This page says what is open, and what we will not do. So you can write a proposal that we can accept.

**How work moves:**

1. An idea becomes an issue. Use the form **Proposal**.
2. A maintainer accepts it, and writes or approves a brief in `docs/gaps.md`. The issue gets the label `brief`.
3. A person takes it, with a comment.
4. We merge the pull request when `just check` passes on GitHub and each line had a review. An agent of the project reads each line, and Nova decides what goes in.

You can send a small and clear correction as a pull request immediately. If it adds a function, a dependency or a new file format, start with an issue.

## What there is now

The first alpha is out since 2026-12-24, and there is a [nightly](docs/nightly.md) with the newest code. The [README](README.md#what-it-makes) says what works today, and
[`docs/alpha.md`](docs/alpha.md) says what WebCraft cannot do yet.

## Take one of these now

- Issues with the label [`good first issue`](https://github.com/n3xu5-art/webcraft/labels/good%20first%20issue) or
  [`help wanted`](https://github.com/n3xu5-art/webcraft/labels/help%20wanted). The label [`no code`](https://github.com/n3xu5-art/webcraft/labels/no%20code) shows
  those that need no programming.
- Issues with the label [`brief`](https://github.com/n3xu5-art/webcraft/labels/brief). Each says when it is complete.

## Areas where you can propose work

In each area, the code has an example. If a new piece follows it, it needs no new design.

| Area | The example | A good proposal adds |
|---|---|---|
| **Rated parts** (`catalogue/`) | Each part is a folder: `entry.json`, `fragment.webcraft`, `rating.json` (`docs/design.md` §15) | A usual part of a page, for example tabs, a path of links, a table of prices, or a notice about cookies without tracking. It comes with its rating and the tests that prove it |
| **Presets** (`presets/`) | `presets/blueprint/`: colors, type, a switch for light and dark (§9, §13) | A preset for one kind of site: a portfolio, a small shop, a zine, a local group. Fonts come only from `storytold/craft-fonts` |
| **Formats for the export** (`crates/export`) | The formats that are there (WC-12b, WC-12c) | One more site generator or framework. A test really builds it, as the tests of the others do |
| **Opening projects** (`crates/import`) | WC-14c to WC-14e | The way back for a format that the export already writes |
| **Hosts** (`crates/publish`) | The trait `Store` (`store.rs`), and its hosts: a folder, SFTP, WebDAV, S3 and git (WC-16f) | One more place where people put sites, with a stand-in server for the tests. Passwords, keys and tokens go only through the keychain |
| **The browser version** (`apps/webcraft-web`) | WC-18a2 | Something that only the desktop app can do today |
| **Nodes** (`crates/model/src/backend.rs`, `crates/serve`) | The list of nodes in §18.3: its kind in the model, its checks, its export (OpenAPI, SQL), how `serve` runs it, and how the block and the node look | A node that a usual site needs, with a test in each layer |
| **Tools for operators** (`crates/serve`, [`docs/status.md`](docs/status.md)) | The status (WC-22d) | Something that helps an operator to keep a site healthy, without tracking visitors |
| **Accessibility of the editor** | `AGENTS.md`, rule 21, and the kittests that use the keyboard | A path for the keyboard or a name for the screen reader that is not there or is wrong, with a test |

These subjects have a design, and you can take a part. Write a comment on the issue first:

- a menu for narrow screens (#206, §36.6)
- mathematics and LaTeX pages (#203, §37.7)
- what a CRM still needs (#217, §39.6 and §39.7)
- the editor on a phone: a person with a real phone must try it (WC-18b5, `docs/editor.md` §13.8)
- the parts of n3xu5, for each site ([`docs/n3xu5-parts.md`](docs/n3xu5-parts.md)). The work starts after 2027-01-06, with a calendar from a different server.

**This waits for other people:** we want to open FigCraft documents (WC-09), and the ArtCraft maintainers must first say how.

## What we will not do

We close an issue that asks for one of these:

- Telemetry, analytics, or anything that sends data home. Also tests that use the network without the mark `#[ignore]`.
- JavaScript or TypeScript that somebody wrote by hand in the app, a webview, Electron or Tauri (shared rule 11). The pages that WebCraft *writes* can have the small, rated scripts of
  the catalogue.
- A dependency on the crates of a different Craft app, FigCraft included. Shared code comes from `storytold/craft-libs`.
- Dependencies or assets with a license that is not on the list (`AGENTS.md`).
- Output that the designer did not choose: a `div` only to wrap something, a layout with `position: absolute`, a class with no rules.
- Product names of other companies in the interface (`standards/naming.md` in `storytold/craft-contrib`).

## Later

These are on the list. They are not open yet, apart from the parts that are complete.

### Parts for cryptography and identity (Nova, 2026-12-11)

They get a rating, as each other part does. Sealing (§27) started with a place for tips to a journalist. But many people need it. Examples are the form of a clinic, a job application, the members of
a club, the security contact of a developer, and each person who signs in. Makers of sites frequently build these pages in a wrong way, and this frequently locks disabled people out. So the parts belong in the catalogue, with
a rating for accessibility and for security (§15):

- **Identity:** sign in and make an account, a passkey, a code for one use, a recovery code that a person sees one time, the list of places where you are signed in, and how to leave permanently.
- **Cryptography:** a form that says that it is sealed and to whom, a fingerprint to compare, a public key to give away, a check of a signature or of a signed file, and the state of a canary.
- **Consent:** what a site asks for, what it keeps, and until when.

A first group is in the catalogue since 2026-12-30: sign in, sign up, a lost password, the recovery code, the list of sessions, a sealed form and the canary. WC-36 in `docs/gaps.md` has the rest.

A rating says that each person can use the part, and that it contacts nobody whom it does not name. **It does not say that the cryptography is correct.** So each of these parts says in one sentence what
it protects from, and what it does not. The parts work with any provider and any key. n3xu5 is one provider that will have the services behind them, beside the others. You do not have to use it.

### Nodes for cryptocurrency, and help with secrets (Nova, 2026-12-10)

`docs/dogfood/quiet-ledger.md`, gap 23, has the start of this. People will want nodes:

- to accept a payment, with a new address for each order
- to see when it arrives
- for escrow: its states, and the payment out of it
- to pay money back
- to check a signature.

Monero is first, because it fits the private sites and the onion sites that WebCraft is made for. Other chains follow, with the same nodes and a different wallet. Today there is only an escrow with test coins, in the sample
[`samples/market`](samples/README.md).

Each thing that holds a secret needs **help step by step**: a wallet and its watch-only key, the key that signs the canary, the secret of a dead-man switch, and the key of a place for tips. WebCraft
Offline (§28) will be this help. It is a small app for a computer with no network. You carry a parcel to it, and only public data comes back. Today it makes and checks keys, and opens
tips.

**The rule: people make secrets offline, and secrets never go to the server.** The app helps you to make the keys on a computer with no network: an old laptop that is offline, or a
system that starts from a USB stick. Only public data goes to the server: a watch-only wallet, a
public key, a signed statement. It checks each step before it continues, and says in simple words what each piece is and what happens if you lose it.

### A site never handles fiat money itself (Nova, 2026-12-10)

Cards, bank transfers and other money with rules from the state go through a company that has the duties for it. There are two ways:

- The buyer goes to the **page of that company** and comes back. The site asks the company if the payment is real before it trusts it.
- The site shows the **embedded widget of that company** in its page.

No card number and no bank data ever reaches a WebCraft site or `serve`. WebCraft learns to handle payments with cryptocurrency, and does that well first. The site always gives fiat payments to such a company.

We make a design for payments first. A wallet on the same machine needs a small, exact right to connect to it (§23).

### More ideas

A library of parts that people share, with ratings. A temporary editor for the text of a live site. A proposal about one of these is welcome. It gets a brief when the things that it needs are complete.
