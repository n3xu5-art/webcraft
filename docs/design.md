# WebCraft: the MVP

**State:** 2026-11-18. The model and the exporter exist (one vertical slice, with golden files).
There's no editor, no file format and no FigCraft reader yet. Every "decided" line below can
change if the ArtCraft maintainers answer the questions in §6 differently.

## 1. What it is for

You draw a page and get files you'd have been happy to write by hand: the right element for each
thing, layout that reflows on any screen, a stylesheet that says each thing once, and nothing you
didn't draw. Earlier visual web tools were liked for drawing a page and owning the files, and
criticised for needless classes in the output, no code editing, no way to open existing HTML, and
no lists or tables. Those four are where WebCraft has to be good.

## 2. The element model (decided)

- **Every layer is a real HTML element**, chosen by the designer: `header`, `nav`, `main`,
  `section`, `article`, `aside`, `footer`, `div`, `h1`–`h6`, `p`, `ul`/`ol`/`li`, `a`, `button`,
  `img`. More come with briefs (tables, forms, `figure`, inline text runs).
- **What an element needs is part of its type,** so a bad page can't be built: an image has alt
  text or is marked decorative (`alt=""`); a link points at a page of the site or an address.
  Export refuses script links and more than one `main` per page.
- **Landmarks:** `header`, `nav`, `main`, `aside` and `footer` are the page's landmarks. A page
  check (brief in `docs/gaps.md`) warns when there's no `main`, no `h1`, or heading levels skip.
- **Layer names become class names,** only for elements that have rules, and one class serves
  every element with the same rules, named after the first of them in document order (a header
  repeated on every page is one class; so are three boxes drawn alike). Until 11-19 the names had
  to match too, which wrote `.box`, `.box-2` and `.box-3` with identical rules (Nova's call).

## 3. Layout that reflows (decided)

- An element lays out its children in one of three ways: **normal flow** (blocks stack, text
  wraps; writes nothing), a **stack** (a row or a column, written as flexbox, with gap, wrap,
  padding and alignment), or a **grid** (column tracks in `fr`, px or auto, written as CSS grid with
  `minmax(0, 1fr)` so long words don't blow out columns).
- **Sizes** are hug (natural size, writes nothing), fill (`flex: 1 1 0` along a stack's main
  axis, `100%` across it), a fixed px value, or "fill up to" (`max-width`, for readable lines).
- **No absolute positions.** Something drawn freely on the canvas has to be turned into flow,
  stack or grid before it can be exported. That conversion (guessing rows, columns and gaps from
  positions, and asking when it can't tell) is the hardest and most valuable piece. Its design is
  `docs/reflow.md`.
- Text sizes are written in `rem` so they follow the reader's settings; the stylesheet starts
  with `box-sizing: border-box` and images that shrink to fit.

## 4. Breakpoints (decided)

- A site has named breakpoints, each a **minimum width**. Styles without a breakpoint are the
  smallest screen; each breakpoint is an `@media (min-width: …)` block (mobile first).
- An element's overrides at a breakpoint change its layout or width. Each block writes **only
  what changes** from the width below it, and puts back the initial value of anything the wider
  layout no longer sets (a column becoming a row writes `flex-direction: row`).
- The editor (later) shows the canvas at a breakpoint's width and lets you drag the width live,
  which is what people liked most about this kind of tool.

## 5. Sites, the code view and the export

- **A site is several pages,** each a file named by its slug (`index.html`, `about.html`; only
  `a-z`, `0-9` and `-`, so a name can't escape the output folder). Links between pages are
  checked at export.
- **Shared parts** (a header on every page) become components once there's a document format; the
  exporter already writes them as one class.
- **The editor** is designed in `docs/editor.md`.
- **Code view:** read-only HTML and CSS beside the canvas first, selecting the element under the
  pointer; editing the code and reading it back comes with the HTML/CSS reader (§7).
- **Export:** a folder of plain files. Publishing (to a folder, over SFTP, or to a host such as
  n3xu5's member sites) is a later step on top of the same files.

## 6. Where the design comes from (open: asked of the maintainers)

The 2026-11-18 comments on storytold/artcraft#2220 and #2133 asked three questions: a separate
app or a FigCraft mode; WebCraft or SiteCraft; and whether a candidate app may depend on FigCraft's
crates. The house rules already answer the third for now: FigCraft's `AGENTS.md` says "do not
depend on sibling application crates", and core rule 16 doesn't authorise it. So:

- **Decided for now:** WebCraft has its own small model (§2–§4), which is what export needs in any
  case. FigCraft's export code lives inside its engine crate and is mostly crate-private, so it
  couldn't be reused as a library anyway.
- **Later, one adapter** turns a design document into this model. Which document depends on the
  maintainers: FigCraft's model moved into craft-libs (the best outcome: ask for it with an RFC),
  a copy of what's needed, or WebCraft's own document format. FigCraft's nodes have a free-form
  `plugin_data` map, so element choices (`webcraft.tag`, `webcraft.alt`, `webcraft.href`) can ride
  in a FigCraft file without changing FigCraft.
- **The name** stays WebCraft until the maintainers choose. Renaming is the crate prefix and the
  docs.

## 7. Later, not in the MVP

- **Opening existing HTML and CSS.** Needs a DOM and CSS reader; craft-libs has only a tokenizer
  (`craft-html`), so the reader belongs there, offered upstream.
- **Editing a live site as a temporary content editor** (asked on #2220 by a community member):
  point WebCraft's web build at a site, edit pages visually, publish the files back, with no
  server-side CMS to attack. It's the HTML reader plus publishing, so it follows them.
- **A node-based backend builder** (routes, forms, data, as a graph of nodes rather than code). Out
  of the MVP. Nothing here blocks it: the model is plain data with pages addressed by slug, so a
  graph can add routes and data sources beside the pages, and its output stays plain files or a
  documented config any host can run. A shared node-graph editor would come from craft-libs
  (none exists; MaterialCraft's lives inside that app).
- Forms, tables, inline text styling and links inside text, components and variants, design tokens
  as CSS custom properties, images and assets, publishing.

## 8. What's verified

The exporter's output for the test site (`crates/export/tests/golden/`) and the refusals
(script links, missing pages, bad names, two `main`s, non-numbers, unknown breakpoints, trees
deeper than 256) are covered by tests.

Checked by hand on 2026-11-18 in one Chromium-based browser, served over HTTP:
- At 375 px everything is one column with no sideways scroll. At 1024 px the header and menu
  become rows and the cards go to two columns, as the breakpoint says.
- The accessibility tree shows banner, navigation, main and contentinfo landmarks, a list of two
  links, headings, and the image by its alt text. The decorative image on About is left out.
- Found and fixed: links kept the browser's blue on a dark header (1.55:1 contrast). The base
  stylesheet now makes links inherit their container's text colour and keep the underline
  (14.5:1 there).

Not checked yet: other browsers, a screen reader, zoom to 400 %, and pages with longer content.
