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
6. **Papercut: Properties doesn't scroll with the mouse wheel** over its lower half, where the form's layout settings are.
7. **Question: a plain form "fails a security check".** The tipline form rates AS50 with "fails a security check (a plain
   element)". The rating should say which check, in words, so a designer knows what to change.
8. **Blocks (web build): no accessibility tree.** Loaded on its own at `http://127.0.0.1:8772/`, the browser build shows the page
   as one hidden text box (`read_page`: `generic`, `textbox`). Not one menu, panel, button or canvas element reaches a screen reader.
   The desktop build publishes AccessKit, but the web build doesn't, so it fails the house accessibility rules outright. Fix: turn on
   eframe's web AccessKit adapter, if this egui fork has one, or publish a parallel DOM tree. Until then, the web build should say
   that it isn't yet usable with a screen reader.
9. **Blocks: no "one design, two mirrors".** The clearnet and onion mirrors should be one site with two profiles. WebCraft has one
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
    Needed for notifications, receipts and slugs. A `Text` node (a template with `{field}` holes, each one a typed input) would fix it.
14. **Works around: the canary and mirrors links break the file check.** A page linking to `/canary.txt` or `/mirrors.txt`, which
    `serve` answers itself (WC-25c), is reported as a missing file in the site's folder. Those two reserved paths should pass the file
    check.
15. **Works around: sign-in can't be tried while designing.** The clearnet mirror won't start without `WEBCRAFT_AUTH_N3XU5_CLIENT_ID`
    and a reachable provider. A `--dev-sign-in` stand-in provider on loopback only, never allowed with `--public-url`, would let a
    designer try a members page and the roles.
16. **Papercut: the Backend area opens in a corner.** At 1600×1000 it took the bottom-right panel, about 210 px wide, too narrow for
    its three columns until Code and Problems were hidden. In the node view, the inspector draws over the graph.
17. **Blocks (tipline): tips are stored in plain text.** A tip lands in `tips` as plain text in the `tips` service's database. A
    journalist's tipline needs tips encrypted to the journalist's key on arrival, so the server, its backups or a seized disk never
    hold them readable. No node does this. It is the first real use of the component escape hatch (§23): an "encrypt to this OpenPGP
    key" component with no grants, using craft-libs' OpenPGP. Or it becomes a built-in node, since every tipline needs it.
18. **Papercut: the default form asks for "Your name".** Insert › Form brings a "Your name" field. For a tipline that is the wrong
    default. It should be an empty form with a Send button, or ask what the form is for.
