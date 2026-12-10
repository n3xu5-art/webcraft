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
