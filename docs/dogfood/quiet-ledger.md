# Dogfood: The Quiet Ledger (2026-12-10)

A fictional site, built in WebCraft's editor on screen to find gaps. It doesn't name or describe any real person. "The Quiet Ledger"
is the work of a pseudonymous journalist, "Wren". It has a clearnet mirror and an onion mirror that carry the same content.

**What it needs:**
- a blog;
- a tipline;
- a merch shop paid in cryptocurrency, with escrow and reviews;
- storage and web apps for working on stories, through n3xu5;
- a canary;
- a dead-man switch.

The aim is a site simple enough to build and deploy (for pretend) quickly, and complex enough to find what's missing.

## Plan

| Part | How WebCraft would do it |
|---|---|
| Blog | Pages, and posts as a collection |
| Tipline | A form, then a flow, into a `tips` service |
| Shop | Products, orders and reviews; escrow states |
| Workspace | Sign in with n3xu5 on the clearnet mirror, local accounts on the onion mirror; links to n3xu5's apps |
| Canary and mirrors | WC-25c |
| Dead-man switch | A check-in flow and a schedule |
| Mirrors | One design, the clearnet profile and the onion profile |

## Gaps found

Each gap gets a severity: **blocks** (the site can't do it), **works around** (it can, awkwardly) or **papercut**.

1. **Blocks: a form can't be connected to its flow in the editor.** Properties edits a form's action but not `flow`. The Backend
   area only counts the forms that name a flow (`backend_inspector.rs`). The tipline form can't reach its flow without editing the
   site file or an agent command (`SetTag`). Fix: a "Sends to flow" choice on a form, listing the form-triggered flows plus "A new
   flow…".
2. **Papercut: inserting into a container puts the new element first.** With `main` selected, Insert › Heading and then
   Insert › Paragraph put the paragraph *above* the heading ("Added Paragraph (after Main content)"). A designer expects it after
   the last child, or after the selection.
3. **Papercut: the Insert menu runs off the window.** About 40 items in one flat list overlap the Code panel on a 1000-pixel-high
   window, and the lower items are hard to read. Group it (Text, Structure, Media, Forms, Parts), or make it a searchable list like
   the node library's.
4. **Papercut: the canvas column collapses at narrow widths.** At 800 px wide, the canvas column was about 30 px and its labels
   wrapped a letter at a time. (WC-18b, the narrow layout, is known; this is the evidence.)
5. **Papercut (web build): the screen lags behind typing.** In the Add page dialog, a screenshot taken right after typing showed
   empty fields. Typing a second time doubled the text. The browser build may not repaint after a key until another event arrives.
6. **Papercut (folded into 5): Properties seemed not to scroll.** It did scroll; the screen lagged, as in 5.
7. **Question: a plain form "fails a security check".** The tipline form rates AS50 with "fails a security check (a plain
   element)". The rating should say which check, in words, so a designer knows what to change.
8. **Blocks (web build): no accessibility tree.** Loaded on its own at `http://127.0.0.1:8772/`, the browser build shows the page
   as one hidden text box (`read_page`: `generic`, `textbox`). Not one menu, panel, button or canvas element reaches a screen reader.
   The desktop build publishes AccessKit, but the web build doesn't, so it fails the house accessibility rules outright. Fix: turn on
   eframe's web AccessKit adapter, if this egui fork has one, or publish a parallel DOM tree. Until then, the web build should say
   that it isn't yet usable with a screen reader.
9. **Blocks: no "one design, two mirrors".** *(Fixed 2026-12-11, WC-34a; the site is now one file, `quiet-ledger/ledger.webcraft`. The editor's
   part is WC-34b.)* The clearnet and onion mirrors should be one site with two profiles. WebCraft has one
   `profile` per site file, so both mirrors come from a generator script (`quiet-ledger/generate.py`), and an edit made in the editor
   to one doesn't reach the other. Fix: a site keeps one design with several **targets**, each a profile plus its own sign-in and
   links, exported side by side.
10. **Papercut: file errors don't say where.** "the file could not be read: missing field `value`" doesn't name the page or element.
    Serde's path should go in the sentence (a label with no `value`, in this case).
11. **Papercut: an assignability refusal hides the reason.** "the input "contact" takes a text, and trigger.contact is a text" was a
    length mismatch: a form's text field is text of up to 1000 characters, and the message field said 200. The sentence should name
    both limits.
12. **Works around: a form's number field can't carry "whole numbers" or a range into the flow.** `form_fields` gives
    `Number { min, max }` only from the input's attributes, and never `whole`. Stars (1 to 5) needs a `Validate` node.
13. **Works around: no node composes text.** `Notify` takes a long text input or a literal. Nothing makes "A new tip, #<id>" from parts.
    Needed for notifications, receipts and slugs. **Built (WC-38g):** a `Text` node, a template with `{field}` holes, each one an input.
14. **Works around: the canary and mirrors links break the file check.** A page linking to `/canary.txt` or `/mirrors.txt`, which
    `serve` answers itself (WC-25c), is reported as a missing file in the site's folder. Those two reserved paths should pass the file
    check.
15. **Works around: sign-in can't be tried while designing.** The clearnet mirror won't start without `WEBCRAFT_AUTH_N3XU5_CLIENT_ID`
    and a reachable provider. A `--dev-sign-in` stand-in provider on loopback only, never allowed with `--public-url`, would let a
    designer try a members page and the roles.
16. **Papercut: the Backend area opens in a corner.** At 1600×1000 it took the bottom-right panel, about 210 px wide, too narrow for
    its three columns until Code and Problems were hidden. In the node view, the inspector draws over the graph.
17. **Blocks (tipline): tips are stored in plain text.** *(Fixed 2026-12-11, WC-35a, `docs/design.md` §27. It was worse than
    first written: the web service's database kept a readable copy too, after the tip was delivered. Getting tips out as files, the guide
    for making the key, and the editor's part are WC-35b to d.)* A tip lands in `tips` as plain text in the `tips` service's database. A
    journalist's tipline needs tips encrypted to the journalist's key on arrival, so the server, its backups or a seized disk never
    hold them readable. No node does this. It is the first real use of the component escape hatch (§23): an "encrypt to this OpenPGP
    key" component with no grants, using craft-libs' OpenPGP. Or it becomes a built-in node, since every tipline needs it.
18. **Papercut: the default form asks for "Your name".** Insert › Form brings a "Your name" field. For a tipline that is the wrong
    default. It should be an empty form with a Send button, or ask what the form is for.
19. **Blocks: pages can't show what's in a collection.** The blog's posts, the editors' tip inbox, the product list and the
    reviews can't be drawn on a page from their collections. A page is static, and flows answer only with a fixed page, a redirect or
    JSON. Every one of these needs a data-bound page: a list of a collection's rows drawn with a repeated part, as a static export
    for public data and by `serve` for private data. This is the biggest gap the run found.
20. **Blocks (shop): a flow can't answer with a page that holds values.** After an order, the buyer should see their order code and
    where to pay. `Respond` with a page can't carry the new row's id or any field, so the reviews form asks for an "order code" the
    buyer was never given. A page response should be able to fill named holes from wired inputs (with #19).
21. **Blocks: schedules don't run.** *(Fixed 2026-12-11, WC-32.)* `serve` logs "the flow deadman isn't triggered by a request: it is not run yet". The dead-man
    switch, the escrow's auto-release after N days, and the canary's staleness warning by mail all need scheduled flows.
22. **Blocks (dead-man switch): nothing to compare times with, and nothing to reveal.** There is no node for "the newest check-in
    is older than 48 hours" (no date arithmetic), and nothing a flow can do that a dead-man switch needs: publish a held page, or send
    a prepared message to named people. Design: a `Now` value, date comparison in `If`, and a "release" action. The held content is
    encrypted until released (with #17).
23. **Blocks (shop): no payments and no escrow.** There is no payment node of any kind. For Monero, the site needs:
    - a fresh subaddress per order;
    - a watch for the payment;
    - an escrow state machine (paid, shipped, released or disputed);
    - release by the buyer, or automatically after N days (#21).

    The escape hatch (§23) can't reach a local `monero-wallet-rpc`, because §23 refuses `http` grants to loopback and private
    addresses. A wallet on the same machine is the normal, safest way to run one. §23 needs a narrow grant for named local services,
    or payments become built-in nodes (§17.2 tier 5 lists payments as nodes). Nova, 2026-12-10: crypto nodes and **guided setup for
    anything sensitive or air-gapped** belong in the catalogue's plan (ROADMAP, "Later"). Keys are made offline, and the server holds
    only watch-only and public material.
24. **Works around: a code for a new account can't carry a role.** Wren signed up with a `people add wren` code, and was refused at the
    workspace until the operator ran `people list`, then `people grant <id> editor`. `people add <name> --role editor` should give the
    role at sign-up.
25. **Papercut: status miscounts and a clashing name.** A flow started by a message (`take_tip`) shows `runs: 0` after running. The
    top-level `storage.outbox` (Notify's mail files) and each service's `outbox` (messages) share a word for two different things.
26. **Works around: no part shared across pages.** *(Fixed 2026-12-24, WC-39, `docs/design.md` §40; the ledger's own file hasn't taken it up.)* The navigation is repeated on every page in the file. A designer changing a menu
    link must change it on every page. Shared parts (a site header and footer, or a part used by reference) are needed. Steve's page
    parts (#91) are copies, not shared.
27. **Works around (onion): the workspace leaves Tor.** The onion mirror's workspace links to n3xu5's clearnet apps. The onion profile
    allows that and lists the links, but an onion editor following them leaves Tor. n3xu5 needs an onion address for its apps, or the
    onion mirror needs its own files and drafts (n3xu5-rs work, not WebCraft's).
28. **Works around: no real tie to n3xu5 storage.** "Storage and web apps via n3xu5" is only links. Signing in with n3xu5 gives the site
    a person, not access to that person's n3xu5 files. A grant for the site to read and write a folder in the person's n3xu5 Files
    (WebDAV or JMAP, with consent) is a design for both projects.

## What worked

- The onion mirror ran end to end behind a stand-in for Tor:
  - a tip went from the form to the `tips` service's own database by message;
  - Wren made an account with a one-time code and saw the recovery code once;
  - a member page refused her until the role was granted, and opened once it was;
  - her check-in was stored;
  - an order reached the `shop` service.
- The onion headers were all there, and a connection without Tor's line got nothing.
- The editor loaded the whole generated site. The Backend area showed the four services. The block and node views read the tip flow
  in words and wires.

## Severity count

- **Blocks:** 9, numbers 1, 8, 9, 17, 19, 20, 21, 22 and 23.
- **Works around:** 8, numbers 12, 13, 14, 15, 24, 26, 27 and 28.
- **Papercuts and questions:** 11.

The order to fix them, by how much of the site each unblocks:
1. #19 and #20, pages that show data;
2. #21, schedules;
3. #9, mirrors;
4. #17, encrypting tips;
5. #23, payments;
6. #22, the dead-man switch.
