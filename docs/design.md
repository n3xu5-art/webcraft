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

- **Opening existing HTML and CSS.** Designed in §10: a tree and stylesheet reader proposed to
  craft-libs, and WebCraft's importer on top.
- **Editing a live site as a temporary content editor** (asked on #2220 by a community member):
  point WebCraft's web build at a site, edit pages visually, publish the files back, with no
  server-side CMS to attack. It's the HTML reader plus publishing, so it follows them.
- **A node-based backend builder** (routes, forms, data, as a graph of nodes rather than code). Out
  of the MVP. Nothing here blocks it: the model is plain data with pages addressed by slug, so a
  graph can add routes and data sources beside the pages, and its output stays plain files or a
  documented config any host can run. A shared node-graph editor would come from craft-libs
  (none exists; MaterialCraft's lives inside that app).
- Forms, tables, inline text styling and links inside text, components and variants, size tokens
  (colour tokens are §9), images and assets, publishing.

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

## 9. Colours, tokens and themes (WC-05, decided 2026-11-19)

Until now a colour was any text the designer typed, passed to CSS with a few characters filtered
out, and drawn on the canvas only if it was hex or one of sixteen names. So the canvas and the
browser could disagree, nothing could check contrast, and the exported page set no background,
text colour or `color-scheme` of its own (a dark-mode browser drew it over dark; seen 11-18).

- **A colour is typed.** `model::Colour` is sRGB with alpha, read and written as `#rrggbb` or
  `#rrggbbaa` through `craft-color` (`parse_hex`, `to_hex`; house rule 16, and its `srgb_to_linear`
  for contrast). Anything else is refused when a file is read or a command applied, with a sentence
  ("\"navy\" isn't a colour like #1d2a3a"). No names, no `#rgb`: `craft-color` reads neither, and
  if we want them they go into `craft-color` upstream, not a parser here.
- **A paint is a colour or a token.** `Style.background` and `Style.color` become
  `Option<Paint>`, `enum Paint { Colour(Colour), Token(String) }`, serialised untagged: a colour is
  the hex string files already hold, a token is `{"token": "brand"}`. Files written so far read
  unchanged, so `file::VERSION` stays 1.
- **Tokens are colours chosen once.** `Site.tokens: Vec<Token>`,
  `Token { id, name, light: Colour, dark: Option<Colour> }`. The `id` follows the page-name rule
  (`a-z`, `0-9`, `-`) and becomes `--id` in CSS; `name` is what the editor shows. Only colours for
  now; sizes (gaps, padding, font sizes as tokens) would change `Stack`, `Grid` and reflow and wait
  for their own brief.
- **Modes.** A token with a `dark` value has a dark-mode value; without, it is the same in both.
  A site "has dark mode" when any token has a `dark` value.
- **Every site has a theme.** `Site.theme: Theme { page: Paint, text: Paint }`, defaulting (also for
  files without one) to `#ffffff` and `#1a1a1a`. New sites start with two tokens, `page` (light
  `#ffffff`, dark `#121212`) and `text` (light `#1a1a1a`, dark `#e8e8e8`), and a theme that uses
  them; both pairs are above 15:1.
- **Export.** After the base rules, in this order: `:root` with `color-scheme: light` (or
  `light dark` when a token the page uses has a dark value) and one `--id: value;` per token the theme or an element
  uses, in the order the site lists them; then, with dark mode,
  `@media (prefers-color-scheme: dark) { :root { … } }` with the dark values; then
  `body { background-color: …; color: …; }` from the theme. An element's paint is written as the
  hex or `var(--id)`. Unused tokens are not written. A paint naming a token the site doesn't have is
  refused (`ExportError::MissingToken`).
- **One resolver.** `Site::paint(&Paint, Mode) -> Option<Colour>` (`Mode::Light`, `Mode::Dark`)
  answers what a paint is in a mode; the canvas and the contrast check both use it.
- **Contrast is checked.** `check` reports `Problem::LowContrast { page, path, mode, ratio }` for an
  element with text whose text colour (its own or inherited, else the theme's) against its
  background (its own or the nearest ancestor's, composited over the theme's page colour when it
  has alpha) is under 4.5:1, or under 3:1 at 24 px and up; in light mode, and in dark mode when the
  site has it. `ratio` is in hundredths so `Problem` stays `Eq`.
- **Editing.** `edit` gets `AddToken`, `EditToken { id, token }` (a new id rewrites every reference,
  as a page rename rewrites links), `RemoveToken` (refused while used, naming the first user) and
  `SetTheme`. In the editor: Properties' colour fields choose a token or a custom hex; Site settings
  lists the colours (name, id, light, dark) and the page and text paints; the canvas toolbar shows
  the page in light or dark mode when the site has dark mode.

Briefs: WC-05a (the core crates) and WC-05b (the editor) in `docs/gaps.md`.

## 10. Opening HTML and CSS (WC-08, designed 2026-11-19)

**What for.** First, opening a site WebCraft exported, so the files are the document as much as
the `.webcraft` file is. Then hand-written pages, for what the model can hold. Later, the live-site
editing of §7. Nothing is dropped silently: whatever can't be held is listed, with where and why.

**What exists.** `craft-html` (pinned) has a tolerant tokenizer, and, behind its `flow` feature, a
tag-soup reader with HTML's implicit closes and a small stylesheet reader (type, class and compound
selectors, specificity, source order, the `style` attribute). Both are written into the
word-processing model (`craft-flow`, `craft-wordmodel`), skip `@media`, and have no `:root` custom
properties or `var()`. So the parts exist but aren't reusable as they are.

**The shared parts go to craft-libs** (house rule 16), as two model-free layers of `craft-html`,
each behind its own feature and with no new dependencies, proposed in
`docs/upstream/craft-html-tree-and-css.md` (a draft: nothing is posted without Nova's go):
- **`tree`**: an element tree (`Element { name, attrs, children }`, `Text`) built from the
  tokenizer with the implicit closes and void elements the `flow` reader already knows, capped in
  depth and node count, linear in the input.
- **`css`**: a stylesheet reader (rules with selector lists of type, class and compound selectors,
  `@media (min-width: N px)` blocks, `:root` custom properties, `prefers-color-scheme: dark`
  blocks), and a cascade that gives each tree element its declarations at a width and mode.
  Selectors and at-rules it doesn't read are reported, not guessed.
The `flow` import could later be rebuilt on both; that is the maintainers' call, not ours.

**Until the maintainers answer** (a decision for Nova, below), the two layers are built in this
repo as one crate, `crates/htmlread` (`webcraft-htmlread`), written as a craft-libs crate would be:
no WebCraft dependency, craft-libs' lints and limits, its own tests, so it can move upstream
unchanged. `AGENTS.md` and its `Cargo.toml` say it is waiting to move, citing the RFC.

**WebCraft's importer** (`crates/import`, `webcraft-import`) maps the tree and the cascade onto
the model:
- Elements by tag to `Tag` (unknown ones are reported and their children kept in their place);
  `href` to a site page when it names one of the files read, else an address; `img` with `alt`
  (missing alt is reported and the image marked decorative); text.
- Layout and sizes through **the inverses of what export writes**, each kept beside its
  forward half so the two directions are one table: `export::read_decls` (declarations to a
  `Resolved`, beside `css()`, which writes them) and `style::unresolve` (a `Resolved` and the
  parent's layout to `Layout` and `Length`s, beside `resolve`). A property test exports any site
  and reads it back: the same site, but for names and ids. (Split in two on 11-19 when WC-08c was
  briefed: the CSS text lives in export, not style.)
- `@media (min-width: N px)` to breakpoints named `from-N`; per-breakpoint layout and width to
  overrides.
- `:root` custom properties holding colours to tokens (id from the property, name the same), dark
  values from the `prefers-color-scheme: dark` block, the `body` rule to the theme.
- Layer names from class names (`site-header` → "Site header"); the page title and file name
  to the page.
- `ImportReport`: each thing not kept, with page, element path and the reason.

**In the editor:** File → Open site folder… reads every `.html` file there and `style.css`
(`index.html` first), shows the report in Problems, and saves to a new `.webcraft` file.

**Decided (Nova, 2026-11-19): build here, post later.** `htmlread` is built in this repo now, shaped
to move; the RFC is posted when Nova gives the go, with the working crate to point at. Keeping it
here for good isn't an option without a maintainer's exception (house rule 16).

Briefs: WC-08a (the tree), WC-08b (the stylesheet and cascade), WC-08c (the importer and the round
trip), WC-08d (Open site folder…). Each is written when the one before lands.

## 11. Working with everything else: frameworks, backends and agents (decided 2026-11-19)

**Nova's direction (11-19):** WebCraft should understand and work with as many existing frameworks
as it can, not forget the backend, stay easy to drive from agents (as ArtCraft likes), and, like
everything n3xu5 makes or promotes, be as interoperable as possible.

### 11.1 Principles

- **One model, many edges.** The site model stays the one truth. Everything else is an adapter at
  the edge that reads into the model or writes out of it, in its own module or crate, depending on
  `model` and `export` (never on another adapter).
- **Open formats, published.** The `.webcraft` file gets a published JSON Schema; tokens go in and
  out as W3C Design Tokens (DTCG) JSON; a backend goes out as OpenAPI 3.1 and JSON Schema; pages as
  plain HTML and CSS. A person can always leave with their work in a format other tools read.
- **Never silent.** An adapter that can't express something says so, the way `ImportReport` does:
  page, element and reason, for exports as well as imports.
- **Everything is a command.** What the editor does is an `edit::Command`; agents and scripts use
  the same commands, through the CLI and MCP, judged by the same `Document`. No second API.
- **n3xu5 and ArtCraft beside the mainstream, never instead of it** (Nova, 11-20: "Like for SSO
  solutions we wanna offer n3xu5 alongside normal solutions like google or github"). Wherever a
  person chooses a service (sign-in, hosting, storage, AI), n3xu5's and ArtCraft's own are offered as
  peers of the usual ones, listed with them, on the same open standards, and none is required.
- **Current majors, always** (Nova, 11-20: "We want to always be moving forward with any
  dependencies or industry trends"). Every target pins the major current when it is written,
  checked on the registry, never from memory; when a framework ships a new major, its target moves
  to it, and the real-build and render tests prove the move. Holding back on an older major needs a
  reason written here.
- **Rust app, any output.** House rule 4 is about the app's own code. Writing JSX, Vue, Svelte or
  templates as *output* is text generation, like writing HTML, and is allowed.

### 11.2 Agents (first, because everything else gets easier to test through it)

- `edit::Command` and what it carries become serde-serialisable, with a JSON Schema written with
  `craft-mcp-server`'s schema helpers (one way: no schema-derive crate), published in `docs/`.
- **CLI parity:** `webcraft-cli check`, `webcraft-cli apply <site> <commands.json>`, `webcraft-cli import
  <folder> <site>`, `webcraft-cli schema` beside `webcraft-cli export`, so scripts and CI can do what the
  editor does.
- **`webcraft-cli mcp`, the suite's way** (`craft-control`'s `agents` module, RFC-0015): an MCP
  server over stdio on `craft-mcp-server`, in `crates/mcp` (`webcraft-mcp`), as GridCraft does. Each
  tool call goes to the **open editor window** over craft-control's loopback channel when one is
  running and the ArtCraft Launcher's "Let AI agents use Craft apps" switch names WebCraft (so an
  agent and a person edit one document, and the person sees every change), and otherwise to a
  **headless document** confined to `--automation-read-root` and `--automation-write-root`, checked
  by the shared crate, never by a copy of its own. (That crate, `confine`, hasn't landed in
  craft-libs yet, so the headless route and file tools wait for it: WC-11c.) Tools: open, new and save a site; outline (pages
  and the element tree with paths); get an element; apply commands; undo and redo; check; what fits
  where (WC-10b's trial); export; import a folder. Resources: each page's exported HTML and the
  stylesheet. No network.
- **Names as the suite has them:** the editor's binary is `webcraft` and the CLI's `webcraft-cli`
  (renamed in WC-11a from `webcraft-editor` and `webcraft`), with `apps/webcraft-web` for §9's web build later.

### 11.3 Frameworks

- **Reading them:** any framework's *built* output already opens (WC-08d: point Open Site Folder at
  `dist/`). Next, Tailwind's utility classes read as declarations (a table, the inverse of 11.3's
  Tailwind output). Reading framework *source* (JSX, Vue, Svelte, templates) needs parsers and
  comes later, one at a time, as demand shows.
- **Writing them, in layers, from one site IR:** `export` grows a site IR (pages, the classes and
  rules it already makes, and **shared parts**: subtrees that are the same on every page, like a
  header and footer, found by comparison). Targets render the IR:
  - templates with a layout and partials: Eleventy (Nunjucks), Hugo, Jekyll (Liquid), Astro, and
    askama for n3xu5's own sites (`n3xu5-rs/docs/design/SITES.md`);
  - components: React (JSX), Vue (SFC), Svelte, Solid and standard Web Components, one per page and
    per shared part, importing the one stylesheet;
  - CSS styles: plain classes (as now), CSS Modules, and Tailwind classes (each declaration to its
    utility, arbitrary values where none fits, the rest reported).
- **As built (WC-12a):** `export::site_ir` walks the model once, makes every check and refusal export
  makes, and returns a `SiteIr` (`export::ir`): per page a `PageIr` with its tree of `ElementIr` (tag,
  raw attributes with `class` first, children, model path) and `Node::Text`, the stylesheet and its
  line map. `export::html::render` writes the files and the line map from it, and `export` and
  `export_with_map` are those two calls. Shared parts are found after the pages are built: the leading
  run of top-level elements equal on every page (tag, attributes, text and children; not the model
  path), and the trailing run likewise, never overlapping. They become `Part`s named by the layer name
  (else the tag) and a `LayoutIr` of part indices; every page keeps its whole `body` and gains `content`,
  the range between the runs. With one page or nothing shared there is no layout. The HTML writer does
  not use the parts; templates and components (WC-12b, 12c) will.
- **As built (WC-12b):** `export::targets` (`eleventy`, `hugo`, `jekyll`, `astro`, `askama`, and `Target`
  to pick one) render the `SiteIr`; each is a function from it to files, and `webcraft-cli export --target`
  and the Export dialog choose one. There is one element writer, `html::Writer`, given a `Syntax`
  (`Html`, `Nunjucks`, `Liquid`, `Hugo`, `Astro`, `Askama`) that says how text and attribute values are
  escaped: HTML escaping always, and in a template syntax `{` written as the character reference `&#123;`
  (`}` as `&#125;` too for Astro). A reference works in text and in an attribute value, and needs no
  engine-specific quoting that would itself need escaping; the page a build gives differs from the plain
  export only by those references, which a browser reads as the same text. Titles and the site's name in
  front matter and configuration are written as one quoted string (`"`, `\` and every control character
  or line separator escaped) that YAML, TOML and JSON read alike. Part files are named from the layer name
  as class names are (`class_stem`), made distinct, and a component's name is that in `CamelCase`. Hugo
  also needs `security.allowContent` to read `.html` content, which it denies by default. A site with one
  page, or nothing shared, still gets a layout holding the whole body. `SiteIr` gained `name`.
- **As built (WC-12c):** `Target` gained `React`, `Solid`, `Vue`, `Svelte` and `WebComponents` (ids `react`,
  `solid`, `vue`, `svelte`, `web-components`), each a module of `export::targets` over the same `SiteIr` and the same
  element writer, given five more `Syntax` values. Beyond escaping, the writer asks the syntax three things only: an
  attribute's name (`class` → `className` for React), how a void element ends (` />` in JSX, Vue and Svelte) and an
  attribute every top-level element carries (`v-pre` in Vue). JSX decodes character references in text and in
  attribute strings (React's Oxc transform and Solid's Babel one, both checked by rendering), so `{` and `}` are `&#123;` and `&#125;` as in
  the template targets; Svelte decodes them too; Vue's `v-pre` leaves HTML escaping to do all of it; a Web Component's
  markup sits in a JavaScript template literal, so `` ` ``, `\` and `${` are escaped after HTML. Solid 2 is the current Solid
  (its plugin is `@solidjs/vite-plugin`, its DOM runtime `@solidjs/web`), so that is what the project names. The four
  Vite projects share `targets::vite` (package.json, `vite.config.js` with `build.rolldownOptions.input` for one HTML file
  per page, the mounting HTML); Vue's plugin is told not to turn `src="…"` into imports. Web Components replace
  themselves with their markup when they connect, so the page holds no wrapper element. Real renders (React, Solid, Vue
  and Svelte through their server renderers, Web Components through jsdom) match the plain export for the test site and
  the hostile site; the renderers' own markers are named in `tests/components.rs`.
- **As built (issue 14, Zola):** `Target::Zola` (id `zola`, `Syntax::Tera`, delimiters made inert as askama's) writes
  `config.toml`, `templates/base.html` with `{% block title %}` and `{% block content %}`, `templates/parts/`, a template per
  page (`templates/index.html` for the home page, `templates/pages/<slug>.html` for the others) and a content file per page
  that holds only front matter (`title`, `template`). Unlike every other target, its pages are folders (`about/`, not
  `about.html`): Zola writes every page as `<path>/index.html` and has no setting for anything else (getzola/zola #840,
  #2271). So the target rewrites the site's addresses: a page's file becomes its folder (`/about/`, the home page `/`), and
  every other address relative to the site starts from the root, since a page sits a folder down. Islands are kept as
  they are and their addresses are not rewritten; a Jinja island is kept as a comment, since Tera reads only most of
  Jinja. A `config.toml` beside `templates/` and no `layouts/` is not taken for Hugo; the import reads Zola since issue 18.
  The Export dialog lists its twelve formats in two columns, so it still fits a window of ordinary height.
  Zola can't be installed in the cloud session, so the real build test (`tests/zola.rs`, ignored) runs on a machine with
  `zola`.
- **As built (WC-12d):** `--styles tailwind` (and the Export dialog's "Styles") writes any target with Tailwind 4's utility
  classes. `export::tailwind` holds the one table, both ways: `utilities(property, value)` and `declarations(class, …)`, and a
  property test over generated sites checks that every declaration export writes comes back unchanged. `Css` now also keeps what
  each class declares as data (`SiteIr::rules`, with `SiteIr::theming`, the colours and breakpoints), so `tailwind::restyle` is a
  pass over the IR that replaces each element's `class` and the stylesheet and nothing else. The table follows Tailwind's own
  meaning: `flex-1` is `1 1 0%`, not `1 1 0`, so `flex: 1 1 0` is `flex-[1_1_0]`; a named size (`text-lg`) also sets the line
  height, so a font size is `text-[1.5rem]`; a spacing step is `calc(var(--spacing) * N)` with `--spacing: 0.25rem`, so `gap` and
  `padding` use the scale for whole 4px steps and an arbitrary value otherwise, while widths and heights are never spacing. A
  value with no utility (`align-items: normal`, `display: revert`) is an arbitrary property, `[align-items:normal]`; one the table
  has no row for at all is written so and reported (`Unmapped`, a warning in the CLI). A colour named like something else after
  `bg-` or `text-` (`lg`, `center`) is written `text-(color:--color-lg)`. A breakpoint is a variant named by its id, declared in
  `@theme`; an id Tailwind also uses (`hover`, `min-…`) or that is not a name is written `min-[Npx]:` and not declared. The input
  stylesheet is `@import "tailwindcss"`, `@theme` (breakpoints, then `--color-<id>`), the dark values in an unlayered
  `prefers-color-scheme: dark` block (which beats Tailwind's layered theme), and WebCraft's base rules in `@layer base` followed by
  `revert-layer` rules that put back what preflight resets (heading weight, list markers, link underline, inline images, table
  and button styles; `revert-layer`, not `revert`, because Chromium gives a table cell's padding `0` for `revert`, found by
  comparing). The command-line targets write `tailwind.css` and a `package.json` whose `css` script writes the stylesheet the
  pages link; Astro's own `package.json` runs it before `astro build`; the Vite targets keep `src/style.css` as the input and
  name `@tailwindcss/vite` in `vite.config.js`. Real builds compare the computed layout, size, colour and font values, the box of
  every element and the preflight-restored properties between the plain export and Tailwind's, at the narrowest width, each
  breakpoint and the width under it, in light and dark mode, for the test site, the hostile site and a site with dark colours
  and the elements preflight touches. Named equivalences: a border's `solid` style under preflight with a width of 0 (not
  compared), and spacing steps in `rem` against `px` (equal at 16px).
  The importer reads a Tailwind input (found by its `@import`) as the plain stylesheet it means, and reads utility classes
  through `declarations` before the stylesheet's own rules, at the widths their variants name (the site's `@theme`, Tailwind's
  `sm` to `2xl`, `min-[Npx]`). A class some rule of the stylesheet names is the stylesheet's, never a utility; a class that looks
  like Tailwind's and is not in the table, or has another variant, is reported. A folder with a `tailwind.css` is read through
  it, not through the `style.css` Tailwind built from it.
- **Tokens:** DTCG JSON in and out (Style Dictionary, Tokens Studio and Penpot read it), and a theme
  written as n3xu5's token set (`--bg`, `--fg`, … in `THEMES.md`), so a WebCraft design can theme an
  n3xu5 site.

### 11.4 The backend (declarative, standards out)

- **Forms first:** the model gains `form`, `label`, `input` (its types), `textarea`, `select` and
  submit buttons, with the content and accessibility rules (every control labelled). Exported forms
  are plain HTML that posts without script, so they work with any form handler.
- **The backend is data, like the AI declarative adapter in craft-libs:** `Site.backend` holds
  collections (each a JSON Schema) and endpoints (method, path, input schema, often from a form, and
  one of a fixed set of actions: store in a collection, list or get from one, notify the owner,
  redirect). No code runs from a file.
- **Out, by standards:** OpenAPI 3.1 and JSON Schema files, so any tool can generate clients or
  servers; and **`webcraft serve`**, a runner that reads the site and serves pages and endpoints
  with axum and SQLite through sqlx, which is n3xu5's one way (D-33, `SITES.md`). Other hosts read the
  OpenAPI.
- **Sign-in, by open standards, with n3xu5 beside the usual providers:** an endpoint can require a
  signed-in person. `webcraft-cli serve` signs people in with OpenID Connect (authorization code and
  PKCE), set up from a provider's discovery document, offering **n3xu5** (`https://sso.n3xu5.art`,
  `n3xu5-rs/docs/SSO.md`), **Google** and **any OpenID provider** by its discovery URL, and **GitHub**
  through its OAuth 2 sign-in and user API (GitHub doesn't speak OIDC for people), each as one entry
  in the site's list of sign-in providers, chosen by the designer. Never a login form for another
  provider's accounts; secrets in the server's environment, never in the site file. The relying-party
  code is n3xu5's `crates/oidc-rp` if it is general enough (then offered to craft-libs, house rule 16),
  else a maintained OIDC crate: decided when WC-13 is briefed.
- **The node graph** (§7) is an editor of this same data, not a second format.

### 11.5 Direction from ArtCraft

What ArtCraft says it is going for, and what that means here:
- **"Tangible" surfaces you mold like clay and direct with precision** (its 2026 roadmap): the
  canvas stays direct manipulation first, drawing and reflow (WC-07j/k) before forms and dialogs,
  every drag with a keyboard twin.
- **Every model and provider, no dependence on hosted services, open platforms** (roadmap): no
  service is named in the app; AI help, when it comes, goes through `craft-ai-core` and its
  declarative adapter, and nothing needs ArtCraft's or anyone's servers to work.
- **The suite's shared contracts, not our own:** agents through `craft-control` and
  `craft-mcp-server` (RFC-0015); remote Open and Save through `craft-cloud` (RFC-0024); live
  sessions through the live-collaboration contract when it lands (RFC-0020); the web build on the
  web runtime (`craft-tier-store`, `craft-worker-host`, `craft-runtime`, RFC-0023).
- **More Rust, more speed; tests and CI** (roadmap): as the gate already does.
- **The icon:** the Craft apps' newer icons are an animal drawn like a fine engraving, grey and
  white with hatched shading, on one saturated colour in a rounded square (FigCraft's chameleon,
  VectorCraft's dragon, PhotoCraft's fox, DesignCraft's cat). WebCraft's is a tarantula in that
  direction, on indigo with its web behind it, by Rebolon, who proposed WebCraft on
  storytold/artcraft#3029 (chosen by Nova, 12-23; it replaced the orb-weaver drawn 11-19). It is a
  bitmap, 512 px at most, used from 48 px up. At 32 and 16 px it is a simplified redraw of the
  same spider in its tones (SVG sources beside the PNGs), because the full drawing turns to a
  grey shape there. See `ATTRIBUTION.md` for sources and licence (`assets/icon/`).

### 11.6 Order

WC-11 agents (11a commands as data and CLI parity, with the suite's names; 11b `webcraft-cli mcp`
on craft-control); WC-12 frameworks (12a the
site IR and shared parts, 12b template targets, 12c component targets, 12d Tailwind out and in,
12e DTCG tokens and n3xu5 themes); WC-13 backend (13a forms, 13b backend data and OpenAPI, 13c
`webcraft serve`, 13d the node graph's design). Each is briefed when the one before lands; the
strongest model writes the design parts (13b's data model, 13c's server).

## 12. Coming from, and staying with, other frameworks (Nova, 11-20)

**Nova's direction (11-20):** "We want to be providing solutions for users coming from or continuing
to use other frameworks." Two journeys, both first-class:
- **Coming from** a framework: their project, source and all, opens in WebCraft as a site they can
  keep designing.
- **Staying with** it: WebCraft works inside their project, writing only what it owns, so a
  designer in WebCraft and a developer in their framework can work on one product.

### 12.1 Coming from

1. **Built output** opens today (WC-08: Open Site Folder on `dist/`).
2. **Utility classes** read as styles (WC-12d).
3. **Source**, by syntax, into the model:
   - **JSX and TSX** (React, Preact, Solid, and Astro's expressions) through `oxc`'s parser
     (MIT; the current, fastest JavaScript/TypeScript parser in Rust; craft-libs has none, so this is
     WebCraft's until a second Craft app needs one, then an RFC to move it there).
   - **Vue single-file components, Svelte and Astro** through `webcraft-htmlread`'s tree for their
     markup and each syntax's own delimiters for expressions (`{{ }}` and `v-` directives; `{…}`
     blocks; Astro's front matter and `{…}`), expressions parsed with `oxc`.
     **Decided (11-25, WC-14d):** not htmlread after all. Their markup is read by a reader of the
     importer's own that keeps names' case, `<X />` and every offset (an island is the file's own text),
     into the tree the JSX reader makes, so components, islands and page code stay one way.
   - **Template languages** (Nunjucks, Liquid, Go templates, Jinja/askama) by their delimiters.
     **Decided (11-27, WC-14e):** through the same reader as Vue, Svelte and Astro, with a dialect per
     language: a delimited region is a unit, a block is one island, and a block whose elements don't balance
     makes the smallest element around it an island. Front matter gives `title`, `layout` and `permalink`
     only; any other key is reported, since export writes its own front matter.
   - Static markup and its classes become elements and styles, as the HTML importer does.
4. **Code islands for what can't be drawn.** A loop, a condition, a prop, an event handler, an
   import: rather than drop them, the model gains an island, an element holding verbatim source in
   one syntax (`Tag::Island { syntax, source }`). The canvas shows it as a labelled box; it is moved,
   sized and laid out like any element but not edited visually; export writes it back verbatim into
   targets of the same syntax, and reports it (with a visible placeholder) in any other. An island
   keeps a round trip honest: nothing a developer wrote is lost because WebCraft can't draw it.
   **As built for JSX and TSX (WC-14c2):** `webcraft_import::open_folder` opens a folder as a project when its
   `package.json` names `react`, `preact` or `solid-js` (Solid when `solid-js` is named), and as HTML files and a
   stylesheet otherwise; the editor's Open Site Folder and `webcraft-cli import` both call it. Pages are the files
   under `src/pages/`, `pages/` and `app/` (`page.*` files there), routed by name (`index`, `about/index` and
   `About` are `index` and `about`; `blog/post` is `blog-post`, reported; a `[dynamic]` route is skipped and
   reported). Each file is read with `oxc` (0.160, MIT), up to 128 KiB, on a thread whose stack holds the deepest nesting a
   file that size can have (`oxc` recurses and has no depth limit); its JSX becomes an `htmlread` tree that `page::read`
   reads as it reads HTML, so tags, classes, styles and the content rules are the HTML importer's. A static
   element is an element; an element with a handler, a spread or any attribute that isn't text, an expression
   among the children, or a component that can't be followed (one with props, one from a package, a member tag, a
   cycle, one more than 16 deep, one that holds code of its own) is an island holding the exact text of its JSX.
   A component imported from a path inside the project is followed: its JSX stands where its tag stood, with the
   tag's children where it has `{children}`. The page's own file is kept as page code, with the imports of what
   was followed and of stylesheets taken out and the returned JSX replaced by the marker (a `<div>` with no
   attribute, or a fragment, stays in the code and the marker replaces what it holds), unless the file holds
   nothing but those imports and the function that returns the JSX. The stylesheet is the CSS the pages and
   components import, then what the pages' shell HTML files link, each once, in that order; a Tailwind input is
   read as WC-12d reads it. A project WebCraft wrote for React or Solid opens and exports again byte for byte the
   same, except that a layer name that is in no class survives only through the file of the component that
   held it (`Top.jsx` names its element "Top").
   **As built for Eleventy and Jekyll (WC-14e1):** `open_folder` opens a folder as an Eleventy project when its
   `package.json` names `@11ty/eleventy` (after the frameworks above) or, when it names none, when an Eleventy config
   file is at the top (a project WebCraft writes has no `package.json`), and as a Jekyll project when a `_config.yml`
   or `_config.toml` is at the top. The folder is walked, not a pages folder: Eleventy's pages are the `.njk`,
   `.liquid` and `.html` files outside `_includes`, `_data`, `_site`, `node_modules` and dot folders (an `.html` file is
   Liquid unless the config, read as text, holds `htmlTemplateEngine: "njk"`); Jekyll's are the `.html` files outside
   folders that start with `_`, `vendor`, `node_modules` and dot folders. A Jekyll `.html` file with no front matter is
   read with no delimiters. Markdown pages are read since #185c (§34.4); the other template languages are said once per kind, collections once, and a
   page that stands for many (`pagination`, or `{{` in its name) is skipped. Each file is read by the same markup reader
   as Vue, Svelte and Astro, with a `Nunjucks`, `Liquid` or static dialect (`template.rs`). One pass finds every
   delimited region (`{{ }}`, `{% %}`, Nunjucks' `{# #}`) outside string literals, a second pairs the block tags with a
   stack and a count of the end tags still to come, so a tag that no end tag closes is a tag of its own and nothing is
   searched for again; a region, a raw block or a block that never closes, an end tag with no opener, and nesting past
   256 (blocks and elements together) skip the file with the reason. A region is a unit: the reader's searches (the end
   of a comment, a tag, a `<script>`) skip regions, and a tag, comment or script that holds half a block is refused. A
   block is one expression island; if its elements don't balance, the smallest element that holds it is an island as a
   whole (the whole markup, when that is the top), and the report says so. Setup tags (`set`, `assign`, `extends`,
   `import`, `from`) before or after the markup are the page's code, between pieces of it they are islands; a comment
   or raw tag at the edges goes with the markup. Front matter gives `title`, `layout` and, for Eleventy, `permalink` (the
   one WebCraft writes, `/<page>.html`, is dropped); everything else is reported with its key. The layout of a page is
   followed when it is a document with one title (`{{ title }}` or `{{ page.title }}`), one content slot (`{{ content }}`,
   or Nunjucks' `{% block content %}{{ content | safe }}{% endblock %}`), includes of parts that hold no code, and nothing
   else, through the layouts' own front matter (16 deep, no cycle); otherwise the report names the layout and why and the
   page is its own markup. A plain `{% include %}` of a file in `_includes/` is followed the same way. A Nunjucks page
   that `{% extends %}` a layout has the content block as its markup and the rest as its code; its layout is read for the
   shell (language, stylesheets, title) only, since the page's own code names it and a second copy of what it draws would
   build twice. The stylesheets are the ones the layouts link, from the top of the folder. A project WebCraft wrote for
   Eleventy or Jekyll opens and exports again byte for byte the same, and the Eleventy layout now holds
   `{% block content %}{{ content | safe }}{% endblock %}`, so a page with code that extends it builds with its body.
   **As built for Hugo and askama (WC-14e2):** two more dialects of the same reader, `GoTemplate` and `Jinja`, and two more
   site kinds beside Eleventy and Jekyll, found after them. A folder is a Hugo site when a `hugo.toml`, `hugo.yaml`,
   `hugo.json` or `config.toml` is at the top beside a `content/` or `layouts/` folder, and an askama crate when its
   `Cargo.toml` (read as lines of text, never run) names `askama` under `[dependencies]` (a key, `askama.workspace`, or
   `[dependencies.askama]`) beside its templates folder, which is `templates` or the first of `dirs` in `askama.toml`
   (read the same way; the others, and one outside the project, are said). Hugo's pages are the `.html` files under
   `content/`, `_index.html` being its folder's page and the top one `index`; Markdown, AsciiDoc, Org mode and the other
   content formats are said once each. A Hugo config gives the site's name (`title`) and the language (`locale`, or the
   deprecated `languageCode`), and one that moves folders (`contentDir`, `layoutDir`, `staticDir`, `theme`) or is JSON is
   said. askama's pages are the templates that `{% extends %}` another and that no template extends or includes (every
   template is read to know), named by their file; a template whose `{% extends %}` doesn't name a file in quotes can't be
   told from a part and is said. The lexer is the same one pass: Go's actions end at the first `}}` outside a string
   (`"…"` and `'c'` take a backslash and end before a line break, `` `…` `` is raw and may run over lines, so a string that
   doesn't end on its line refuses the file), a Go comment is `{{/* … */}}` (with trim markers) and nothing else in its
   action, and the pairing is a stack where `if`, `range`, `with`, `define` and `block` open and one `{{ end }}` closes the
   innermost; Jinja is Nunjucks' rules plus `match`/`when`, `let` (a tag that sets something, as `assign` is), `macro`,
   `call` (a block only when an `endcall` is still to come, since askama's is a single tag) and the white-space marks
   `+` and `~`. A Go string literal alone is text (not `'c'`, which is a number). A file's markup can be what a container
   inside it holds: a Hugo template's `{{ define "main" }}`, an askama page's `{% block content %}`; the tags that frame it
   (`extends`, the title block, the two tags of the content block; `define` and its `end`) are the file's skeleton, not code.
   Front matter is `+++` TOML or `---` YAML with `title` and `layout` read (a value over several lines, or in a table, is
   said by its key and nothing inside it is read as a key); an askama page's title is its title block when that holds only
   text. A Hugo page is shown with the template Hugo would choose (its `layout` in `layouts/_default/`, else
   `layouts/index.html` for the home page and `layouts/_default/single.html`; the templates of a section are not looked
   for, and said when one exists) inside `layouts/_default/baseof.html`, which is followed when it is a whole document with
   one `{{ block "main" . }}{{ end }}`, a `{{ .Title }}` title and `{{ partial "x.html" . }}` parts that hold no code, read
   from `layouts/partials/`, and a partial is followed only where a layout draws it (elsewhere it is an island). A
   template whose `main` is `{{ .Content }}` alone makes the page its content file. Any other template with a content file
   that has no body is the page's code, whole, with the marker where `main`'s inside was (export writes it back as
   `layouts/_default/page-<name>.html`, or `layouts/index.html`); one that wraps `{{ .Content }}` once in markup that
   holds no code is followed around a body; one that holds code around a body is kept as one island and the body is
   said not to be kept. A page that is code of its own reads its base for the shell (title, language, stylesheets) only:
   export writes such a page's whole body into the template, so what the base draws around it would come out twice, and a
   page's code can't draw the parts that the plain pages share, which export writes in the base (a limit of the export
   of code, which the real check avoids by keeping the fixture's base free of shared parts). The stylesheet links of a
   base resolve into `static/`. An askama page that is more than `extends`, a title block and a content block is code: the
   whole template with the content block's inside replaced by the marker, its base read for the shell only; a page of
   those three alone has no code, and its base (a whole document with `{% block title %}{% endblock %}`, one
   `{% block content %}{% endblock %}` and includes of parts that hold no code) is followed. Content files of a Hugo
   site are read as Go templates too, so a shortcode (`{{< x >}}`) is an island. The export writes `locale` instead of
   `languageCode` (Hugo 0.158 deprecated it; checked with Hugo 0.170.1, whose build says nothing of `locale`). The
   real checks are the Hugo fixture (opens, builds, exports, builds again, same text on every page, no warning) and the
   askama fixture (`cargo check` of a scratch crate with the README's structs, before and after).
   **As built for Zola (issue 18):** a folder is a Zola site when a `config.toml` sits beside `templates/` and `content/`
   with no `layouts/` (checked before Hugo, so Hugo's `config.toml` rule doesn't take it). Its name is the config's
   `title`. The pages are the Markdown files under `content/`, read for their `+++` TOML front matter alone (`title` and
   `template`; other keys are said), routed as Zola routes them: the top `_index.md` is the home page shown with
   `templates/index.html`, a folder's `_index.md` is that folder's page with `section.html`, `index.md` is its folder's
   page with `page.html`, and any other `x.md` is the page `x` with `page.html`. A file with no `+++` front matter, a
   template that isn't a file under `templates/` (or that would leave it), and the files kept beside pages are said and
   not read. A page's Markdown text is read since #185c2 (§34.4) when it is plain and its template draws it once; other
   Markdown text is said and not kept (the page is what its template draws). Templates are read with the Jinja dialect,
   as askama's are (Tera is near enough for what WebCraft writes: `extends`, named `endblock`s, `include`), from
   `templates/`, and stylesheet links resolve into `static/`. The import is the export read back: the addresses the
   export moved to the root and to folders come back as pages' files (`/about/` is `about.html`, `/` is `index.html`,
   query and fragment kept, `srcset` each address), and an address that is no page drops its leading `/`. A site exported
   to Zola opens and exports to Zola again byte for byte (the test site, the hostile site, the themed site, and an
   island site); a Zola site written by hand opens as far as it holds the same shapes, and says the rest.

5. **Design files and tokens:** tokens in and out as W3C Design Tokens (WC-12e: Tokens Studio,
   Penpot, Style Dictionary); FigCraft documents when its maintainers answer (WC-09).

### 12.2 Staying with

1. **Export into an existing project** (`--into <folder>`): WebCraft writes the target's files where
   that framework expects them and keeps a manifest, `.webcraft/manifest.json`: each file it wrote and
   the hash of what it wrote. A later export rewrites only files it owns that nobody has changed since;
   a changed file is left alone and reported, with WebCraft's new version beside it
   (`about.jsx.webcraft-new`) to compare. It never deletes or overwrites a file it didn't write.
   **As built (WC-14a):** `export::into` (`crates/export/src/into.rs`). The manifest is
   `{ "format": "webcraft-manifest", "version": 1, "site", "target", "styles", "files": { path: sha-256 } }`
   (`Manifest`). `read_manifest` returns `None` when there is none and an error for anything it can't read
   (not JSON, another format or version, a path outside the project or inside `.webcraft`, a hash that is
   not 64 lowercase hex digits, larger than 4 MiB, a folder, a link). `plan(project, files, meta, manifest)`
   (or `plan_project`, `plan_site`) returns a `Plan` of `Entry`s and writes nothing; `apply(&plan)` plans again
   first and writes nothing if the project no longer matches (`IntoError::Changed`), then writes each file as a
   temporary file renamed into place (`craft-atomic`, a new file created exclusively so it never replaces one
   that appeared meanwhile), and the manifest last. The actions are `Create`, `Replace` (ours, hash matches),
   `Same` (already holds exactly this: nothing written; the manifest records it only if WebCraft wrote it before, so a file of the project's own that happens to match stays the project's), `KeepEdited` and
   `KeepExisting` (the file stays, the new version goes to `<name>.webcraft-new`, which is in the manifest
   too so the next export can rewrite it; if a file that isn't WebCraft's is already called that, the
   new version isn't written and the entry says so) and `NoLongerWritten` (left, reported, dropped from the
   manifest only if unchanged). A kept file keeps the hash of what WebCraft wrote, so it stays the developer's
   until they delete it. Paths are plain relative paths (no `..`, absolute path, empty part, backslash, colon,
   control character, or first part `.webcraft`); every file's path is walked one part at a time without
   following anything, and a symbolic link at any part is refused (`IntoError::Link`), as is a file where a
   folder is needed; a folder where a file goes is refused before anything is written. SHA-256 is `sha2` 0.10
   (RustCrypto, the version craft-libs' own crates pin; no craft-libs crate offers it outside a ZIP container
   or a font installer). The CLI has `export --into <project> [--dry-run]`; the editor's Export dialog has a
   second step (a new folder, or an existing project), then for a project the plan (written, left alone, new
   beside), then the report in Problems as "Left alone by the last export". `Files` gained `plan_into` and
   `write_into`, with a default that says it isn't available. Not done: a file changed or a link made in the
   instant between the last look and the write can't be ruled out without `openat`; the look is repeated
   right before each write.
2. **Components that take inputs:** a designer marks an element's text, an image or a link as a prop
   (or a part of a page as a slot), so the exported components take `title`, `children` and so on
   and drop into the developer's app. A model feature of its own, briefed after islands.
3. **Round trips:** a developer's edits come back by opening the project's source again (12.1), and
   islands keep what WebCraft can't draw.
4. **Guides:** a "Coming from …" page per framework in `docs/guides/`: what opens, what becomes an
   island, how to export back into the project.

### 12.5 Code islands, as designed (WC-14b, 2026-11-20)

What a framework page holds that WebCraft can't draw is kept, verbatim, in two places: **islands**
among the elements, and **page code** around them.

- **An island is an element** (`Tag::Island { syntax, source }`): a loop that makes list items, a
  condition, a component with props, a slot, an expression standing for a block. It sits in the tree
  where it stood in the source, has a layer name, a width and a height like any element, takes part in
  layout (as a box the canvas shows labelled "JSX code", "Vue template code", …, at its set size, or
  48 px tall when it has none), and has no children and no text of its own: its `source` is all of it.
  `syntax` is one of `Jsx` (React, Preact), `SolidJsx`, `Vue`, `Svelte`, `Astro`, `Nunjucks`,
  `Liquid`, `GoTemplate`, `Jinja` (askama), and `Html`: the language the source is written in.
  `Html` is an element only (a hand-written tag or `<script>` the model can't draw). It is never
  page code, so it has no marker line. The plain importer keeps each one and lists it; the report
  says the site rates X until the code is replaced. Stylesheet rules the importer can't read stay
  reported, not kept. The HTML target and the template targets (Eleventy, Jekyll, Hugo, askama)
  write an HTML island verbatim; the framework targets report it and write a placeholder. The file
  version stays 1: an older build refuses an `html` island as an unknown syntax, and this build
  refuses a syntax it doesn't know with a sentence, as it does an unknown backend kind.
- **Page code is the rest of a component file** (`Page.code: Option<PageCode { syntax, source }>`):
  the imports, state, handlers and the function around the markup (JSX); the `<script>` and `<style>`
  blocks (Vue, Svelte); the front matter (Astro); the `extends` and `block` lines (template
  languages). `source` holds that text with the page's markup replaced by one marker line,
  `{/* webcraft:content */}` in JSX and the language's own comment elsewhere, so export can put
  WebCraft's markup back exactly where it was.
- **Inline code** (`Hello {name}!`) has no place yet: the model has no inline content (§7). Until it
  does, an element whose text holds code becomes an island as a whole (its full source), reported
  ("its text holds code, so it is kept as code").
- **Export:** a target of the island's syntax writes its source verbatim at its place (re-indented
  to its depth, never otherwise changed), and a page's code with the markup at the marker. Any other
  target writes `<!-- webcraft: JSX code kept in the site file -->` where the island stood and reports
  it, so a plain export is still valid HTML and nothing is silently lost.
- **TSX (WC-14c1):** `Tsx` and `SolidTsx` join the syntaxes, with the JSX marker. The React and
  Solid targets write a TypeScript project (`.tsx` files, a `tsconfig.json`, `typescript` among the
  dev dependencies) when the site holds code in either, and a JavaScript one otherwise; a
  TypeScript project writes JSX code as it is too, since JSX is valid TSX. Types are never stripped.
- **A page with both a layout and code (decided 11-28, WC-14e3):** at the marker, a template target writes what it
  writes for a page without code: the page's own content, inside the target's own layout, so the layout draws the
  shared parts once. Jekyll adds `layout:` to the front matter it writes. Eleventy adds it unless the code holds
  `{% extends %}`. askama writes the own content only when the code extends the base, and otherwise the whole body.
  Hugo's base always wraps the page. Astro wraps the code's markup in `<Base title="…">` and adds its import to the
  front matter, unless the markup is an `<html>` document of its own. The Vite targets mount each page alone and
  write the whole body, as before. The importer follows a layout's body wherever export puts one, so round trips
  hold.
  *As built (WC-14e3, 2026-11-28):* `coded` takes what stands at the marker (`AtMarker::Own` for the five template
  targets, `Body` for the Vite ones). The `extends` tag is found by scanning for `{%`, optional `-+~` and spaces, then
  the word. Astro's page is the code's front matter with the layout's import on its first line, then
  `<Base title="…">` (the title as attribute text), the code's markup with the own content at the marker, and
  `</Base>`; a code whose markup holds an `<html` start tag, or whose front-matter fence is never closed, is written
  as before. On import, an Eleventy or askama page that extends, and a Hugo page that is its own template, are read
  through their layout's body (`baseof.html` for Hugo) as every other page is, and an Astro page with code whose
  markup is its layout's tag has the front matter (less the layout's import and the `const`s only the layout takes)
  as its code, with the marker where the tag's children are (inside a lone `div` among them, as the rule is
  elsewhere); the tag itself is not in the code. The code is the developer's own and is
  never read further: an askama page's code with no `{% block title %}` has no title, and a Hugo template with no
  `{{ define "main" }}` is not wrapped by the base (Hugo wraps only templates that define blocks).
- **Content rules:** an island may stand wherever an element may, except in an image; what it holds
  can't be checked, so the check treats it as opaque, and Problems lists each island once ("code
  WebCraft can't check").
- **Hostile input:** WebCraft never runs island code. It runs when the exported project is built, so
  opening a site file with islands says so in Problems ("this site holds N pieces of code; they run
  when an exported project is built"), and an island's `source` is capped (64 KiB) and kept as text
  everywhere (never parsed into the model).
- **Editing:** an island is moved, deleted, duplicated and laid out like any element; its source is
  edited as text in Properties (a monospace field, the syntax shown, no parsing); "Code island…" in
  Insert asks the syntax and starts empty. Agents and the CLI reach it through the same commands
  (`Add` with an island, `SetIsland { path, source }`), in the published schema.

### 12.3 Order

WC-14a export into an existing project (the manifest; independent of the rest, so first);
WC-14b islands (the model and every crate that reads it: designed by the strongest model);
WC-14c1 TSX as a code syntax, then WC-14c2 JSX and TSX import with `oxc`; WC-14d Vue, Svelte and Astro import; WC-14e template-language
import; WC-14f props and slots; WC-14g the guides. Each briefed when the one before lands, but 14a,
which can go now.

## 13. Type (WC-15, decided 2026-11-28)

Until now text had one property, its size. Every page was set in `system-ui` at line height 1.2,
so a look like the Blueprint preset (`presets/blueprint/README.md`: four font roles, all-caps
condensed headings, spaced mono labels) could only be described, not made.

- **Fonts are chosen once, like colours.** `Site.fonts: Vec<Font>` (`#[serde(default)]`),
  `Font { id, name, families: Vec<String>, generic: Generic }`. `families` is what to try in
  order (at most 8, may be empty); `generic` is the CSS generic family that always ends the stack,
  so a stack that ends nowhere can't be represented. `Generic` is one of `serif`, `sans-serif`,
  `monospace`, `cursive`, `fantasy`, `system-ui`, `ui-serif`, `ui-sans-serif`, `ui-monospace`,
  `ui-rounded`, `math`, `emoji`, `fangsong`, serialised as that keyword. A family name is 1–64
  characters with no control characters and none of `" ' \ ; , { } < >`, and isn't a generic or
  CSS-wide keyword (`inherit`, `initial`, `unset`, `revert`, `revert-layer`, `default`), compared
  without case; anything else is refused with a sentence. Names are always written quoted.
- **One id space for tokens.** A font's `id` follows the page-name rule and becomes `--id` in CSS,
  as a colour's does, so a font and a colour can't share an id. The rule lives in one function
  beside `tokens_ok`, applied where it is.
- **Text properties.** `Style` gains five, each `Option`, inherited as CSS inherits them, and
  skipped when `None` so files without them read and write byte for byte as before
  (`file::VERSION` stays 1):
  - `font`: a font's id. Only fonts of the site: a family is chosen once, never typed on an
    element (one way, and the same shape as DTCG `fontFamily` tokens for WC-12e).
  - `weight`: 1–1000, as CSS numbers it (`700` is bold).
  - `lineHeight`: a multiple of the font size, above 0 and at most 10, written unitless.
  - `letterSpacing`: in `em`, from −1 to 1, written `0.12em`.
  - `case`: `asWritten`, `upper`, `lower` or `capitalize` (`text-transform`: `none`,
    `uppercase`, `lowercase`, `capitalize`). The text in the model stays as typed, so screen
    readers and search read words, not shouted letters.
  Breakpoints still change only layout and width.
- **The theme sets the body.** `Theme` gains `font: Option<String>` and
  `lineHeight: Option<f64>`. Without them the base rules stand (`system-ui, sans-serif`, 1.2).
- **Export.** In `:root`, after the colours, one `--id: "Family", "Other", generic;` per font the
  theme or an element uses, in site order (fonts have no dark value). The theme's `body` rule
  gains `font-family: var(--id)` and `line-height`. An element's rule writes, after `font-size`,
  `font-family: var(--id)`, `font-weight`, `line-height`, `letter-spacing` and `text-transform`.
  A font id the site doesn't have is refused (`ExportError::MissingToken`, as for colours).
- **Large text knows bold.** The contrast check's large text becomes 24 px and up, or 18.66 px
  (14 pt) and up at weight 700 or more, as WCAG says. Weight is inherited; headings and `th`
  count as 700 when nothing sets one (the browser's default; `crates/style` says so once,
  `default_weight`).
- **Font files come from the site's own folder, never a service** (Nova's go, 11-28). A font
  lists its faces, `files: [{ family, src, weight, italic }]`, and export writes one `@font-face`
  per face (`font-display: swap`), deduplicated. `src` is a path inside the site's folder
  (`fonts/Barlow-600.woff2`): no scheme, no `//`, no leading `/`, no `..`, and a `.woff2`,
  `.woff`, `.ttf` or `.otf` file; WebCraft never links a font service (the privacy bar), so this
  is the one way, and SLIM.md needs no entry. WebCraft doesn't copy the files, as it doesn't copy
  images: the designer puts them there. A face of a family the font doesn't list is refused.
  The editor will offer the OFL families in craft-fonts once assets exist.
- **The light/dark switch** (Nova's go, 11-28). `Tag::ModeSwitch { toDark, toLight }` is a
  `<button type="button" data-mode-switch>` holding both labels as `<span data-to="dark">` and
  `<span data-to="light">`; the stylesheet shows the one for the other mode, so the button's
  name is always its visible label and no script rewrites the markup (a framework that redraws
  it keeps working). It holds nothing else. `Theme.remember: Option<String>` is the
  `localStorage` key the choice is saved under (1–64 of `A-Z a-z 0-9 - _ . :`, safe inside a
  script string); without one the choice lasts until the page is left. When any page has a
  switch, export writes:
  - the dark values twice: under `@media (prefers-color-scheme: dark)` for
    `:root:not([data-theme="light"])`, and for `:root[data-theme="dark"]` with
    `color-scheme: dark`; and `:root[data-theme="light"] { color-scheme: light; }`;
  - the switch's rules: hidden until the script has run (`data-mode-js` on the root), and which
    label shows in which mode;
  - one script at the end of every page's `<head>`, in every target (Astro's as `is:inline`):
    before the first paint it applies a saved choice (inside `try`, as storage may be blocked)
    and sets `data-mode-js`; one click listener on the document flips `data-theme` and saves it.
    Its text has no `{{`, `{%`, `{#` or their closings, so no template engine reads it.
  This is the only script plain export writes; it is fixed text, never the designer's.
- **Preview.** `MeasureText` measures with a `TextStyle { size, line_height, letter_spacing,
  case, monospace }` inherited down the tree as font size is: the line height replaces the fixed
  1.2, letter spacing adds its width per character, and the case is applied to the text before it
  is measured and drawn. The canvas draws in egui's monospace font when the stack's generic is
  `monospace` or `ui-monospace`, else its proportional one, and ignores weight and family; the
  status bar's "text widths are approximate" covers it.
- **Text styles wait.** A named set of these properties (DTCG `typography`) is the next step;
  until then identical rules already share one class.

Briefs: WC-15a (model, edit, export, check, with the font files and the switch), WC-15b (preview
and the editor), WC-15c (Tailwind and the importer), WC-15d (the Blueprint preset uses them), in
`docs/gaps.md`.

## 14. Review, handoff and keeping a site (WC-16, decided 2026-11-28)

**Nova's direction (11-28):** "work the review system we're using for my parents' sites into WebCraft, and
WebCraft and their sites should be workable by their Claude sessions, as deeply non-technical people who'll
need and want to make changes and manage hosting." Her answers:
- offer Cloudflare and n3xu5 hosting first, and always seek the widest range of hosts;
- carry as much of the designer-to-client pipeline as possible inside WebCraft: building, handing over and
  maintaining;
- the people a site is for use the Claude desktop app;
- every change is a draft first, and they approve it themselves.

### 14.1 Where it comes from

`WebDev/p0rkch0p` (a client's consultancy draft and a travel site) is the working prototype. Plain HTML
pages carry hooks that a small script turns into a feedback layer:
- **a blank to fill** (`class="fill"`): yellow, click to type, and the guess stays if untouched;
- **a question** (`class="ask"`): a blue box with an answer field;
- **a section to comment on** (`data-note`): a "Comment" button;
- **a slot for a photo or video** (`class="slot"`): click to upload;
- **a dock:** Help, Preview (hides the layer), and Send my notes (name, general comments, files).

Notes autosave in the browser. Each send posts a full snapshot, which is stored, emailed to the designer, and
browsable on an admin page. It works because it asks nothing technical of the reviewer. WebCraft keeps that bar.

### 14.2 The people and the loop

- **The designer** draws the site, marks what the client should fill, answer or supply, and decides what the
  client may change.
- **The client** (and their Claude) answer in the page, change words and pictures, and approve what goes live.
- **The loop:** design → review draft → notes come back → applied (by the designer, or by the client's Claude) →
  new draft → the client approves → live → later changes go round the same loop. Nothing reaches the public site
  without the client's approval, and every live version can be put back with one click.

### 14.3 Review marks, in the model

- **An element may carry one review mark,** plain data beside its tag:
  - `Fill { id, label }` on an element whose text is a guess to confirm or replace;
  - `Ask { id, question }` on an element that stands for a question to the client (it holds the question's text
    and is never exported to the live site);
  - `Note { label }` on a section, which gets a comment button;
  - `Slot { id, label, ratio }` on an image or a box, which asks for a picture or video.

  `id`s are unique within a page, checked like any other rule.
- **Live export writes no review marks:** no class, no attribute, no Ask element. The output is still the product.
  A **review build** writes them as the prototype's hooks, plus the feedback layer.
- **Opening the prototype's pages** reads those hooks back as marks, so two client drafts open
  in WebCraft with their questions intact.

**As built (WC-16a).** In `webcraft-model`: `Element.review: Option<ReviewMark>` (`Fill`, `Ask`, `Note`, `Slot`, JSON
tag `kind`, camelCase), left out of the file when empty.
- **Bounds are refused, placement is checked.** An id (1–64 of `a-z`, `0-9`, `-`), a label or question (1–500
  characters, plain text, not only spaces; only a question may have line breaks), a slot's shape (both sides
  above 0) and an id used twice on a page are refused by `review_ok`, so by opening a file, saving one, and
  `Document::apply`. Where a mark sits is a check problem (`Problem::MarkMisplaced`) rather than a refusal,
  because it changes as a page is written: a blank needs text, a slot needs an image or an element with no text,
  a question has nothing inside it, a comment goes on a section, header, footer, main, article, aside, nav or
  box. A question is not walked by the check, so what is inside it counts for nothing.
- **Commands:** `SetReviewMark { path, mark }`; the schemas list them with these limits.
- **Live export:** no class, attribute or rule for any mark or role, in any target. An element with an `Ask` mark,
  and what is inside it, is not built at all; `targets::Report.left_out` lists each one ("a question for the
  client, not published"), and `webcraft-cli export` prints them as warnings. Every golden is unchanged.
- **The file version stays 1,** as for WC-14b1 and WC-15a: every new field is optional and left out when empty, so
  an older file opens unchanged. An older program that opens a file with roles would ignore them; there is no such
  file outside this repository yet.

### 14.4 The review build, and notes coming back

- **The review build** is the site exported with the marks, a gate page (a shared word, which is theater, not
  security, as in the prototype), and the feedback layer.
  - The layer's script and stylesheet are files WebCraft writes, like the Web Components target's script. They
    are output, not the app, so the Rust-only rule holds for WebCraft itself.
  - They come from p0rkch0p's `draft.js` and `draft.css`, rewritten to read the marks and to send to whatever
    endpoint the host gives (§14.5).
- **Where notes go** depends on the host:
  - a host that runs code (Cloudflare, n3xu5) stores each snapshot and tells the designer;
  - a host that only serves files gets a "Save my notes" file the reviewer can email instead.

  The snapshot format is a published JSON Schema (`docs/schema/review-notes.schema.json`), so any host or script
  can produce it.
- **Reading notes back:** "Open notes…" in the editor, and the MCP tool `review_notes`, read snapshots into a
  **Notes** list beside Problems.
  - Each fill becomes a proposed `SetText` command.
  - Each answer and comment is a note on its element.
  - Each upload is an asset waiting to be placed in its slot.
  - The designer (or Claude) accepts each proposal, which applies it as an ordinary command, with undo, or
    dismisses it. Nothing in a note is applied on its own.

**As built (WC-16b).** `webcraft_export::review(site, &ReviewOptions { gate, notes, uploads })` writes a review draft:
the plain pages and `style.css`, then `review/review.css` and `review/review.js`, which are the files of
`crates/export/assets/review/` exactly as they are. `webcraft-cli export --review [--notes] [--uploads] [--gate]` and the
Export dialog's Review draft choice (its fields are on the second step; a draft always goes into a folder of its own) call it.
- **The pages.** Each mark is written as `data-review` attributes (a blank, a slot and a question have `data-review`
  and `data-review-id`; a blank and a slot `data-review-label`; a slot `data-review-ratio="4/5"`; a comment button
  `data-review-note="<label>"`), never as classes, so the designer's classes and stylesheet are the live site's. A question
  for the client is written where its mark holds it, as the element it was drawn as (or a `div` when that holds no words)
  holding the question's words and nothing else. `<body>` carries `data-review-site` (a slug of the site's name),
  `data-review-page` (the page's slug, which the snapshot needs), `data-review-notes`, `data-review-uploads` and
  `data-review-gate`, the last three only when given. Live export is unchanged; every older golden is as it was.
- **What it refuses.** An address is `https:`, `http:` on `localhost` or `127.0.0.1`, or a path on the draft's own site;
  `uploads` needs `notes`; the shared word is 1 to 64 printable ASCII characters with no space at either end (it is typed into
  a box and sent in a header). Each is an `ExportError::Review` with a sentence. The layer checks the addresses again
  before it uses them.
- **The layer.** Vanilla script and style, every class `wcr-`, no network but the two addresses. A blank is the element's own
  first text, wrapped at run time so anything inside the element stays, and is a text box named by its label; a question is a
  group named by its words with an answer box named by the same words; a comment button is "Comment on <label>" and opens a
  dialog; a slot has a real button, so no dragging is ever needed; the dock is a labelled region with Help, Preview (a toggle
  button) and Send or Save. Dialogs and the gate have `role="dialog"`, `aria-modal`, put everything else out of reach, move
  focus in, keep it in, close on Esc and give it back. Saving, sending and uploads are announced through one polite live
  region, and a button that is busy says `aria-disabled` rather than losing the keyboard. Colours are tokens with a dark set
  for `prefers-color-scheme` (and for a page's own `data-theme`), at least 4.5:1 for text and 3:1 for controls and focus;
  forced colours and reduced motion are followed.
- **Notes.** The notes are kept in the browser per site and page; each send is a whole snapshot
  (`docs/schema/review-notes.schema.json`, `webcraft-cli schema notes`). With no notes address the dock says Save my notes and
  downloads the snapshot; files travel inside it as data URLs, up to 25 MB, and anything beyond is listed by name with a
  request to email it too. The gate is theatre, and the Export dialog tells the designer so, in those words.
- **The check** warns when two sections on a page ask for comments under one name (`Problem::NoteLabelRepeated`).
- **Reading drafts back.** `import` reads `data-review` attributes, and the prototype's `class="fill|ask|slot"` with `data-id`,
  `data-label`, `data-ratio` and `data-note`, as marks. A class alone is not a hook (`slot` is as likely to mean a time slot), and
  a hook that breaks a rule of marks, or sits on an inline element the model doesn't have yet (the prototype's blanks are
  `span`s), is reported and left out. The layer's own link, script and body attributes are dropped without a word.
- **Checked by.** `crates/export/tests/draft.rs` (goldens `tests/golden/review/{saved,hosted}`, refusals, escaping, and a real
  check that serves the draft over `std::net` and records what the layer sends: set `WEBCRAFT_BUILD_TARGETS=1`, and
  `WEBCRAFT_REVIEW_HOLD=1` to keep it serving for a browser); `crates/import/tests/review.rs`; `crates/ui/tests/export_dialog.rs`. An upload's `note` (sent in the address) is at most 300 characters, the most n3xu5's member sites take; the layer cuts a slot's "For: <label>" to that.

**As built (WC-16c).** Notes come back as proposals a person (or the client's Claude, in the window the person watches) accepts or
dismisses. Nothing is applied on its own and nothing is saved in the site file.
- **Reading.** `webcraft_edit::notes` owns the snapshot format's limits (`MAX_TEXT`, `MAX_ENTRIES`, `MAX_UPLOADS`, `MAX_DATA` and the
  rest); `webcraft-mcp` builds `docs/schema/review-notes.schema.json` from them, so there is one place and the published schema is
  unchanged. `read_snapshot(text)` refuses a file over 40 MB, one that isn't JSON or isn't `webcraft-review-notes` version 1, and one
  that breaks a limit, each with a sentence. A file the snapshot lists whose data URL can't be decoded is listed, not a refusal.
  A file's kind is read from its first bytes (PNG, JPEG, GIF, WebP, AVIF; MP4 and WebM are video; anything else is not placed).
  Base64 is the `base64` crate at 0.23 (craft-libs has no decoder in a crate WebCraft could depend on; its `proto` and `docx` use this
  one), and `sentAt` goes through `chrono`. `OpenNotes` keeps the snapshots a person opened (at most 200 MB of files together):
  for each page and reader's name the newest `sentAt` wins.
- **What is still open** is worked out from the site each time: a blank is done when its element holds the words, a photo when its
  slot's image (or the box's first image) is a file named `<slot>-<first eight hex digits of the file's SHA-256>` (the name the file is
  saved under, with a number after it when the name was taken), and dismissed notes are remembered for the session by id and by
  what they said. A video, which the model can't place, is put away when it is saved.
- **`note_id`** is `kind:page:key:reader`, all of it a-z, 0-9, `-`, `:` and `.`: the kind (`blank`, `answer`, `comment`, `photo`, `file`,
  `general`), the page's slug, the mark's id (for a comment the first eight digits of the label's hash, since labels are free text;
  for a photo the slot's id and the file's hash), and the first eight digits of the hash of the reader's name. It depends on nothing
  that changes between listings or between openings of the same notes.
- **Matching.** A blank matches the `Fill` with its id, an answer the `Ask`, a comment the first `Note` with its label (and says when
  several share it), a photo the `Slot`. What is no longer on the page, or on a page that is not in the site, is listed as such with its
  words; a file with no slot is listed as a file; the reader's general comments are one item for the page.
- **Accepting** is one command, so one undo step: `SetText`; for a photo on an image `SetTag` with the file as its source and the slot's
  label as alt text unless the image already has alt text; for a photo on any other element `Add` of an image as its first child. The
  command is tried on a copy of the document first, so a handed-over site's refusal (with its sentence) leaves no file behind. The
  picture is written by `Files::write_image(dir, stem, extension, bytes)`, which saves into `images/` beside the saved site file, never
  over an existing file (the desktop uses `craft_atomic::write_new` and numbers the name when it is taken; the default says it isn't
  available). An unsaved site has no folder, and the note says to save it first.
- **The editor.** File → Open Notes… (one or more `.json` files) and Open Notes Folder… read through `Files::open_notes` and
  `read_notes_folder`; a file that isn't notes is skipped and said in the status line. View → Notes shows the Notes area (a seventh
  area, after Problems in F6's order, with its count in its heading): one list box, whose rows are named
  `<page>: <kind>: <layer>: <words> (<state>)`, with Accept and Dismiss buttons for the active note and its full words below. Arrow
  keys, Home and End move (and select the note's element, opening its page); Enter accepts a proposal; Delete dismisses; after either the
  status line (a polite live region) says what happened and what is next, a refusal stays on the note, and the keyboard stays in the list
  on the next note, or goes to the area's heading when none is left.
- **Agents.** `review_notes` (read only), `accept_note { note_id }` and `dismiss_note { note_id }` join `App::control`'s `TOOLS` and
  the agent-facing list; no tool opens a file by path. Results carry a sentence for the person ("An agent: Changed Headline to “Pages
  you keep”.").
- **Checked by.** `crates/edit/tests/notes.rs` (every refusal, newest wins, file kinds, matching, proposals as commands with one undo,
  a property test, and the sample below), `crates/ui/tests/notes.rs` (the area by keyboard, the files saved, refusals, the tools) and
  `apps/webcraft/src/desktop.rs`'s tests (the real disk). To try it: open `docs/examples/wc16c/chair-co.webcraft`, then File → Open
  Notes Folder… on `docs/examples/wc16c/notes/`.

### 14.5 Publishing: drafts, approval, versions, many hosts

- **A host is a provider behind one interface:** `Host::draft(files) -> DraftUrl`, `Host::promote(draft)`,
  `Host::versions()`, `Host::restore(version)`, and `Host::notes()` where the host keeps review notes. A provider
  says what it can do; WebCraft offers only what it can.
- **First, as Nova asked:**
  - **Cloudflare:** Workers static assets, with a small Worker for notes and drafts, as p0rkch0p's is. It uses an
    API token the client or designer creates, scoped to that site.
  - **n3xu5 member sites:** through an n3xu5 publishing API, which is n3xu5's to build (a request goes to
    n3xu5-rs; until it lands, this provider waits).
- **Then as many as can be added,** each a small provider:
  - a folder;
  - SFTP;
  - any S3-compatible bucket (R2, B2, AWS);
  - GitHub Pages and Codeberg Pages (via git);
  - Netlify and similar (via their deploy APIs);
  - a plain web server over WebDAV.

  Providers that can't hold drafts publish drafts to a second path or bucket. Names in the interface follow
  `standards/naming.md`: factual statements of what WebCraft publishes to, no branding.
- **Draft first, the client approves:** `draft` gives a private link with the review layer. Going live is a
  separate `promote` that **only a person can trigger**: a button in the WebCraft window, or on the draft page
  for the site's owner. An agent can make drafts and ask for approval; it can't approve. Every promote keeps the
  version it replaced, and Restore puts any version back.
- **Credentials** (API tokens, SFTP keys) live in the operating system's keychain (through craft-libs if it
  offers a keychain crate by then; otherwise the `keyring` crate, MIT or Apache-2.0, its reason written in the
  commit, per rule 16), never in the `.webcraft` file, a log or an agent's view. An
  agent sees "connected to Cloudflare, site chair-co-owner" and nothing more.

**As built (WC-16d).** `crates/publish` (`webcraft-publish`) holds the `Host` trait, a folder provider, a Cloudflare provider and the
Worker; it is the only crate that does network and keychain work. The Publish area (View, Publish; F6 reaches it) and
`webcraft-cli publish draft|versions|notes <site>` use it.
- **Two traits.** `Host` is what anyone may call: `capabilities` (`Can { draft, promote, versions, restore, notes }`), `describe`,
  `addresses`, `test`, `draft(&DraftBuild) -> Draft { id, label, url }`, `versions() -> Vec<Version { id, label, when, live, was_live }>`,
  `notes(since) -> Vec<NoteFile { id, json }>` and `upload(key) -> bytes`. `Approve: Host` adds `promote(draft_id)`, `restore(version_id)` and
  `set_up()`. `open_for_reading` returns only the `Host` half; `open` returns both and is named only in `webcraft-ui`. A `DraftBuild` holds
  both builds: `live`, the plain export, and `review`, the review build with the host's `Addresses`. A host that takes no notes (a folder)
  has no addresses, so its draft saves a notes file.
- **A draft carries the live build too.** Promoting must publish the plain site, not the review layer, so a draft stores both: a
  folder keeps `drafts/<n>/` (review) and `staged/<n>/` (plain), a Worker version serves the plain site at `/` and the review build under
  `/_draft/`, which the Worker answers on a version's preview address only (the first label of the address is `<something>-<worker>`),
  never on the live address or a custom domain. Promote copies `staged/<n>/` to `live/` and keeps it in `versions/<n>/` (folder), or deploys
  that version at 100% (Cloudflare); restore does the same for an earlier one. `was_live` marks a version that has been live; one that has
  not is a draft waiting for approval.
- **Where it is kept.** `Site.host: Option<HostRef>` (`Folder { id, path }` or `Cloudflare { id, account, worker }`) is in the file and the
  schemas, left out when empty, so an older file opens and the version stays 1. `Document::set_host` connects and disconnects: not a
  command, not undoable, and undo leaves the host alone.
- **Secrets** are `craft_suite_account::Secret` and `TokenStore` (`Keychain` in the app, `Memory` in tests), under
  `webcraft-host:<host id>:<provider>:<token|readkey|gate>`. The token is typed into a password field, goes into one request and is scrubbed;
  the read key is made by WebCraft (32 random bytes) and goes to the Worker as its secret and to `Authorization` when notes are read; the shared
  word is in the draft's pages anyway. `secrets::redact` blanks every secret and any `Bearer …` from text that came from outside before an error
  quotes it, and the one place a request leaves (`cloudflare/http.rs`) puts the bearer secret in `Authorization` only, follows no redirect and
  reads at most 40 MB. No keychain, no connection: it says so and keeps nothing.
  **Every keychain call has a time limit:** the app and the CLI wrap `Keychain` in `secrets::Timed`, which runs each call on a short-lived
  thread and, after 15 seconds, answers with a sentence saying the keychain may be locked (a thread still waiting is abandoned: it
  returns nothing secret to anyone). A folder host records in `HostRef::Folder.gate` whether a shared word is kept, and with none
  it makes no keychain call at all; Cancel in the Connect dialog doesn't wait for a request, and a test that comes back after Cancel has its secrets removed.
- **Only the window's confirmed button promotes, restores or makes a Worker.** The confirmation (`publish.rs`) names what happens ("Make draft 4 of
  Chair Co. the live site?"), starts on Cancel, closes on Esc, and its confirming button is the only code that builds `Request::Promote`,
  `Request::Restore` or `Request::SetUp`. `webcraft-cli publish` has no such action, the MCP crate does not depend on `webcraft-publish`, and tests read
  those sources and the editor's tool table for the words. WC-16e's `ask_to_publish` will show this same confirmation.
- **Cloudflare calls**, each cited above its call in `crates/publish/src/cloudflare/mod.rs`: account subdomain; R2 bucket create (one bucket per site);
  static-assets upload session, then upload of only the files Cloudflare lacks; Worker version upload (not deployed) with assets, an R2 binding, the
  read key as a `secret_text` binding and the Worker's name as `plain_text`; script subdomain with previews enabled; versions and deployments lists;
  deployment create. A Worker that doesn't exist yet is made, after a confirmation, as a placeholder that answers 503. The tests use a stand-in server
  (`crates/publish/tests/common`); the one real check is `#[ignore]`d and needs `WEBCRAFT_CF_ACCOUNT`, `WEBCRAFT_CF_TOKEN` and Nova's go.
- **The Worker** (`crates/publish/assets/cloudflare/worker.js`): `PUT /_webcraft/uploads?name&note` answers `{"key"}` (25 MB at most), `POST /_webcraft/notes`
  answers `{"ok": true}` after checking the schema's limits (2 MB body, 200 entries, 50 files, lengths, slugs; a file is a key the Worker gave, never
  inline data), and `GET /_webcraft/notes?since=` and `GET /_webcraft/uploads/<key>` answer only with the read key. Writes come only from a preview address
  and its own origin. No email, no admin page. `tests/worker.rs` runs it under Node against a fake R2.
- **Notes back.** "Get notes" reads the host's snapshots, puts each file a snapshot was waiting for inside it as a data URL (`notes::fetch`; a file that
  can't be fetched stays waiting and is said), and opens them in the Notes area like File, Open Notes.
- **Checked by.** `crates/publish/tests` (`folder`, `cloudflare`, `keychain`, `worker`), `crates/ui/tests/publish.rs` (the area, its dialogs and the
  confirmation by keyboard, with the folder provider on a real folder and Cloudflare against the stand-in), `apps/webcraft-cli/tests/publish.rs`, and
  `crates/model/tests/host.rs`. To try it: open `docs/examples/wc16d/chair-co.webcraft`, View, Publish, Connect a host, a folder: `docs/examples/wc16d/published`.

**As built (WC-16f1).** Hosts that just hold files share one layout; the folder is the first of four.
- **`Store`** (`crates/publish/src/store.rs`): `list(prefix)`, `get(path)`, `put(path, bytes)`, `delete(path)`, `exists(path)`, plus `put_many`, `delete_many`
  and `get_many`, which default to one call at a time and which SFTP does in one run (each `sftp` run signs in). Every path is checked as WebCraft checks
  every path (`relative_path_ok`). Limits: 25 MB a file put, 40 MB a file read, 2,000 files a site, 20,000 files in one listing, 250 MB of one site in memory
  while it goes live. `MemoryStore` is the in-memory store the layout is tested on.
- **`FilesHost<S: Store>`** (`files.rs`) is `Host` and `Approve` once: the `.webcraft-host` marker (opening refuses a base whose marker isn't the host's id),
  `drafts/`, `staged/`, `versions/`, `versions.json` and `notes/`. **The folder is `FilesHost<LocalDir>`** (`folder.rs`; `LocalDir` keeps the old atomic writes,
  link refusals and listing), and every folder test passes with its assertions unchanged (only `Setup::Folder` and `HostRef::Folder` gained `live_at_top`).
- **Two layouts, `live_at_top` in the `HostRef`.** Default: the live site is `live/`, and it holds exactly the live version. At the top: the live site is the base
  itself, WebCraft's other parts (marker, drafts, staged, versions, `versions.json`, notes) are under `_webcraft/`, and `versions.json` gains `liveFiles`, the
  files WebCraft wrote. Going live writes the new files, removes only files that were in `liveFiles`, and refuses, before writing anything, a new file whose
  name is one WebCraft didn't write. The list is written (with old and new files) before the files, so a failure part-way leaves nothing unowned. A base that
  has a `live/` (or `_webcraft/`) and no marker isn't adopted. Drafts on a host served over the web (everything but a folder in the default layout) are
  `drafts/<n>-<12 hex characters>/`, with the same token on `staged/`; the Connect dialog says plainly that anyone given a draft's link can see it.
- **SFTP** (`sftp.rs`): the system `sftp`, `sftp -b - -o BatchMode=yes -o ConnectTimeout=20 -P <port> -- <user>@<host>`, the batch on standard input, arguments
  given separately (never a shell), the host, user, port and folder validated in the model and again before running. A path in a batch is double-quoted with
  `"` escaped, and refused when it has a control character, one of `* ? [ ] { } \` (which `sftp` expands or reads specially), or starts with `-` or `~`. Local
  files named in `put` and `get` are `f0`, `f1`… in a private (0700) temporary folder `sftp` is started in, so no local path is quoted. A file goes up as
  `<name>.webcraft-tmp-<hex>` and is renamed over its name (OpenSSH servers rename atomically). A listing is `ls -la`, one run per depth. An unknown host key is
  refused by `sftp`'s own default and WebCraft says to run `ssh [-p port] user@host` once in a terminal; a missing `sftp` is said. A run is stopped after ten
  minutes (and a little more per file). WebCraft holds no SSH secret; only an optional shared word is in the keychain.
- **WebDAV** (`webdav.rs`): `ureq` 3 (non-standard methods allowed for `PROPFIND` and `MKCOL`), answers read with `craft-dav`, `Basic` only over `https` or to this
  computer (checked in the model), no redirect followed, a folder is never `DELETE`d, addresses in a listing that name another origin or fall outside the folder
  are ignored. `PUT` is one request (no `MOVE`, so as atomic as the server).
- **S3** (`s3.rs`): `ureq` 3 and **`rusty-s3` 0.12** for Signature Version 4 (BSD-2-Clause, on the allowlist; its `rustcrypto` signer only). Requests are
  presigned URLs of five minutes (`host` signed, payload unsigned), checked against AWS's worked example in `tests/s3.rs` and, in the stand-in server, by
  signing every request again. A listing is `ListObjectsV2` signed with `rusty_s3::signing::sign`, read with `craft-xml` (no doctype). A signed URL, the key id
  and the secret are blanked from every sentence. Costs: jiff, url and RustCrypto 0.11 beside sha2 0.10 are in the tree.
- **`HostRef`**: `Folder { id, path, gate, live_at_top }`, `Sftp { id, host, user, port, path, gate, live_at_top }`, `WebDav { id, url, user, gate, live_at_top }`,
  `S3 { id, endpoint, region, bucket, prefix, path_style, gate, live_at_top }` (tags `folder`, `sftp`, `webdav`, `s3`). `gate` (new on the three) says whether a
  shared word is kept, as it does for a folder, so a host with no secret makes no keychain call. Secrets are `password` (WebDAV, when it has a user name),
  `accesskey` and `secretkey` (S3) and `gate`, under `webcraft-host:<id>:<provider>:<what>`. Everything is checked on file open; the schemas are re-blessed.
- **Checked by** `crates/publish/tests/{files,sftp,webdav,s3,hosts_secrets}.rs` (a fake `sftp` the test writes; stand-in servers on `std::net`), `crates/model/tests/host.rs`,
  `crates/ui/tests/publish.rs`. Ignored, local-only real checks: `sftp` against a local `sftp-server` (`sftp -D`, no network; run and passing),
  WebDAV and S3 against a server the person runs on this computer (`WEBCRAFT_TEST_WEBDAV_URL`, `WEBCRAFT_TEST_S3_*`; not run: none installed).

**As built (WC-16f2).** A git branch is a `Store`, so GitHub Pages and Forgejo or Gitea Pages reuse `FilesHost` as it is; Netlify is a `Host` of its own.
- **`GitStore<F: Forge>`** (`crates/publish/src/git.rs`) holds what every git service shares; a `Forge` is what differs (`head`, `tree`, `blob`, `push`, `check`).
  Nothing is kept between calls: each starts by reading the branch's head, so a read is of the branch as it is now. **`put_many` and `delete_many` make one
  commit each** (`put` and `delete` are those with one file), with the message `Store::note` gave ("WebCraft: draft 3", "WebCraft: make draft 3 live"). A file already
  as it should be (its git blob id, SHA-1 of `blob <n>\0<bytes>`, is the tree's) is left out of the commit, and a write that would change nothing makes none. A draft
  takes three commits (the plain copy, the review copy, the list), going live up to four, and the first write one more for the marker; each is a Pages build on a host
  that builds on push.
- **No force, ever.** A write that would not fast-forward changes nothing and is refused with a sentence ("Someone else added to the branch main while WebCraft was
  working, so WebCraft stopped and changed nothing on it..."); the next call reads the branch again. GitHub: the ref is moved with `force: false`; the page doesn't say
  which status a refusal has (409 or 422), so on either the branch is read again and, if it is no longer at the commit WebCraft built on, that is the sentence.
  Forgejo and Gitea: the change-files call has **no** fast-forward check (the server commits on the head it finds), so WebCraft reads the branch again right before the
  call and refuses if it moved, and every `update` and `delete` carries the file's `sha`, which the server refuses when the file changed. A push in the instant between
  that read and the call that touches none of WebCraft's files lands under WebCraft's commit and loses nothing. `force_push`, `new_branch`, `author` and `committer` are never sent.
- **Owned files only.** `live_at_top` is always on for a branch: the site is at the top of the host's `folder` (empty: the repository's top), WebCraft's own files are in
  `_webcraft/`, a README or `CNAME` is kept, a new file named like one WebCraft didn't write is refused before anything is written, and `.git` is never a name. A link
  or submodule in the tree is listed as a link and never read or written over.
- **Connecting commits nothing.** `FilesHost::open_lazily` opens a host whose marker isn't there yet (refusing a `_webcraft` folder that isn't WebCraft's, and a marker
  that names another host) and writes the marker with the first draft, promote or restore; `Store::check` lets a branch's Test read the repository and branch instead of writing
  and removing a probe file. Test says whether the token can write (`permissions.push`), and that the repository isn't archived.
- **GitHub calls** (`github.rs`, each cited above its steps): ref, commit, recursive tree, then per file a base64 blob, a tree on `base_tree`, a commit with the head as its
  parent, the ref moved without force; `GET /repos/{owner}/{repo}` for the test. Headers `Accept: application/vnd.github+json`, `X-GitHub-Api-Version: 2026-03-10`, `User-Agent`.
  GitHub's content-creation limit (about 80 requests a minute) is one sentence; a site of many new files may need two tries.
- **Forgejo and Gitea calls** (`forgejo.rs`): branch, recursive tree by pages, blob, and `POST /repos/{owner}/{repo}/contents` with `ChangeFilesOptions` (`create`, `update`
  and `delete` with the file's `sha`), under `/api/v1`, `Authorization: token <token>`; it assumes Gitea 1.20 or newer or any Forgejo, and says so when the call is 404.
- **Netlify** (`netlify.rs`): a draft is **two** unpublished deploys, `draft: true` and `async: true`, titled "WebCraft draft N review" (what the person is shown, at the
  deploy's own address) and "WebCraft draft N" (the plain site; its id is the draft's). Two, because going live restores a deploy as it is and the review layer must never go live.
  Per deploy: the digest manifest (SHA-1, `/path`), poll until `prepared`, `PUT` only the files in `required` (a file whose SHA-1 Netlify has isn't sent), poll until `ready`.
  Make live and Put back are `POST /sites/{id}/deploys/{deploy}/restore`, then the site is read to confirm. Only a plain draft can be made live; only a deploy that was live
  can be put back. Versions are the site's deploys (WebCraft's plain drafts, and any earlier deploy that was live). Netlify allows 3 deploys a minute and 100 a day, so a draft
  every 40 seconds, about 50 a day. A Netlify deploy is the whole site: making one live replaces files that aren't WebCraft's, which the dialog says. Netlify has no notes store:
  `Can.notes` is false and a reader's draft saves a notes file.
- **`HostRef`**: `GitHub { id, owner, repo, branch, folder, gate }`, `Forgejo { id, base, owner, repo, branch, folder, gate }`, `Netlify { id, site, gate }` (tags `github`, `forgejo`,
  `netlify`), checked on file open (names as each service allows, a branch as `git check-ref-format` does and never starting with `-`, a folder with no `..`, `//`, `.git` or control
  character, a server address as WebDAV's), left out when empty or false so an older file opens unchanged, and in the re-blessed schemas.
- **Tokens** are `secrets::TOKEN` under `webcraft-host:<id>:<github|forgejo|netlify>:token` (and a shared word as `gate`), read through `secrets::need` on the `Timed` keychain only
  when a host opens. They are sent only in `Authorization` by `api.rs`, the one place these requests leave: no redirect followed, answers capped (40 MB; a file's base64 and its
  declared size are checked), every sentence that quotes the service goes through `secrets::redact` with the token, and a connection that fails its test is forgotten from the keychain.
  The dialog says the exact scope for each: GitHub's fine-grained token with Contents "Read and write" on one repository, the server's access token, and that Netlify's can't be scoped
  (use a separate account for the site). Turning on Pages is the person's job and WebCraft changes no repository setting.
- **Sentences**: 401, 403, 404 ("not found, or the token can't see it"), 409, 422, 429 and GitHub's 403 rate limits (`x-ratelimit-remaining: 0`, `retry-after`), 5xx and redirects.
- **Checked by** `crates/publish/tests/{github,forgejo,netlify,git_connect}.rs` against stand-in servers on `std::net` (`tests/gitrepo` keeps a git repository in memory),
  `crates/ui/tests/publish.rs` (the dialog by keyboard; a GitHub branch connected, drafted and made live) and `crates/model/tests/host.rs`. Ignored, needing a token and Nova's go:
  `a_real_throwaway_repository` in `github.rs` (`WEBCRAFT_TEST_GITHUB_REPO`, `_TOKEN`) and `forgejo.rs` (`WEBCRAFT_TEST_FORGEJO_BASE`, `_REPO`, `_TOKEN`), and `a_real_throwaway_site`
  in `netlify.rs` (`WEBCRAFT_TEST_NETLIFY_SITE`, `_TOKEN`). The first real run should confirm: GitHub's refusal status for a non-fast-forward, Netlify's `title` query on a file-digest deploy
  and that restoring a draft deploy publishes it, and Forgejo's `permissions.push` for a repository-scoped token. A draft's link for a branch is a description of where the files are, not a web
  address: the Pages address depends on the person's settings.
- **Dependency:** `sha1` 0.10 (RustCrypto, MIT OR Apache-2.0, no default features, sharing `digest` 0.10 with `sha2`), because Netlify's API asks for SHA-1 digests and git's blob ids are SHA-1; craft-libs has none.

### 14.6 Handing over, and the client's Claude

- **Who may change what:** the designer sets it per element and per token:
  - **free:** anyone changes it;
  - **content:** the words, pictures and links change, the layout and styles don't;
  - **locked.**

  A site handed over in **content mode** keeps its design however it is edited: the editor greys out what is
  locked, and `Document::apply` refuses a command that touches it, for people and agents alike, with a plain
  sentence ("The colours are part of the design Nova made; ask her to change them.").
- **The handover bundle:**
  - the `.webcraft` file;
  - the connected host, whose credentials stay in the designer's keychain until the client connects their own;
  - a **site guide**: a short plain-language file (`SITE-GUIDE.md`) written from the site. It says what the site
    is, what may be changed, the brand's words and colours, who to ask, and how to publish. The client's Claude
    reads it first, and WebCraft's MCP server offers it as a resource.
- **The client's Claude** (Claude Desktop with WebCraft beside it, using `webcraft-cli mcp` to the open window,
  WC-11b):
  - **tools that speak in the client's terms:**
    - `pages`;
    - `find` (by visible text);
    - `change_text`;
    - `replace_picture`;
    - `add_section_from` (a section like an existing one);
    - `review_notes`;
    - `make_draft`;
    - `ask_to_publish` (the person approves in the window);
    - `versions` and `restore`.
  - **The person watches every change** happen in the WebCraft window, and undo is there.
  - **Answers in plain words:** tool results carry a sentence for the person.
- **Simple mode** in the editor, for the client: pages, the canvas, the text and picture properties, Notes, and a
  Publish panel (draft link, approve, versions). Nothing else shows unless asked for.

**As built (WC-16a).** `Element.role` and `Token.role` are `Free` (the default, left out of the file), `Content` or
`Locked`; `Site.handover` turns them on. With it off nothing is judged. With it on, `Document::apply` judges every
command against the roles of what it changes before changing anything (`crates/edit/src/roles.rs` is the one place):
- **Roles don't pass down.** A locked element has its own data locked and so does its list of children (nothing is
  added to it, taken out or moved in it); what is inside has the role it was given. The page itself has no role.
- **Content** may change its text, an image's source and alt text, and a link's target (`SetText`, and `SetTag` to
  another image or link); anything else is refused. A content colour has no words, so it is as locked as a locked one.
- **Removing, moving or copying** an element that is, or holds, anything but free is refused, as is adding anything
  that carries a role, so a command can't bring a new role in. A page that holds a protected element can't be
  removed; a page a locked link points to can't be renamed; a colour or font a protected element uses can't be
  renamed. Redrawing a drawing (`Unlayout`, `ApplyProposal`, `SetLayout` out of a drawing) needs every child free.
- **Roles and the handover are the designer's to set.** `SetRole`, `SetTokenRole` and `SetHandover` carry
  `designer: bool`, refused while the site is handed over unless it is true (handing a site over, from off to on,
  needs nothing). **The flag is `#[serde(skip)]`:** it is never written to or read from JSON, so a command that comes
  through MCP, `webcraft-cli apply` or a file always has it false, and only code that builds the command itself, as
  the editor will for the person at the window, can set it. The command schema doesn't list it.
- **Undo can't reach past it.** A `SetRole`, `SetTokenRole` or `SetHandover` that applies while the site is, or
  becomes, handed over empties the undo history, so nobody can undo the designer's say-so.
- **Refusals are sentences for the client,** such as "“Hero” is part of the design and is locked; ask the
  designer to change it." (`EditError::Protected`).
- **Site-wide commands have no role, so while handed over they are the designer's outright** (no flag is needed
  to refuse them): `SetTheme`, `AddFont` and `RemoveFont`, every breakpoint command, `SetPageCode`, `SetIsland`,
  and an `Add` whose tree holds code. Sentences: "The site's colours and type are part of the design; ask the
  designer to change them." and "Code can only be added or changed by the designer; ask the designer." Colours
  stay governed by their own roles. Still allowed: the site's name and language (`EditSite`), moving, adding, renaming
  and removing pages (the protected-link and protected-element rules still apply), and `SetReviewMark`, since
  marks are review, not design.

**As built (WC-16e).** The designer's side, simple mode, the site guide and the client's tools.
- **Fields and commands.** `Site.designer` (one line, at most 300 characters) and `Site.handover_note` (at most 4,000), optional, plain text, left out of the
  file when empty and judged on every read and write (`FileError::BadHandover`). `Command::SetDesigner { who }` and `SetHandoverNote { note }` carry the designer's
  flag like `SetRole`. **The flag now guards all five designer-only commands whether or not the site is handed over,** and `SetHandover` in both directions
  (WC-16a let anyone turn the handover on; no agent path may, so that changed, with its tests). The flag is `#[serde(skip)]`, so no JSON reaches it, and each
  of the five is a barrier in the undo history while the site is, or becomes, handed over. A scan test shows only `crates/ui/src/handover.rs` builds `designer: true`.
- **The designer's UI.** Properties, "Who may change this" (three radios, and "Include everything inside it", on by default, because a role doesn't pass down and
  a locked section whose words stay open would be no lock); each colour has the same choice in Site settings. Site, "Hand over…" lists what stays open and what is
  locked, takes "Who to ask" and a note, writes the guide first (a failed write changes nothing) and then applies the designer's line, note and handover; it
  needs a saved site. Site, "Take back the design" asks first, starting on Cancel.
- **The guide** (`webcraft_edit::guide::site_guide`) is Markdown made from the site alone, golden-tested (`crates/edit/tests/golden/site-guide.md`). Names and
  titles are flattened to one plain line, so nothing in a site can add a heading or a link. The host is named in words with no account or path. `Files::write_guide`
  writes `SITE-GUIDE.md` beside the site file, that name only, over a file of that name only when its first line is WebCraft's own mark, through a temporary file
  and a rename.
- **Simple mode** is View, Simple mode. It is on when a handed-over site opens, and the person's own choice is kept per computer. It shows Pages, the canvas,
  Properties cut to words (a picture's description and a Replace picture button, a link's words and address), Publish, and Notes when notes are opened; it hides
  Layers, Code, Problems, Insert, the Site menu, Open Site Folder, Export, the element commands and every layout, size and style property. A line at the top
  says what can be changed and who made the design. A locked part has a padlock on the canvas, "Locked: part of the design" on its node, and greyed-out fields
  with the reason.
- **The tools** (`App::control`, `crates/mcp`): `pages`, `find`, `change_text`, `replace_picture`, `add_section_like`, `make_draft`, `ask_to_publish`,
  `publish_status`, `ask_to_put_back`, `versions` and `site_guide`, each result with a `said` sentence. Changes go through `Document::apply` with no flag. The guide is
  also the MCP resource `webcraft://site-guide`, the first resource, read by `webcraft-cli mcp` from the open window.
- **Asking.** `ask_to_publish` and `ask_to_put_back` open the Publish area's own confirmation with "Claude asks:" in its title and question, the keyboard on Cancel
  and Esc declining; they send nothing to the host. `publish_status` says `waiting`, `approved` or `declined`, and what came of an approval. A second ask is refused
  ("The person is still deciding about the last one."). `make_draft` and `versions` return at once, because the window's thread can't wait on the network; the link
  and the list come with `publish_status` and a second `versions`. `replace_picture` opens a dialog in which the person chooses the file (`Files::choose_image`);
  its file is read by what it starts with and saved under `images/`, never over a file.
- **Checked by** `crates/ui/tests/handover.rs` (by keyboard), `crates/ui/tests/client_tools.rs` (each tool, and a sweep of every tool name, guess and argument, and of command
  ids), `crates/mcp/tests`, `apps/webcraft-cli/tests/mcp.rs` (the resource) and `docs/guides/claude-desktop.md` for people.

### 14.7 Order

- **WC-16a:** review marks and edit roles in the core crates (model, edit, check, export, schema).
- **WC-16b:** the review build and the feedback layer, plus reading the prototype's hooks back.
- **WC-16c:** notes in: the schema, "Open notes…", the Notes list, proposals as commands.
- **WC-16d:** publishing, with the `Host` interface, versions, keychain credentials, and folder and Cloudflare
  providers.
- **WC-16e:** the client's side: simple mode, the site guide, and the client-facing MCP tools.
- **WC-16f:** more hosts (SFTP, S3-compatible, git pages, WebDAV, deploy APIs), one provider each.
- **WC-16g:** n3xu5 member sites, briefed in `docs/gaps.md`; waits on n3xu5-rs RS-118 to RS-123.
- **Then:** two client sites move into WebCraft (open, mark, hand over).

16a first, since everything stands on the marks and the roles. Each brief is written when the one before lands.

## 15. Rated building blocks (WC-17, designed 2026-11-30, the notation decided 2026-12-01)

**Nova's words (11-30):** *"We do want standardized widgets/functions/related tests/third party features with
noted security/accessibility scores based on n3xu5 standards (which we've previously determined are expressed
similar to Ingress Protection standards)."*

### 15.1 Where it comes from

- **The earlier decision wasn't found.** The Vault (`00-ecosystem/20-n3xu5/00-core/`: `standards-system.md`,
  `standards/`, `checks/`, `governance/`, `reports/`), `~/DevOps/STANDARDS.md`, n3xu5-rs `docs/` and this file
  were searched on 11-30 for "ingress protection", "IP rating", "IP code", "IEC 60529", "rating", "score" and
  "notation". None says that n3xu5's standards are expressed as IP-style codes. The notation below is therefore
  **new**. It was provisional until 2026-12-01, when Nova handed engineering and standards decisions to the
  agents, and it is now decided (§15.7). If an earlier decision turns up, the two are reconciled here by amendment.
- **What it stands on:**
  - **Accessibility:** the Vault's `standards/accessibility.md` (n3xu5.accessibility 0.2.0, rules AX-01 to
    AX-20, WCAG 2.1 AA required and 2.2 AA where it costs nothing), enforced by `checks/check_accessibility.py`;
  - **Security and privacy:** n3xu5 has no written web-security standard in the Vault. The anchors are in code
    and design: the page CSP in n3xu5-rs `crates/site/src/headers.rs` (`PAGE_CSP`: `default-src 'self'`, scripts
    only from the page's own origin, nothing inline), the always-on headers beside it, the protection modes
    (n3xu5-rs `docs/design/PROTECTION-MODES.md`: Shielded means working in Tor Browser at Safest, with no
    JavaScript needed), §13's rule that font files never come from a service, and the privacy bar (Signal-level
    privacy, Proton-level ease);
  - **The standards system's rule:** "the promotion path is: add a check". So every level below is decided by
    a check a machine runs, and a level whose check can't run on a widget is not passed.
- **What the rating is not.** n3xu5.accessibility says a clean check is "not a conformance claim". The rating
  inherits that: a high accessibility digit says which automated checks pass, never that a screen reader works.
  A person's pass is recorded beside it (the `M` letter), dated, and never raises a digit.

### 15.2 The notation

It is shaped like an IEC 60529 IP code: a prefix, one digit per axis, `X` for an axis not rated, and letters for
facts that aren't grades.

```
AS 4 2 - J D
│  │ │   └── letters: facts about the widget, not grades (J, T, D, M)
│  │ └────── security and privacy digit, 0 to 4
│  └──────── accessibility digit, 0 to 5
└─────────── prefix: Accessibility, Security
```

Written without spaces: `AS42-JD`, `AS5X`, `ASX0-T`. The prefix is `AS` rather than `IP` so that it can't be
mistaken for an IEC rating or an internet address. **Each digit is a ladder:** a level is reached only when its
checks and every lower level's checks pass. `X` means "not rated": no run on record, or the widget is code
WebCraft can't check. `0` means rated and failing the first level, which is a result, not a gap.

**Accessibility digit (A):**

| A | Name | Checks (all machine-run; every lower level also passes) |
|---|---|---|
| 0 | Fails | Rated; a level-1 check fails. |
| 1 | Structure | From the exported fixture, no browser: WebCraft's `check` reports nothing for the widget, and AX-08 to AX-14 and AX-17 hold (one `h1`, no skipped level, `lang`, title, alt, labels, link text, no positive `tabindex`). |
| 2 | Contrast | In the browser, from computed styles, in every mode the fixture has (light and dark, and high contrast where the preset ships it): AX-03 and AX-04 for text, AX-05 for boundaries. No state the reader reaches shows a frame from another origin, whose insides the browser doesn't let the run read (amended 12-02: what the run can't see is never counted as passing, so such a frame keeps A at 1). |
| 3 | Operable | Driven by keyboard alone in the browser, by the widget's test script: everything operable is reached by Tab in visual order (AX-15); focus is visible at 3:1 or more (AX-16); the named WAI-ARIA pattern's keys do what the script says; Esc returns focus where the pattern says; nothing traps focus. With reduced motion emulated, nothing animates (AX-18). With scripts off, the content and actions still work, or the widget is hidden and nothing is lost (AX-20). |
| 4 | Exposed | The browser's accessibility tree, in every state the script reaches: each control's role, a name that starts with its visible label, and its state and value, as the pattern says; a change away from focus reaches a live region where the pattern says it should. At 320 CSS px wide nothing scrolls sideways, and at 200 % text nothing is clipped. |
| 5 | 2.2 extras | WCAG 2.2 AA's machine-decidable additions, and the rest of the decidable rules: targets at least 24 × 24 CSS px or spaced as 2.5.8 allows; focus not hidden behind the fixture's sticky header (2.4.11); anything a drag does is also in the script by click and by keyboard (2.5.7); under emulated forced colours, focus and boundaries stay visible; between states, something other than colour changes (AX-19). |

**Security and privacy digit (S):**

| S | Name | Checks (all machine-run; every lower level also passes) |
|---|---|---|
| 0 | Fails | Rated; a level-1 check fails. |
| 1 | Declared | Hostile text (in the designer's fields and in anything a reader types) comes out escaped in every target; the output has no inline event handlers and no `javascript:` addresses; every origin the browser contacts, in every state, is one the widget's record lists; another origin's script is pinned with `integrity` where its provider serves fixed files, and the record says why where it doesn't. |
| 2 | Reader's choice | Until the reader acts (a click, a submit), the browser contacts only the page's own origin and nothing sets a cookie or stores anything for another origin; the text the reader acts on names where it goes, as the record says. |
| 3 | Same origin | Served with n3xu5's `PAGE_CSP` unchanged, no state of the widget causes a CSP violation, and the browser contacts only the page's own origin in every state. What it stores on the reader's device is only what its record lists (a preference), and nothing that tells one reader from another. |
| 4 | No script | With scripts off, the widget does its job in every state (not merely hides), and it stores nothing. It works under `PAGE_CSP` with `script-src 'none'`: ready for a Shielded space. |

**What a reader types** (2026-12-25): a static page shows nobody what was typed in it, so there is one way that text comes back, and it is `serve`'s. For an entry with
fields the run makes the page that `serve` would answer with (`webcraft_rate::data::sent_back`): each field starts from what was sent and a line repeats it, all of it hostile.
The text has to be there and be only text. Before, such an entry stopped at S0 since nothing had tried it, and a site with a form was said to fail.

**Letters (facts, always shown when true, in this order):**

- **J**: needs JavaScript for some of what it does.
- **T**: contacts another origin at some point; the record lists each origin and what it receives (at least the
  reader's IP address and, unless the referrer policy stops it, the page's address).
- **D**: stores something on the reader's device; the record lists the keys.
- `J` and `D` are also shown when a frame from another origin could run script or store data out of the run's
  sight (amended 12-02): a letter is left off only when the run has seen that it doesn't apply.
- **M**: a person has checked it with a screen reader and by hand; the record has the date, the tools and what
  they found. It never changes a digit.

### 15.3 What is rated, and how a rating is made

- **Three kinds of entry, one catalogue** (`catalogue/` at the repository root, one folder per entry):
  - **elements:** each of WebCraft's own tags as export writes it (a heading, a link, an image, the mode switch);
  - **widgets:** standard compositions built from them and kept as a small site fragment that Insert places (a
    navigation bar, a card, a question-and-answer list on `details`/`summary`, a contact form once forms exist,
    the review layer);
  - **third-party features:** anything that brings another party's code or requests (a video embed, analytics,
    a payment form, a map).
- **Each entry's folder holds:**
  - `entry.json`: id, kind, name, the WAI-ARIA pattern it follows (if any), and for third-party features the
    provider, the origins it contacts, what each receives, what it stores, the CSP additions it needs, and a link
    to the provider's terms;
  - `fragment.webcraft`: what Insert places (for elements, a one-element fragment);
  - `script.json`: the test script as data, a list of steps (`press Tab`, `expect focus "Menu"`, `press Enter`,
    `expect expanded true`, `click "Play here"`, `expect origin www.youtube-nocookie.com`), run by one fixed
    driver. No entry carries code of its own;
  - `rating.json`: the record, written only by the rating run (below). It holds the code, each check's result
    (`pass`, `fail` or `undecided`, with a sentence), the date, WebCraft's commit, the browser's version, a hash
    of the fixture's exported files, the origins seen, the storage keys seen, and any manual passes.
- **The run, `cargo xtask rate [entry]`:** exports each entry into a fixture page (the fragment inside a page
  with a `main`, an `h1`, a sticky header and every mode of the Blueprint preset), serves it on `127.0.0.1` with
  `PAGE_CSP` (and again with `script-src 'none'`), drives it in headless Chromium through the same
  `puppeteer-core` set-up `crates/export/tests/tailwind.rs` already uses, and writes `rating.json`. The driver's
  JavaScript is fixed text inside the Rust test helper, as `tailwind.rs`'s is. It uses its own empty browser
  profile.
- **Ratings can't be typed in.** `rating.json` is written by the run, and `cargo xtask ci` (which has no
  browser) fails when an entry's exported files no longer match the hash in its record ("re-rate this entry:
  `cargo xtask rate <id>`"), and re-runs the level-1 checks itself. A lowered rating is committed like any
  other; a raised one needs the run that raised it.
- **The accessibility rules have one owner.** The AX rules are the Vault standard's; WebCraft's `check`
  already decides several of them from the model (no `main`, no `h1`, skipped headings, contrast). The level-1
  checks extend that same `check`, each `Problem` naming the AX rule it decides. A test, skipped when the Vault
  isn't on the machine, runs `check_accessibility.py` on the same fixtures and fails if the two disagree, so the
  Rust checks can't drift from the standard's checker.
- **Third-party ratings age.** A provider changes its code without telling anyone. A third-party record is
  dated; the editor says "rated N days ago" and, after 90 days, "may have changed; re-rate it". Rating a
  third-party feature contacts that provider from the machine that runs it, which is why it's a separate,
  `#[ignore]`d run (`cargo xtask rate --third-party`).
- **Ratings are of the plain HTML export.** The framework targets write the same element markup (WC-12c checked
  computed styles equal), so the rating carries over. A target that writes a widget's markup differently is
  rated as its own entry.

### 15.4 Pages, sites, islands and edits

- **A page's rating is its weakest entry's, per axis**, as an enclosure is as tight as its worst seal, with
  every entry's letters joined. A site's is its weakest page's. Problems says which entry sets each digit:
  "This site rates AS12-JTD because of Video (YouTube) on About".
- **An `X` stays `X`.** A code island, page code, or anything imported that isn't a catalogue entry is unrated,
  so a page holding one rates `X` on both axes and says why. That is the honest answer for code WebCraft can't
  check (§12.5), not a penalty.
- **Edits:** a placed entry keeps a link to the catalogue (`entry: { id, hash }` on its outermost element), where
  `hash` is the entry's *structural signature*: its subtree with the words left out (text, layer names, link
  addresses, image sources and alt text) and everything else kept (tags, order, layout, sizes, spacing, styles
  other than colours set through the theme's tokens). Changing words or token colours keeps the link: the contrast
  check already runs on the real values and reports in Problems. Any other change (adding, removing or retagging an
  element, changing its layout, sizes or a style) breaks it, and the edited copy rates as plain elements (below).
  Nothing has to watch edits: the signature is compared when a rating is shown, so a link that no longer matches
  simply reads "changed since it was rated".
- **Plain elements** (anything drawn, not placed from the catalogue, or a placed entry that changed; amended
  12-01 for WC-17b) rate as their tag's element entry, lowered by what can be checked live on this site:
  - **security:** the tag's entry's digit as it is, since export writes a tag the same way whatever its styles;
  - **accessibility:** `A0` if WebCraft's `check` reports a level-1 problem on the element, at most `A1` if it
    reports low contrast, and at most `A3` if the element has a fixed width wider than 320 px at the smallest screen
    (it can't reflow; a new `Problem`). An **operable** plain element (a link, a button, the switch) is also capped
    at `A2`: its focus, keys, tree and target size depend on its composition and styles, which only a rated
    catalogue entry has shown.

  So a hand-drawn page of text and images can rate well, its links and buttons hold it at `A2`, and built from
  intact catalogue widgets it rates what they rate: the rating rewards using the tested blocks.
- **Rated in one theme.** Entries are rated in the Blueprint preset. On a site with another theme, the contrast
  check runs live on its colours; the details view says the rest was measured in Blueprint.
- **n3xu5's own surfaces are rated by the same rules.** The 2026-09-25 run of n3xu5.accessibility found
  `n0v4-n3xu5.art` and SAVUG failing AX-03, and they aren't fixed yet; rated today they'd be `A0`. The rating
  never rounds up for the house.

### 15.5 Where people see it

- **Insert** lists catalogue entries with their code and its meaning in words ("AS42-JD: keyboard and screen
  reader names checked; nothing leaves the site; needs JavaScript; stores a preference"). The code is never shown
  by colour alone. A details view lists every check, its result and the date, and spells out the letters.
- **Properties** shows a placed entry's rating, or "changed since it was rated".
- **Problems** shows the site's rating and the entries that set it.
- **Agents:** `list_widgets` returns each entry's rating and record summary, and takes a minimum (`min: "AS32"`);
  `insert_widget` places one. An agent can't add a `T` entry: like publishing (§14.6), it asks, and the designer
  confirms in the window.

### 15.6 Third-party features: rated before they can be added

- **Only catalogue entries bring another party in.** WebCraft's own tags never write a request to another origin
  (export already refuses script links, and fonts come from the site's folder). The ways another party could come
  in are a catalogue entry, which is rated, or a code island, which is unrated and already reported (§12.5).
  There is no third way.
- **Adding one asks first.** The confirmation names the provider, each origin, what the reader's browser sends
  them, what is stored, the rating and its date, and the CSP additions a host will need. Export's report lists
  those additions, so a host such as n3xu5's member sites can be told what to allow.
- **The private way is offered first where one exists, beside the mainstream one, never instead of it:** a video
  as a poster and link that loads the player only when the reader asks; a payment as a link to the provider's own
  page; analytics that a host serves from the site's own origin. Font services stay refused (§13); a rating
  doesn't reopen that decision.

**Worked example, an element: the light/dark switch (`Tag::ModeSwitch`, §13).** *Predicted from the code, not
measured; WC-17a's first run decides.*
- A: it's a native `button` whose name is its visible label in each mode (A1); its colours follow the theme and
  are checked in both modes (A2); Tab reaches it, Enter and Space flip the mode, and with scripts off it is hidden
  while the page follows the system's setting, so nothing is lost (A3); the tree shows a button named by its
  visible label in both states (A4). A5 depends on whether its default padding gives a 24 px target, which the
  run measures. Predicted **A4 or A5**.
- S: it contacts no one and sets no cookie (S1, S2). But its script is written inline at the end of `<head>`
  (`crates/export/src/lib.rs`), and n3xu5's own `PAGE_CSP` allows scripts only from the page's origin. Served by
  n3xu5 with that header, the script is blocked and the switch stays hidden: safe, but it fails S3. It stores the
  choice when `Theme.remember` is set (`D`) and needs script (`J`). Predicted **S2**.
- Code: **`AS42-JD`** (or `AS52-JD`). Moving the script into a file of its own (`mode.js`, fixed text, as now)
  would make it **`AS43-JD`**, and S4 is out of reach because a switch can't work without script. WC-17a records
  the rating before that change and after it.

**Worked example, a third-party feature: a YouTube video.** *Predicted, not measured; WC-17c's first run
decides.*
- **The plain embed** (an `iframe` to the player, as providers' share buttons give it): its `title` passes level
  1, but contrast, keys and the tree inside another origin's frame aren't checks the run can decide, so A stops at
  **A1**. The browser contacts the provider's origins as the page loads, before the reader does anything: if those
  origins are listed in the record that is **S1**, and **S0** if the player reaches an origin the record doesn't
  list. If the run sees the player store data on the device, it gets `D`. Predicted **`AS11-JTD`**.
- **The poster-first entry** (WebCraft's own markup until the reader asks: a poster image from the site's own
  folder with alt text, a link "Watch *title* on YouTube" that works with scripts off, and a button "Play here
  (loads YouTube)" that swaps in the player): nothing leaves the site until the click, and the button names where
  it goes, which is **S2**. Accessibility stays **A1**, because the reader still ends up in the same player
  (the poster state alone would rate higher, but a page is as good as the worst state a reader can reach).
  Predicted **`AS12-JTD`**.
- So the rating shows, honestly, that the poster-first version protects the reader's privacy and does nothing
  for the player's accessibility, which isn't WebCraft's to fix.

### 15.7 Decided, and what follows

- **The notation is decided** (2026-12-01): the prefix `AS`, the two ladders (A 0–5, S 0–4), `X` for not rated,
  and the letters `J`, `T`, `D`, `M`. WC-17a and WC-17b built and rated by it. It changes only by an amendment
  here, with the records re-rated.
- **Follow-ups, the agents' to do** (they are standards work, not wants):
  - **A Vault standard for web security** (`n3xu5.web-security`, rules `WS-01` onward, one per S-level check
    above), so the S digit rests on a written standard as the A digit does, with its check in `00-core/checks/`.
    Until then the S digit cites n3xu5's code and design documents.
  - **Floors per protection mode:** a Shielded space accepts only S4 entries; Private, S2 and up; Public, any
    rated entry. WebCraft would warn when a site's rating is below its host's floor.
  - **A rating line in `standards-system.md`:** that a standard may publish a rating ladder whose every level is
    a check, so other Craft apps can rate their own building blocks the same way.

### 15.7a As built (WC-17b, 2026-12-01)

Where the build settled what §15.4 and the brief leave open (each is one line to change if the reviewer reads it differently):

- **The signature** (`webcraft-catalogue::signature`) leaves out the words and keeps the *kind* of each: a link stays a link to a page or to an address, an image stays described or decorative, a mode switch stays a switch. It also leaves out `entry`, `role` and `review`, which aren't structure or output. It keeps tag, heading level, scope, order, layout, sizes, every style field, every breakpoint override and `drawn`; a colour set through a token is the token's id.
- **A link to the catalogue is intact** when the element's signature equals the hash it carries *and* the hash is the entry's current signature. A hand-set `entry` on identical structure is therefore intact; an `entry` naming an element entry, or an unknown id, never is.
- **Live problems lower an intact widget too**, by the same rules as a plain element (a word changed to nothing is an empty link, `A0`; unreadable colours `A1`), because the record can't know this site's words. A problem of a whole page (no `main`, no `h1`, no language, no title) belongs to no element and lowers no rating; Problems lists it as it always has.
- **Operable plain elements** are a link, a button, the light/dark switch and a summary. **`TooWide`** is the element's width at the smallest screen (320 px): its own, as the breakpoints at or under 320 px change it; `Fill`, `Max` and `Auto` reflow.
- **The words of a rating** live in `webcraft-catalogue::words`, not in the editor, so `webcraft-cli rating` says the same words without linking a window. They are marked as the editor's `tr` marks, in one place.
- **The widgets' first ratings:** all three widgets (`navigation-bar`, `card`, `questions`) and the `details` and `summary` elements rate AS54. The first run stopped `card`, `questions`, `details` and `summary` at AS34 because `a4-live-region` didn't know the `disclosure` and `article` patterns; on review a disclosure's change is its own expanded state on the focused control, and an article operates nothing, so neither asks for a live region (`crates/rate/src/checks.rs`, `live_region`), and they were re-rated.
- **Placing** points a link that goes to a page the site lacks (the catalogue's go to the fixture's `index`) at the open page, so a placed widget always exports.

### 15.7b As built (WC-17c, 2026-12-02)

What the first third-party feature measured, and where the build settled what §15.6 and the brief leave open:

- **The measured codes, and the amendment they led to.** The first judging (one `cargo xtask rate --third-party` run of the plain player, two of the poster-first form, 2026-12-02, test video `YbJOTdZBX1g`, named from memory as a video of YouTube's own channel; the run showed it loads, not who uploaded it) gave `AS21-T` and `AS22-JT`, above the predictions. On review that was the run's blind spot, not the videos' merit: nothing inside another origin's frame is measured, so the A levels passed on WebCraft's markup around the player, and the player's own script and storage went unseen, so `J` and `D` were left off for want of evidence. §15.2 was amended (level 2 and the letters), and both entries were judged again offline from the same runs' raw results (`WEBCRAFT_RATE_FROM_RAW`), with no new contact with YouTube:
  - **`youtube-player`: `AS11-JTD`**, as predicted. A stops at `a2-frames-checked`. S1 once every origin the run saw is listed (the first judging, with only the player's own origin listed, was S0); S2 fails because the player contacts its origin before the reader acts.
  - **`youtube-poster-first`: `AS12-JTD`**, as predicted. A stops at `a2-frames-checked` (the frame appears after the click; a page is as good as the worst state a reader can reach). S3 fails because n3xu5's page CSP (`default-src 'self'`) blocks the frame. The first run also found the page 324 px wide at 320 px, because the stylesheet had no rules for the `iframe` that `video.js` puts in; the `:where(iframe)` rules now cover a site that holds a video of either form.
  - **Origins seen**: `www.youtube-nocookie.com`, `www.google.com`, `ssl.gstatic.com`, `fonts.gstatic.com`, `jnn-pa.googleapis.com` for the plain player (all five listed in both entries; the poster-first run saw `www.youtube-nocookie.com` and `fonts.gstatic.com`, and only after the click). The five sets differ between runs by timing, so the entries list the union.
- **The gate** is `Document::apply`'s: `AddThirdParty` and `SetVideo` are refused without `designer` (never read from JSON), a `SetTag` to a video is always refused, and any other command that leaves more videos than the site held is refused after it is made. Removing one is always allowed. While a site is handed over, even the designer's two commands are refused, as code is.
- **Where a video stands**: where flow content does, so not inside a paragraph or heading (the brief says "where an image may"; the poster-first form is a `figure`, which HTML pulls out of a paragraph), and never inside a link. A poster belongs to the poster-first form only: the plain player has nowhere to show one, and it wouldn't come back from the HTML. The poster is typed as a path in the site's folder; it is not yet chosen from a list of the folder's files.
- **`video.js`** reads the title back from the link's words, sets every attribute with `setAttribute`, and moves focus to the `iframe` it makes; the one rule for the iframe is a `:where(iframe)` rule in the stylesheet, not an inline style. Under n3xu5's CSP it is a script from the page's own origin, so it passes S3's script rule, but the frame it opens is still blocked.
- **The rating run's network** is shut: the browser resolves nothing but `127.0.0.1` unless the run is `--third-party`, and `--third-party` rates third-party entries and nothing else. `WEBCRAFT_RATE_SAVE_RAW=file` keeps what the driver saw and `WEBCRAFT_RATE_FROM_RAW=file` judges it again offline; the player's record was written that way from its one run, once its origins were listed.

### 15.8 Order

- **WC-17a:** the catalogue format, the rating run and its record, the stale-hash check in CI, and the elements
  rated (with the switch's before and after).
- **WC-17b:** the first widgets, the rating in Insert, Properties and Problems, and the agent tools.
- **WC-17c:** third-party features: the confirmation, export's CSP report, and the first entry (the video, both
  ways).

17a first; each brief is written in full when the one before lands.

### 15.9 Who gets to see the data (Nova, 2026-12-24, built 2026-12-25)

`AS54` says how safe and usable a part is. It doesn't say in words the thing a person asks first: **who finds out about me?** Nova liked the idea of
rating every catalogue item on that, and showing it on its label. It matters most for parts made by others, such as a card payment, which §41 says are never made
or endorsed here: the label shows what the part is, and being listed is no recommendation.

The label is one line, "Visitors' data: ...", from the first of these that is true, worst first:

| Label | When |
|---|---|
| **not known who gets it** | It is code nobody here can look into (a code island, a page's own code), or there is no record of a run. Never shown as if it were good |
| **others can learn who they are** | Another party gets a name, a mail address, an account, or anything it could know the same person by on another site. A frame of another party that the run can't look into may keep such a thing, so it counts. So does signing in through someone else |
| **others learn what they do** | Another party gets what a person types, picks or buys |
| **others see them visit** | Another party is contacted at all, so it has the person's network address and the time |
| **only this site gets what they give** | What a person gives is kept by the site's own server, and nobody else is contacted |
| **nobody gets any** | It contacts no one. What it keeps, if anything, stays on the person's own device, as the light and dark switch's choice does |

- **It is worked out from two things, and nothing is run for it** (`crates/catalogue/src/sees.rs`): what the rating run saw in a real browser and wrote in the record (each address
  contacted, what was stored, whether a frame was closed to it), and what the site file says (forms, pictures at another address, ways to sign in, what a component of the
  back end may send to and which fields are wired into it). So there is no second record that could disagree with the first.
- **"once they press something"** is added when the run saw nobody contacted before the visitor acted.
- **A page's label is its worst part's, and a site's is the worst of its pages, its ways to sign in and its components.** The line names that part.
- **Where it stands:** beside the rating in Insert, Properties and Problems, in `webcraft-cli rating`, and in `list_widgets` and `site_rating` for agents.
- **"Made by"** stands in an entry's details: WebCraft, or whoever else, with the date of the run, since another party can change its side any day. Each address and what it gets
  is in the dialog that asks before a part of another party is added, as before.
- **The run sees what is sent, never what is done with it after.** The label says "gets" and "can learn", not "misuses" and not "protects".

**Not covered, and the label doesn't say so by itself:** where a link leads, since a visitor chooses to go there; what whoever runs the site does with what the site
gets; and a part that lies differently to the run than to a visitor. When other people can offer parts (2027), what only the maker can say, such as how long it keeps things, is
printed as the maker's claim, and never makes the line better.

## 16. Breadth before depth (Nova, 2026-12-03)

"Expand features horizontally before getting too vertical on one slice." Three areas a person needs had
nothing built: editing on the canvas itself, the backend, and watching and steering a site after it's
live. Each gets a design here and a thin first slice that works end to end; polish in areas that already
work goes to contributor issues (`ROADMAP.md`).

### 16.1 The canvas is the editor (WC-23)

Today the canvas (WC-07g) shows the page laid out as the export will be, and selects; every change goes
through Properties or the layer tree. A designer expects to work on the page itself.

- **Text in place (first slice, WC-23a):** double-click (or Enter) on a selected text element edits its text
  right on the canvas: a caret, typing, Backspace, arrows, Home/End, Enter to finish, Esc to cancel. Each
  finished edit is one command (`SetText`), one undo step, the same command Properties sends. Rich text
  inside a paragraph waits for inline content in the model (§7).
- **Moving in the flow (WC-23b):** drag a selected element to a new place among its siblings or into another
  container the content rules allow (WC-10); a drop line shows where it lands; the move is the existing
  `Move` command. Keyboard equivalent: Alt+Up/Down, Alt+Left/Right out of or into a container (house rule:
  nothing is drag-only).
- **Sizes and spacing on the canvas (WC-23c):** handles on the selected box for width and for padding and
  margin, writing the same `Size` and spacing values Properties writes, at the breakpoint being viewed.
- **Insert by placing (WC-23d):** Insert › Element or Widget puts the new element where the selection is, and
  dragging an entry from Insert onto the canvas places it at the drop line.
- **What it never does:** absolute positions, or styles the designer didn't choose (§2–§3 hold). The canvas
  keeps telling the truth: it edits the model, and the model is what's exported.

### 16.2 The backend, first slice (WC-13a, WC-13b, WC-13c)

§11.4 holds. The thinnest slice that works end to end is a contact form that stores what people send:
- **WC-13a forms in the model:** `form`, `label`, `input` (text, email, url, tel, number, date, checkbox,
  radio, hidden), `textarea`, `select`/`option`, a submit `button`; content rules (every control labelled,
  one form not inside another); export as plain HTML that posts without script; the importer reads them back;
  Insert › Element offers them; rated in the catalogue.
- **WC-13b the backend as data:** `Site.backend`: collections (a name and a JSON Schema) and endpoints
  (method, path, input schema, one action from a fixed set: `store`, `list`, `notify`, `redirect`). A form
  can name an endpoint; the endpoint's input schema is made from the form's controls. Export writes
  `openapi.json` (OpenAPI 3.1) and each collection's JSON Schema beside the pages.
- **WC-13c `webcraft-cli serve`:** reads a site, serves its pages and endpoints with axum, stores collections
  in SQLite through sqlx, and validates every request against its schema. No code from the site file runs.
- **Then the node graph** (WC-13d, design first): the same `Site.backend` shown and edited as a graph, a
  second view of the data, never a second format.

### 16.3 After it's live: watching and steering a site (WC-22)

For three kinds of people, one panel with three depths. Nothing tracks visitors: what's measured is the
site, not the people reading it.
- **The designer** (Publish area grows a **Status** tab): is each page up, how fast, are links and images
  whole, is the certificate near expiry, does the live version still rate as built (WC-17), and which version
  is live where. Checked by WebCraft fetching the live site itself (`webcraft-cli check <url>`), on demand and
  on a schedule the designer sets.
- **The client** (the review layer, WC-16b, gains a **status** page on the draft host): a plain summary they
  can read ("Your site is up. Last checked 10 minutes ago. 2 notes waiting.") and the controls they hold:
  approve a draft, put the last version back. Nothing else.
- **The operator** (whoever runs `webcraft-cli serve` or a host): the same checks as a machine-readable status
  (`/.well-known/webcraft-status`, JSON), form submissions waiting (WC-13), and storage used; alerts through
  the operator's own channel (an ntfy topic or email), never a third-party tracker.
- **First slice (WC-22a):** `webcraft-cli check <url>`: fetch a live site's pages from its sitemap or its
  links, report status, time, broken links and images, certificate expiry, and whether each page's rating
  still holds; as text and as JSON. The Status tab and the client page come after (WC-22b, WC-22c).

## 17. What it is for: the feel and the range (Nova, 2026-12-03)

Nova: the front end should feel like Macaw did ("imagine if Dreamweaver felt like Photoshop"), the backend
closer to Blender's nodes or Scratch, and it should be **theoretically possible to build anything** from a
single static homepage to a service platform like n3xu5, a hidden service with restrictive needs like Dread,
or a platform the size of Amazon or Google. This section is what every later brief is checked against.

### 17.1 The feel

- **Front end, an image editor that writes clean code** (n3xu5-rs `docs/design/WEBCRAFT-MACAW.md` holds the
  clean-room notes; behaviour only, nothing copied). Tools you switch with a key (select, text, draw a box,
  hand); direct manipulation on the canvas (§16.1); free drawing that becomes flow, stacks and grids on Lay out
  (WC-06, WC-07k); layers, nudging with arrows, smart guides, and the code view showing which rule each
  change wrote. What the designer draws is what's exported (§2–§3 hold): the feel is the image editor's, the
  output is semantic HTML and CSS.
- **Backend, two views of one graph.** A **node view** (Blender-like: boxes with typed sockets, data flowing
  along wires: a form's fields into a validate node into a store node) and a **block view** (Scratch-like:
  snap-together steps for what happens in order: when a form is sent, check it, store it, email the owner,
  show a thank-you page). Both edit the same `Site.backend` data (§11.4): switching views never loses anything,
  and an agent edits the same data through the same commands.
- **Sockets are typed by JSON Schema,** so a wire that can't carry a value is refused while drawing, not at
  run time; a node's inputs and outputs are its documentation.

### 17.2 The range, as tiers

No tier is built deep before the next one's first slice works (§16). Each adds node kinds and a target; none
changes the format below it.

| Tier | Example | What it adds | Runs as |
|---|---|---|---|
| 1 | a homepage | pages, styles, assets | static files, any host (today) |
| 2 | a site with forms and data | forms, collections, endpoints (WC-13a–c) | `webcraft-cli serve`, or any host reading the OpenAPI |
| 3 | a service platform (n3xu5-like) | sign-in (OIDC, §11.4), roles and groups, files, background jobs, moderation queues, the operator panels (WC-22) | `serve` with its database and job runner |
| 4 | a hidden service (Dread-like) | an **onion profile**: no script in the output, no other origin, strict CSP, no IP kept, a queue or proof-of-work in front under load, signed canary and mirrors list | `serve` behind Tor, the profile enforced by checks |
| 5 | a platform giant | the graph split into services along its subgraphs, queues and events between them, caches, search, payments as nodes | many `serve` processes or containers, with OpenAPI and AsyncAPI between them |

### 17.3 What keeps the ceiling off

- **One format, layered.** Tier 5's graph is tier 2's graph with more nodes; nothing is rewritten to grow.
- **Subgraphs are nodes.** Any part of a graph can be collapsed into a reusable node with typed sockets: the
  backend's components, as the catalogue's parts are the front end's.
- **Profiles are data, enforced by checks.** `static`, `serve`, `onion`, `cluster`: each a list of what's
  allowed (scripts, origins, logs, services), checked the way ratings are (WC-17), so "this must work over Tor
  with no JavaScript" is a property the tool proves, not a promise.
- **An escape hatch that stays safe.** When the node library lacks something, a node can be a WebAssembly
  component (WASI) with declared capabilities (which collections, which hosts, nothing else), run sandboxed by
  `serve`. No code from a site file ever runs outside such a sandbox.
- **Standards out at every tier:** HTML and CSS, OpenAPI and JSON Schema, AsyncAPI for events, SQL migrations
  for storage, OCI images for services, so a site can always leave WebCraft and run elsewhere.

### 17.4 Order

The canvas as editor (WC-23), the backend's first slice (WC-13a–c) and the health check (WC-22a) are under way.
Next in each: the node and block views over `Site.backend` (WC-13d, design first, both views at once), the
Status tab (WC-22b), moving on the canvas (WC-23b). Tier 3's sign-in and roles, and tier 4's onion profile,
are designed next, after tier 2 runs end to end.

## 18. The backend model (WC-13b, decided 2026-12-03 by C)

The data both backend views edit (§17.1), and what `serve` runs (WC-13c). It must reach tier 5 without a
rewrite (§17.3), so it is a graph from the first slice, even when the first slice only stores a form.

### 18.1 Fields, not free-form schemas

A collection is a list of **fields**, each a `name` and a **kind** from a fixed set: `Text { max }`,
`LongText { max }`, `Email`, `Url`, `Number { min, max, whole }`, `Bool`, `Date`, `DateTime`,
`Choice { options }`, `Ref { collection }`, `List { of }`, `Person` (a person's opaque id, §20.1), plus `required`. Not free-form JSON Schema in the
site file: a fixed set is editable by hand and by agents without mistakes, every kind has a control in the
editor and a socket colour in the node view, and **export generates the JSON Schema** (draft 2020-12) and
the SQL table from it. New kinds are added to the set, never typed in by a site.

### 18.2 Flows: one graph, two views

`Site.backend` holds `collections` and **flows**. A flow starts from one **trigger** (a form sent, an HTTP
request at a method and path, a schedule, a message from another flow) and is a list of **nodes**:

- each node has an `id`, a `kind` from the node library, **data inputs** (each wired to another node's output
  by `{ node, output }`, or a literal), and an optional **`next`** (the node that runs after it);
- data outputs are typed by the field model (§18.1), so a wire is valid only between matching kinds;
- branching nodes (`If`, `ForEach`) have named `next`s (`then`, `else`, `each`, `done`).

The **block view** (Scratch-like) shows a flow by following `next` from the trigger: each node a block, its
data inputs as slots inside it (a wired input shows the block it comes from, as Scratch's reporter blocks do),
branches as C-shaped blocks. The **node view** (Blender-like) shows every node with its data wires and its
`next` as a separate control wire. Both edit the same nodes; nothing exists in one view only. A flow with a
data node no `next` chain reaches is drawn in the block view as a loose reporter beside the stack.

### 18.3 The first node library (tier 2)

`Validate` (input against a field set), `Store` (into a collection), `Update` and `Delete` (a row of one, WC-38c, §39.7), `Get`, `List` (with a filter of field =
value and a limit), `Respond` (a page, a redirect, or JSON), `Notify` (email the site's owner, the address in
`serve`'s config, never in the site file), `If` (a comparison of two values), `Value` (a literal or a request
value). Tier 3 adds sign-in, roles and jobs; tier 4 the onion profile's guards; tier 5 events between
services (§17.2). A **subgraph** collapses into a node of its own kind with typed inputs and outputs (§17.3).

### 18.4 Limits and safety

At most 64 collections, 128 fields each, 256 flows, 512 nodes a flow; ids and names `[a-z][a-z0-9_]{0,31}`;
a flow must be acyclic in `next` except through `ForEach`; every wire's kinds must match; unknown node kinds
are refused on load (a newer file says which version it needs). `serve` validates every request against the
trigger's fields before any node runs, and nodes see only the values wired to them.

### 18.5 Out

`openapi.json` (OpenAPI 3.1) for the request triggers, a JSON Schema per collection, and SQL migrations
(`CREATE TABLE` per collection, `ALTER` when fields are added; a removed field is kept until the designer
drops it, with a Problem saying so). A form names its flow; its fields become the trigger's fields.

### 18.6 Briefs

WC-13b1: §18.1 and §18.2 in `crates/model` (types, load checks, a version bump), the commands to add and change
collections, fields, flows and nodes in `crates/edit`, and the exports of §18.5 in `crates/export`. No editor
UI yet: agents and the CLI drive it. WC-13b2: a minimal Backend area listing collections and flows as text
(both views come in WC-13d). WC-13c: `serve`.

## 19. The node and block editor (WC-13d, designed 2026-12-03 by C)

One Backend area with two views of the same flow (§17.1, §18.2). Both views are drawn by egui, both are
fully usable by keyboard and by screen reader (AGENTS.md Accessibility: nothing is drag-only), and both
edit through the commands of §18 (WC-13b1), so every change is one undo step and an agent can do the same.

### 19.1 The area

The Backend area (a region like Pages and Layers, toggled from View) has three parts:
- **a list** of collections and flows on the left (a tree: Collections › fields; Flows › nodes), the way
  Layers lists elements: arrows move, Enter opens, F2 renames, Delete removes (refused while used);
- **the view** in the middle, switched with **Tab-able toggle buttons "Blocks" and "Nodes"** (and Ctrl+1 /
  Ctrl+2), remembered per flow;
- **the inspector** on the right for the selected node, collection or field: its kind and settings as
  ordinary controls (the same fields Properties uses for elements).

### 19.2 The block view (Scratch-like)

- The flow reads top to bottom from its **trigger hat** ("When the contact form is sent"). Each node is a
  block in its `next` order; `If` and `ForEach` are C-shaped with their branches inside.
- A node's data inputs are **slots** inside the block: a literal shows as a small field; a wired input shows the
  source as a nested **reporter** (a rounded block), the way Scratch nests reporters. A reporter used by more
  than one block shows in each place as a link to its one node (one node, several uses).
- **Palette** on the left of the view: the node library grouped (Data, Logic, Respond, Notify), each a block
  to drag in, or to place by keyboard (§19.4). Sockets are coloured by kind (§19.5); a slot only accepts a
  reporter whose kind fits (`assignable`), and the palette greys out what can't go where the caret is.

### 19.3 The node view (Blender-like)

- Every node is a box: title (kind and name), **input sockets on the left, output sockets on the right**, and a
  **control strip** on top (in) and bottom (out, one per exit: `next`, `then`/`else`, `each`/`done`).
- **Data wires** are curves from an output to an input, coloured by kind; **control wires** are straight,
  neutral, and drawn behind. A wire can only be dropped on a socket whose kind fits; while dragging, fitting
  sockets glow and the rest dim.
- Layout is **saved per flow** (node positions are view data in the site file, not part of the backend
  model, so a flow edited in the block view or by an agent gets positions laid out automatically:
  left-to-right by `next` depth, data sources to the left of their users). Pan with Space+drag or the
  scroll wheel, zoom with Ctrl+wheel or Ctrl+=/−, fit with F.
- **Frames**: select nodes and press Ctrl+G to collapse them into a subgraph node (§17.3); Tab enters it,
  Shift+Tab leaves.

### 19.4 Keyboard and screen readers (both views)

- **Focus moves along the graph, not the screen**: in the block view, Up/Down move through the stack and
  into/out of C-blocks, Right moves into a block's slots and Left back out. In the node view, arrows move
  between nodes by `next` (Down/Up) and by data (Left to a source, Right to a user); Tab moves through a
  node's sockets.
- **Wiring by keyboard**: on a socket, Enter starts a wire; arrows (or typing a name) move through the sockets
  that fit, listed in the status line ("3 places this fits: Store › email, Notify › reply-to, …"); Enter
  connects, Esc cancels. The same in the block view, where Enter on a slot offers the fitting reporters.
- **Placing by keyboard**: Insert (or `/`) opens the palette as a search list at the focused place;
  Enter places the chosen node there (after the focused block, or wired to the focused socket).
- **Every node and socket is an accessibility node** with a role (group for a node, button for a socket)
  and a name that says what it is and what it's wired to ("Store into messages: email, from Validate's
  email"); changes are announced through the status line's live region. A kittest drives each path.

### 19.5 Kinds as colours and shapes

Each field kind (§18.1) has one colour and one socket shape (circle text, diamond number, square yes/no,
hexagon date, rounded rect reference, double for lists), so kind is never shown by colour alone (AGENTS.md
Accessibility rule 5). The same colour and shape mark the kind in the block view's slots.

### 19.6 Briefs, in order

- **WC-13b2**: the Backend area's list and inspector (§19.1), no view yet. Thin, and useful on its own.
- **WC-13d1**: the block view (§19.2, §19.4 for blocks).
- **WC-13d2**: the node view (§19.3, §19.4 for nodes), with saved positions and automatic layout.
- **WC-13d3**: frames and subgraphs.

## 20. Tier 3, first slice: sign-in and roles (WC-24, designed 2026-12-09 by C)

Tier 2 runs end to end: forms and requests reach flows, rows are stored, the operator can watch (§16.3, §18).
Tier 3's first slice lets a site know **who** is asking. Pages and flows can then be for signed-in people, or
for a role. §11.4 already decided the standard: OpenID Connect, with n3xu5 offered beside the usual providers
and never a login form for another provider's accounts.

### 20.1 Decided

- **The relying-party code is the `openidconnect` crate** (MIT or Apache-2.0, maintained, discovery, PKCE,
  RS256 and ES256). n3xu5's `crates/oidc-rp` checks only n3xu5's ES256 keys and lives in a private repository,
  so it doesn't fit §11.4's "general enough" test. GitHub, which has no OpenID Connect for people, uses the
  `oauth2` crate that `openidconnect` is built on, plus GitHub's user API. Only `webcraft-serve` depends on
  them, as with axum and sqlx (`docs/design.md` §11.4; SLIM: one crate per job).
- **The site file names providers, never credentials.** `Site.backend.auth` lists providers, each with:
  - an `id` (a name, as flows have);
  - a `kind`: `n3xu5`, `google`, `github`, or `openId` with an issuer URL;
  - a label people see ("Sign in with n3xu5").

  The client id and secret come from `serve`'s environment (`WEBCRAFT_AUTH_<ID>_CLIENT_ID`,
  `WEBCRAFT_AUTH_<ID>_SECRET`), so one site file runs in staging and in production, and a file shared or
  committed carries nothing to steal. A provider whose variables are missing is refused at start, with a
  sentence that names the variable (never its value).
- **A person is keyed on the issuer and `sub`,** never on an email or a handle. `serve` keeps a table of
  people in `site.db` (`_webcraft_people`). Each row holds:
  - an opaque id: base64url of SHA-256 over the issuer, a NUL byte and `sub`. Flows see this id, never `sub`;
  - the display name the provider gave, if any;
  - the roles.

  No email, no picture, and no token is kept once sign-in is done. **Roles** are names the site declares
  (`Site.backend.roles`). The operator grants them with `webcraft-cli people` (list, grant, revoke) against
  the data folder. The designer can name the first owner by provider and `sub` in `serve --owner`, so a new
  site isn't left with nobody able to moderate.
- **Who may ask** is one field, `access`, on a page and on a flow's trigger. It is one of:
  - `anyone` (the default, and every site today);
  - `signed_in`;
  - `role` with a role's name.

  A page or form the person may not see sends them to sign in, and then back. A request trigger answers 401
  or 403 as JSON. A page is never sent to someone who may not see it, and its existence isn't hidden either:
  the answer is the same for every page they may not see.
- **Sessions are server-side.** A random 256-bit id in a cookie: `__Host-webcraft-session`, HttpOnly, Secure,
  SameSite=Lax, path `/`. Only its SHA-256 is stored (`_webcraft_sessions`). A session ends after 30 days, or
  after 7 days unused, or when the person signs out. On loopback (`127.0.0.1`, `::1`) over plain HTTP the
  cookie is `webcraft-session` without Secure, so it works while designing. Any other plain-HTTP address
  refuses to start with sign-in on. A sign-in is bound to the browser that started it: a short-lived cookie whose hash is kept with the pending state, checked at the callback.
- **Requests that change something** (any method but GET and HEAD) from a signed-in session must be
  same-origin. `Sec-Fetch-Site` is `same-origin` or `none`; when it is missing, `Origin` matches the site's
  public address (n3xu5-rs's `origin_ok` rule, RS-133). This sits on top of SameSite=Lax.
- **Reserved paths** live under `/_webcraft/auth/`:
  - `sign-in`: a plain page listing the providers as links, no script;
  - `start/<provider>`;
  - `callback/<provider>`;
  - `sign-out`: POST only, from a plain form on any page via a `Sign out` element.

  A site's pages and triggers may not use `/_webcraft/`, which the model's check refuses.
- **Flows see the person** as trigger fields that are always there when `access` isn't `anyone`:
  - `person.id` (text);
  - `person.name` (text, may be empty);
  - `person.roles` (a list of text).

  A field kind `person` (a reference to a person by id) lets a collection keep who wrote a row, and a `Store`
  node fills it from `person.id`.
- **Standards out.** The export's OpenAPI gains an `openIdConnect` security scheme per provider (`oauth2` for
  GitHub), and `security` on each operation whose trigger needs it. A host that reads the OpenAPI knows what
  to protect.
- **Logs and status** carry no person id, name or `sub`. Status counts sign-ins and refusals per provider (§16.3).
- **The onion profile (tier 4)** will refuse providers on other origins, and offer a local account kind
  designed with it (#28). This slice leaves the door open: providers are a list of kinds.

### 20.2 Slices, in order

- **WC-24a, the model.** `auth`, `roles` and `access` in the site file, and the `person` field kind. The checks:
  ids, issuer URLs (HTTPS only), roles named in `access` must exist, and the `/_webcraft/` reservation. The
  commands to change them, one undo step each and open to agents. The OpenAPI security schemes. No server
  change yet.
- **WC-24b, sign-in in `serve`.** Discovery, PKCE, state and nonce, the callback, the people and sessions
  tables, the cookie, sign-out, the same-origin rule, and `access` enforced on pages and triggers. Tested
  against a stand-in OpenID provider in process (no network).
- **WC-24c, roles.** `webcraft-cli people`, `--owner`, role checks, and the `person` field filled by `Store`.
- **WC-24d, in the editor.** A Sign-in section in the Backend area (providers, roles), `access` in the page and
  trigger inspectors, and the `Sign out` element.
- **WC-24e, GitHub.** Its OAuth 2 flow and user API, behind the same `access` rules.

## 21. Tier 4, first slice: the onion profile (WC-25, designed 2026-12-09 by C)

§17.2 tier 4: a hidden service with restrictive needs, such as a Dread-like forum. §17.3: **profiles are data, enforced by checks**,
so "this works over Tor with no JavaScript" is something the tool proves, not a promise. Issue #28.

### 21.1 Decided

- **A profile is one field,** `Site.profile`. It is `none` (the default, and every site today) or `onion`. It is a list of rules the
  checks apply, in `crates/model/src/profile.rs`, so a later `cluster` profile is more data, not another code path. Under a profile,
  breaking a rule is a Problem while editing, and export and `serve` refuse it (the #61 pattern). The editor shows the profile's rules in words.
- **The onion profile's rules for the output:**
  1. **No script.** No HTML island holding a `<script>` (#83) and no page code that runs. No catalogue part with a script (§15).
     The light/dark switch drops its button and follows `prefers-color-scheme` alone, which needs no script. No video embed (its player
     is another origin). No review layer in what is published.
  2. **No other origin is loaded.** Images, fonts and stylesheets come from the site's own files. Forms post to the site itself.
     Links to other sites stay allowed, since they load nothing until followed, and the check lists them so the designer sees each
     one (an onion site often links only to itself and its mirrors).
  3. **Sign-in providers on other origins are refused,** because they would send readers off Tor or to a clearnet origin. Sign-in
     on an onion site needs a local account kind. That is its own design (§21.2, WC-25d), and the strongest model writes it.
  4. **The CSP** is `default-src 'none'; style-src 'self'; img-src 'self'; font-src 'self'; form-action 'self'; frame-ancestors
     'none'; base-uri 'none'`.
- **`serve --onion`.** It listens on loopback only and refuses any other address. Tor's onion service is the only way in.
  - It keeps no address anywhere: in memory as well as in logs. Behind Tor every request comes from the local Tor process, so the
    per-address limit would be one bucket for everyone.
  - **Rate limiting is per circuit.** The operator's `torrc` sets `HiddenServiceExportCircuitID haproxy`, Tor sends a PROXY protocol
    version 1 line whose source address carries the circuit id, and `serve` keys its token bucket on that id. A connection without the header is refused, so a misconfigured
    Tor fails closed.
  - **Under load, Tor's own proof-of-work** (`HiddenServicePoWDefensesEnabled 1`, Tor 0.4.8 and later) is the queue. It runs in the
    client's Tor and needs no script in the page. WebCraft writes no proof-of-work of its own (one way per job).
  - `webcraft-cli serve --onion --print-torrc` prints the lines to add to `torrc` and changes nothing.
  - No `Server` header, no timing headers, and no `Date` beyond what HTTP requires.
- **A signed canary and a mirrors list.** WebCraft never holds the operator's key. The operator writes `canary.txt` and `mirrors.txt`,
  clearsigns them with their own OpenPGP key, and puts the `.asc` files in the data folder. `serve` serves them at `/canary.txt` and
  `/mirrors.txt` exactly as written. Status (WC-22d) says each file's age from its signed date, and warns past a number of days the
  site sets (default 14). WebCraft reads the date with craft-libs' OpenPGP crate if it can, and otherwise reads only the clearsign
  header's date line, and checks nothing it can't. The check says so.
- **What it doesn't promise.** A profile proves what WebCraft writes and serves. It can't prove the operator's Tor, server or habits.
  The profile's description says that in one sentence.

### 21.3 Local accounts (WC-25d, designed 2026-12-10 by C)

An onion site can't send readers to another origin to sign in, so it keeps its own accounts. They are another provider kind beside
§20's, so `access`, roles, sessions, `person.*` and `webcraft-cli people` work unchanged.

- **The kind is `local`,** with one setting: who may make an account.
  - `closed` (the default): only someone holding a code the operator made for that one name with `webcraft-cli people add <name>`.
  - `invite`: anyone holding a code from `webcraft-cli people invite`. A code works once and expires after 7 days.
  - `open`: anyone. Under the onion profile Tor's proof-of-work stands in front of it (§21.1). Elsewhere the per-address limit does.

  `local` is the one kind `noClearnetSignIn` allows. A site may have at most one `local` provider.
- **An account is a name and a password. No email, no phone, nothing else.**
  - A name is 3 to 32 characters of `a-z`, `0-9`, `_` and `-`, unique once lower-cased. Two names that look the same can't exist,
    because only those characters are allowed.
  - A password is 12 to 128 characters, any Unicode, normalised to NFC. There are no composition rules and no expiry (NIST SP 800-63B).
  - The person's `sub` is a random 128-bit id, not the name, so a name can change later without changing who wrote what.
    The issuer is `webcraft:local`.
- **Hashing is Argon2id,** with the `argon2` crate (already in the lockfile), at OWASP's parameters: 19 MiB, two passes, one lane.
  - The PHC string is stored, so parameters can rise later. A hash with older parameters is rehashed at the next good sign-in.
  - At most four hashes run at once (`spawn_blocking` behind a semaphore), so sign-in floods can't exhaust memory.
  - A sign-in for a name that doesn't exist still runs one hash against a fixed dummy, so timing doesn't tell names apart. The answer
    is the same sentence either way: "That name and password don't match."
- **Slowing guessing.** After five failed sign-ins for one name, each further try for that name waits: 1 s, doubling, up to
  15 minutes. The wait is kept per name, in memory only. A good sign-in clears it. The per-address or per-circuit limit (§21.1) applies
  as well. No account is ever locked, because locking would let anyone lock out anyone.
- **Recovery without email.**
  - At sign-up the person is shown a recovery code once: 24 characters of Crockford base32 from 120 random bits, grouped in fours.
    Only its SHA-256 is kept: 120 random bits can't be guessed, so the code needs no slow hash (Argon2id is for the password, which a person
    chose).
  - `recover` takes the name, the code and a new password. It sets the password, ends every session, and shows a new code, because
    the old one is used up.
  - A person who loses both the password and the code has lost the account. The sign-up page says so plainly before the account is
    made.
- **Pages,** all plain HTML forms with no script, under `/_webcraft/auth/local/`:
  - `sign-up` (with the invite field when the kind is `invite`);
  - `sign-in`;
  - `recover`;
  - `password` (change it while signed in, which needs the current password and ends every other session).

  Every POST is same-origin (§20.1) and carries a form token tied to the short-lived sign-in cookie (§20.1's browser binding), so
  login CSRF is closed here too. The site's `sign-in` page lists the local form beside any other providers.
  These pages, and `serve`'s refusals, take their margins and the size of their fields from `/_webcraft/pages.css`, over the site's own
  `style.css`. It is a file because the onion profile's policy takes no inline style.
- **Never logged or shown:** a password, a code, a hash or a name that failed. Status counts sign-ups, sign-ins, failures and recoveries.
- **Agents:** none of these pages is reachable through WebCraft's agent tools. Accounts are people's own.

### 21.2 Slices, in order

- **WC-25a, the profile and its output rules:** `Site.profile`, the rules above as checks and Problems, export's refusal, and the
  light/dark switch without script under the profile. The Site settings dialog gets a choice of profile, with its rules in words.
- **WC-25b, `serve --onion`:** loopback only, the circuit id from Tor's PROXY protocol line, the token bucket per circuit, no address kept, the onion
  CSP and headers, and `--print-torrc`.
- **WC-25c, canary and mirrors:** serving them, their ages in status, and the warning.
- **WC-25d, local accounts:** as §21.3. The strongest model writes it.

## 22. Tier 5, first slice: one site as several services (WC-26, designed 2026-12-10 by C)

§17.2 tier 5 is a platform giant: the graph split into services along its subgraphs, with queues and events between them, and many
`serve` processes or containers, OpenAPI and AsyncAPI between them. §17.3: one format, layered, so tier 5's graph is tier 2's graph
with more in it. The first slice is the smallest thing that makes a site **more than one service that work together**: the split,
messages between services that don't get lost, and the standards that describe them. Caches, search, payments and autoscaling come
later, as nodes and profiles on this base.

### 22.1 Decided

- **A service is a named part of the backend.** `Backend.services` lists them. Each has an `id` (a name) and a list of the collections
  and flows it owns. **Every collection and flow belongs to exactly one service.** A site that lists no services is one service,
  `site`, holding everything. Every site written before tier 5 is that site and opens, runs and writes as it did. Services are view
  data over the same backend (§18), not a second format. When frames and subgraphs land (WC-13d3), a frame can be made a service in one step.
- **A service keeps its own data.** A flow may use only its own service's collections (`Store`, `Get`, `List`), and the model's check
  refuses anything else, naming both services. Each service has its own database and its own migration. A collection that two
  services need belongs to one of them, and the other asks it by message.
- **Services talk by messages only.** A new node, **`Send`** (`{ message }`), publishes the message `message` with the fields wired to
  it. A flow whose trigger is `Message { name }` takes it. This is the trigger §18 already has: `serve` logs those flows as "not run
  yet" today, and tier 5 runs them.
  - The check judges the wiring the way a node's inputs are judged: the fields a `Send` wires must fit the receiving trigger's fields.
  - A message name is taken by exactly one flow in the whole site.
  - A `Send` whose message no flow takes is a Problem while editing, and export refuses it (the #61 pattern).
  - A message may stay within one service: the same rules hold, and it never leaves the process.
- **Messages don't get lost, and a message is handled once.**
  - **Transactional outbox.** A `Send` writes the message into the sending service's own `_webcraft_outbox_events` table in the same
    transaction as the flow's other writes. A flow that fails sends nothing, and one that commits always sends.
  - **Delivery.** A dispatcher in the sending `serve` delivers it, retrying with backoff (1 s doubling to 5 minutes, for 7 days, then
    it is kept as dead and shown in status).
  - **Inbox.** The receiving service records each message's id in `_webcraft_inbox` in the same transaction as the flow it runs, so a
    message delivered twice runs once.
  - The result is at-least-once delivery with exactly-once effect, the standard pattern, with no broker to run.
- **The wire is CloudEvents over HTTP** (CNCF, structured mode, JSON). A message is POSTed to the receiving service's
  `/_webcraft/events`:
  - `id` is a random 128-bit value, `source` is `/services/<sender>`, `type` is `webcraft.message.<name>`, `time` is when it was sent,
    and `data` holds the fields;
  - it is signed with HMAC-SHA256 over the body and a timestamp, with a key shared by the services (`WEBCRAFT_CLUSTER_KEY` in each
    one's environment, never in the site file);
  - more than 5 minutes of clock skew, a bad signature, or an unknown message is refused, with nothing run.

  Any other system that speaks CloudEvents and holds the key can send to a WebCraft service. Mutual TLS can come later, as another
  way that supports a standard (D-50).
- **Running.**
  - `webcraft-cli serve --service <id>` runs one service: its request triggers, its message triggers and its data.
  - `--peer <id>=<url>`, repeated, says where the other services are.
  - Pages and static files are served by the service that owns no collections, or, when there is none, by the one the site names as
    `front`.
  - `webcraft-cli serve` with no `--service` still runs the whole site in one process, all services together, with messages handed
    over in memory but still through each service's outbox and inbox. A site behaves the same on one machine as on many, and needs no
    peers or key to try.
- **Standards out.**
  - **AsyncAPI 3.0** (`asyncapi.yaml`): a channel per message, with its sender and receiver, and its payload as the JSON Schema of the
    receiving trigger's fields.
  - **OpenAPI** per service: each service's request triggers.
  - **SQL migrations** per service: each its own collections.
  - **OCI:** one `Containerfile` that builds an image running `webcraft-cli serve --service "$SERVICE"`, and a `compose.yaml` (the
    Compose spec, which Docker and Podman both read) with one service per WebCraft service, each with its own volume, its peers and
    the key from an `.env` the operator writes. No orchestrator-specific files: Kubernetes and the like read the image and the
    standard documents.
- **Status** (WC-22d) per service: the outbox (waiting, oldest age, dead), the inbox's count, and each peer's last delivery time
  and failures.
- **Profiles.** The onion profile (§21) allows services only on loopback peers in one machine, or over onion addresses between
  machines (peers' URLs must be `.onion`). Its no-address rule holds for peers too.

### 22.2 Slices, in order

- **WC-26a, the model:**
  - `Backend.services`, ownership, and the check that a flow uses only its own service's data;
  - the `Send` node and the message checks;
  - the AsyncAPI export, and the OpenAPI and migrations per service;
  - the commands, as data.
- **WC-26b, messages in one process (done):** `serve` runs message triggers, with the outbox, the inbox and the dispatcher, all services in
  one process. The model's at-least-once, run-once behaviour is tested here, where it can be.
- **WC-26c, services apart (done):** `serve --service` and `--peer`, CloudEvents over HTTP with the signature and the skew check, retries
  and dead messages, and status per service. The strongest model reviews the signing.
- **WC-26d, containers (done):** the `Containerfile` and `compose.yaml` export, with a test that reads them back (no Docker in tests), and
  `serve --private-network` for plain http between services by name inside a network the operator keeps private.
- **WC-26e, in the editor (done):** services in the Backend area's list, a Service choice for a flow and a collection, the `Send` block and
  node, and message wires drawn between services in the node view.

## 23. The escape hatch: nodes as WebAssembly components (WC-27, designed 2026-12-10 by C)

§17.3: when the node library lacks something, a node can be a WebAssembly component with declared capabilities, run sandboxed by
`serve`, and **no code from a site file ever runs outside such a sandbox**. This is what keeps "theoretically possible to build
anything" (§17) true without the node library growing without end, or a site file carrying code that runs with the server's rights.

### 23.1 Decided

- **The standard is the WebAssembly Component Model with WASI 0.2.** A component is written in any language that builds one: Rust
  with `cargo component`, JavaScript with `jco`, Python with `componentize-py`, Go with TinyGo, and others. WebCraft doesn't compile
  components. It runs them, and it publishes the interface they implement as a WIT file, `wit/webcraft-node.wit`, in the repository
  and in every export that uses one, so a component can be built without WebCraft's source.
- **The interface** (`package webcraft:node@0.1.0`, world `node`):
  - **Values** are a variant that mirrors §18's field kinds: text, number, yes-no, date, a reference, a list.
  - **The component exports** `run: func(inputs: list<tuple<string, value>>) -> result<list<tuple<string, value>>, string>`. It takes
    the inputs wired to the node and gives back its outputs, or a reason in a few words. A component keeps no state between runs.
  - **It may import only** the host interfaces a grant opens (below), plus `wasi:clocks` and `wasi:random`. Any other import makes the
    component refused when the site is loaded. The imports are read with craft-libs' `wasm` crate (house rule 16), which reads and
    validates and never runs.
- **The runtime is `wasmtime`**, the reference implementation of the component model (`Apache-2.0 WITH LLVM-exception`, on the
  allowlist), in `webcraft-serve` only. craft-libs has no runtime, and nothing else in the stack runs WebAssembly, so this is the one way.
  `SLIM.md` gets the line.
- **In the site file,** a component is a file in the site's folder, `components/<name>.wasm`, named by a new node kind:
  `Component { file, sha256, inputs: Vec<Field>, outputs: Vec<Field>, grants: Grants }`.
  - The SHA-256 pins the exact bytes. A file that changes doesn't run until the designer accepts the new hash in the editor.
  - The declared inputs and outputs are typed like any node's (§18), so wiring is checked as usual. At run time, an output that isn't
    what it declared is a fault.
- **Capabilities are granted, never assumed.** `Grants` holds three kinds:
  - `read` and `write`: lists of the site's collections, reached through a host interface, `webcraft:node/store` (`get`, `list`,
    `insert`, `update`), limited to those collections and bound to the flow's own transaction and service (§22: only its own service's
    collections);
  - `http`: a list of `https://` origins, reached through `wasi:http/outgoing-handler`, with every request checked against the list.
    There are no redirects to elsewhere, the same limits as WC-24b's client, and nothing to private or loopback addresses;
  - nothing else. No filesystem, no sockets, no environment, no secrets, no other component, no process.

  A grant is shown to the designer in words ("can read and change Orders; can send requests to https://api.example.org"). Grants are
  **designer-only**: an agent can add a `Component` node, but only the person can grant it anything (as with handover roles).
- **Bounds on every run:** 64 MiB of memory, a fuel budget, and a 2 s wall clock (an epoch deadline). A run over any of these, a trap,
  or a malformed output is a node fault, and the flow fails as any flow does: one transaction, nothing stored. A component file is at
  most 16 MiB. Components are compiled once at start, with wasmtime's cache off, and a fresh instance runs each call, so nothing leaks
  between runs. At most 8 component runs at once per service.
- **Profiles.** The onion profile (§21) refuses `http` grants: a component on an onion site can't reach the clearnet. Ratings (§15)
  treat a component as code they can't see inside, so it rates `X` for what it could do, and the grants are listed beside the rating.
- **Standards out:** the component file is copied into the export beside the backend files, and `wit/webcraft-node.wit` with it. The
  OpenAPI and AsyncAPI are unchanged, since a component is a node, not an interface. The container export (WC-26d) copies
  `components/` into the image.

### 23.2 Slices, in order

- **WC-27a, the model and the interface:**
  - the `Component` node kind, `Grants`, and the checks (file name, hash format, typed inputs and outputs, grants naming real
    collections of the flow's service, `https` origins, and the onion profile);
  - `wit/webcraft-node.wit`;
  - the designer-only grant command;
  - `serve` refuses a site with a component until WC-27b.
- **WC-27b, running pure components:** wasmtime in `serve` with no grants yet (inputs in, outputs out), the import check with
  craft-libs' `wasm`, the hash check, every bound, and a fault for each way a run can go wrong. Test components are built in the repo
  from tiny Rust sources by the test build, or kept as small reviewed `.wasm` files with their source beside them.
- **WC-27c, grants:** `webcraft:node/store` bound to the flow's transaction and service, and `wasi:http` limited to the granted
  origins. The strongest model writes or reviews every line.
- **WC-27d, in the editor:** the `Component` node in both views, its inputs and outputs, accepting a new hash, the grants in words
  with the designer-only command, and the rating's `X` with the grants listed.
- **WC-27e, for authors:** `docs/components.md` (build one in Rust, JavaScript and Python against the WIT, with the limits) and two
  example components (a slug maker, and a price formatter with no grants).

## 24. Pages that show data (WC-28, designed 2026-12-10 by C)

The Quiet Ledger dogfood run (`docs/dogfood/quiet-ledger.md`, gaps 19 and 20) showed the biggest thing a working site lacks. A page
can't show what's in a collection: a blog's posts, an editor's inbox, a shop's products and reviews. A flow can't answer with a page
that carries values: an order's code, or where to pay. Both are one idea, **a page with holes, filled by `serve`**.

### 24.1 Decided

- **Rendered by `serve`, on the server, as plain HTML.** No script runs, so it works under the onion profile, without JavaScript, and
  for every reader. The static and framework exports can't fill these pages: they keep the static parts, report a Problem per data
  page ("only `webcraft-cli serve` fills this page"), and are refused under no profile. The container export (§22) carries them, since
  it runs `serve`.
- **Three new things in the model:**
  - **`Hole { name }`**, an inline element that `serve` replaces with a value as text. It is always escaped with craft-html. A hole
    is never HTML. Holes also go in a link's address and an image's source, as `Href::Hole` and `src` holes, escaped for the attribute,
    and only paths on the site or `https://` addresses pass.
  - **`Repeat { collection, filter, order, limit }`**, a container whose children are drawn once for each row, newest first by
    default. Inside a repeat, a hole names a field of the row (`title`, `stars`), or `id`. `filter` is one field equal to a page
    value, as `List` does. `limit`, when set, is at least 1; left out, every row is drawn (§38). A page asks for the next rows with `?after=<id>`, a link the repeat draws itself.
  - **Page inputs.** A page may declare `inputs: Vec<Field>`. Two things fill them:
    - **an item page:** a page with `item: { collection }` is reached at `/<slug>/<id>`, and its holes read that row's fields. A
      missing id gets the site's not-found answer;
    - **a flow's answer:** `Respond { page }` gains `values`, its wired inputs, one per page input. The thanks page can show the order
      code and the payment address.
- **Who may see the data.** Each collection gains `shown_to: Option<Access>`.
  - `None`, the default and every collection today, means **no page may show it**.
  - A page that shows a collection (through a repeat or as an item page) must have an `access` at least as strict as the
    collection's `shown_to`. `anyone` is less strict than `signedIn`, which is less strict than a role. The model refuses anything
    else, naming both.

  The tips can be shown on the editors' workspace and never on a public page by mistake. Rows are never filtered per person in this
  slice; "show each person their own orders" came with WC-38g (§39.7), as a filter on `person.id`.
- **Escaping and limits.**
  - Every value is text-escaped, or attribute-escaped for an address, after the address rule.
  - A long text keeps its line breaks as `<br>`, and nothing else is ever interpreted.
  - At most 100 rows a page, and 1 MiB of rendered output (past that, the page ends with a sentence saying so).
  - Rendering reads on the read-only connection.
- **Services (§22).** A page that shows a collection is rendered by the service that owns it. In one process that is free. With
  services apart (`serve --service`), the front service forwards the page request to the owning service over the signed peer channel
  of WC-26c. That is a later slice, and until it lands such a site is refused with `--service`.
- **The editor** draws a repeat with three sample rows made from the fields' kinds ("Title", "A few lines of text", "12 May"), marked
  "sample" in words. A hole shows its name in a chip. In Properties, "Show rows of" picks the collection and "Fill with" picks a field,
  so holes come from choices, never typed.

### 24.2 Slices, in order

- **WC-28a, the model:**
  - `Hole`, `Repeat`, `Href::Hole`, page `inputs` and `item`, `Respond { page, values }`, and `Collection.shown_to`;
  - every check above, including access strictness and holes naming real fields;
  - the commands as data, with `SetShownTo` designer-only, like grants;
  - the static exports' Problems and refusal;
  - `serve` refuses a site with data pages until WC-28b.
- **WC-28b, `serve` renders:** repeats, item pages and filled answers, with the escaping and the limits. The strongest model reviews
  the renderer.
- **WC-28c, in the editor (built 2026-12-25):** §24.4.
- **WC-28d, across services:** forwarding a page to the service that owns its data.

### 24.3 Rows and parts for one person (built 2026-12-25 with the marketplace)

**`shownTo: named`** shows each row to the people that some of its fields name, and to a role if there is one. It is said once, on the collection, since a rule that every page
has to remember is one that some page forgets:

- An item page answers anyone else as it answers an address with no row, so that knowing the address says nothing.
- A repeat or a total keeps the rows where one of those fields is `person.id`, or the page is for the role. The model refuses any other, and refuses a choice list, a month
  grid or a value reached through a reference, which have no such filter.
- It is never a page's or a flow's `access`: those have no row. What a flow does is still the flow's to check, as before.

A row that belongs to another, such as a step of an order, isn't covered: it is shown to signed-in people, and stands only on the order's page.

**`when` on a hole** leaves out the element that holds it unless the value is a given one, isn't, or is whoever is signed in. It writes nothing itself. Several in one element must
all hold. It decides what is **drawn**, never what is allowed: the button that isn't there has a flow behind it that refuses all the same, and the tests ask it to. A page
for anyone can't ask who is reading it yet, since such a page doesn't look at the session at all.

The editor sets both (§24.4), apart from more than one field, or a role beside them, on one collection, which it shows as words.

### 24.4 In the editor (WC-28c, built 2026-12-25)

- **Decided: the canvas shows a page with data in it, not its gaps.** A hole holds an example of its field's kind ("May 12, 2027", "name@example.org",
  the field's own name for a text, the first options of a choice), a repeat has three rows, a month grid a month with two entries, a total a number.
  A thin dashed edge marks each, and its node says "Shown with an example". The examples are never in the document, the file or an export.
- **What repeats is a picture.** The second and third rows, and the days of a month, are drawn and have no node: a screen reader hears the row once, as
  the document has it. A click on any of them selects what every row is made from, since that is what a change is a change of.
- **Values stand on the line of their words.** An element that holds values, links and words and nothing else is laid out as one line that
  wraps, as a browser runs them on. Other links in normal flow are as they were (`docs/guide/pages-and-canvas.md`).
- **Added from Insert…, each with its data:** "Rows of contacts", "How many contacts there are", "A month of deals", and inside a repeat or on a
  row's page, "Value: name". Rows come with the first text field, as a link when a page shows one row of the collection. Only what the document takes
  where the selection is gets listed, as for everything else there. They are not on the Insert menu or in the Tag box, which have no data to name.
- **Chosen in Properties, never typed:** the collection, which rows (a choice's value, yes or no, late, mine, the one this page shows, or found by a
  search box on the page, and as many conditions as it takes), the order, the months, how many, the words for none, what a total adds up, what a value
  shows, where a row's link goes, what a field starts with, and a choice list's rows. The page has "Shows one row of". What only a file can say, such as
  a day some days from now, is listed as "As the site file says" and kept until another is chosen.
- **Who may see the rows is chosen in the Backend area,** on the collection: "Pages may show its rows to". It starts at nobody. It is the
  designer's command (§24.1), so the window has it and no agent does.
- **What is for one person** (§24.3) is a choice too: a collection's rows for whoever one of its fields names, and a value that stands for no words but
  shows the part it is in only when it is this, isn't, or is whoever is signed in. A new list of such rows starts with only the reader's own, since
  the model takes no other.
- **Still only in the file:** a page's inputs and the values a flow's answer gives them, a feed, the site's time zone, an image whose source is a value, and
  the nodes' filters in a flow.

## 25. Schedules (WC-32, designed and built 2026-12-11 by C)

Gap 21 of the Quiet Ledger dogfood run: the model has had a schedule as a trigger since §18.2, and `serve` didn't run it. A dead-man
switch, an escrow that releases itself and a reminder all need a flow that runs when nobody asks.

### 25.1 Decided

- **Hour, day or week, at fixed times in UTC:** on the hour, at midnight, and at midnight as Monday begins. Not "every N hours since the
  start", which would drift with each restart and tell a reader when the server was started. A time of day, a time zone and cron's syntax
  are left out until a site needs one. A flow that wants "48 hours since" runs every hour and asks its own question (gap 22).
- **Once for each time.** When a flow is next due is a row in its service's own database (`_webcraft_schedules`), and the run moves it on
  in the flow's own transaction. A run that fails, or a server that stops in the middle, leaves nothing stored and the flow still due. Two
  processes on one database can't both run a time, since the move names the time it read. (A `Notify` is written after the commit, as for
  every flow.)
- **What was missed runs once.** After a stop, a flow that was due runs once when the server starts, however many times went by. A check that
  runs late is still worth running, and ten in a row are not.
- **A new or changed schedule waits for its next time.** It never runs at the start.
- **Faults are tried again** with the messages' backoff (1 s doubling to 5 minutes), for as long as it takes, because a dead-man switch that gives
  up is worse than none. The log has one line when a flow starts failing and one when it works again. A flow that refuses itself (a `Validate`,
  or a `Get` for a row that isn't there) has had its turn and waits for its next time.
- **A clock that jumps back** doesn't put a flow to sleep: a due time more than two periods ahead is set again from now.
- **Nobody is asking.** A scheduled flow has no request and no person (its access is `anyone`, §20), and its `Respond` is ignored.
- **The operator sees it** in the status (`schedules`: due, last run, failed tries), and the log says at the start when each flow runs next.

### 25.2 After this

Comparing times and a "release" action (gap 22), then the dead-man switch itself; a mail when the canary is stale. Running a schedule
by hand to try it (`webcraft-cli`) is wanted once someone builds with it.

## 26. Mirrors: one design, published more than once (WC-34, designed and built 2026-12-11 by C)

Gap 9 of the Quiet Ledger dogfood run: its clearnet site and its onion site carry the same content, and were two files written by a script,
so an edit to one never reached the other. The two files differed in four things: the name, the profile, the ways to sign in, and a line of
text on two pages. Mirrors hold those four and nothing else.

### 26.1 Decided

- **The site itself is the version `main`.** `Site.mirrors` lists the others, at most 8. A `Mirror` has an `id`, a `profile` of its own, and a
  `name` and a list `signIn` when they differ from the site's. Everything else (pages, colours, fonts, the backend, roles) is one design.
- **An element may say where it is shown:** `Element.shownOn`, a list of `main` and mirrors' ids. Empty is everywhere. To say something
  differently on a mirror, write it twice and show each once. There is no second way, such as a text for each mirror.
- **`Site::version(id)` turns the design into a plain site** (`crates/model/src/mirror.rs`): what it doesn't show is gone, and so is every word
  about mirrors. Export, `serve`, the assets published with a site and the checks work on that plain site. They know nothing of mirrors, so a new
  feature can't forget them.
- **Nothing only one version shows may reach another.** Text meant for an onion mirror must not turn up in the clearnet site's HTML, its
  OpenAPI file or its uploaded pictures. Every entry point that is handed a whole design writes its main version, and a test looks for a
  marked word and picture in every format.
- **A mirror's profile is its own,** never the site's, so adding an onion mirror to an ordinary site doesn't hold the site to the onion
  rules. An onion mirror of a site that signs people in elsewhere needs its own `signIn`, and the check says so.
- **Checks** say the main version's problems, then what each mirror adds ("on the mirror "onion", …"), and a mirror that can't be published.
  One thing wrong with the design is said once.
- **The file** is version 2 when a site has mirrors: an older build would ignore both fields and publish every version's elements together.
- **Running:** `webcraft-cli export --mirror <id>`, `serve --mirror <id>` and `people --mirror <id>`. Each version is a server of its own. Given one
  `--data` folder, two share their rows, which a test does under load; given two, they share nothing. Sharing is the operator's choice: a
  clearnet server that is broken into then holds what came in over Tor.

### 26.2 Limits, on purpose

- Whole pages can't be for one mirror yet. A page can hold only what one mirror shows, but its name and title are in every version.
- The rules for a file judge the whole design, so two versions of a form on one page can't use one control id.
- What is in the design is in the file. Give a server only the version it serves when the file itself matters: that is a site that a host or
  a client can read.

### 26.3 Slices

- **WC-34a (done):** the above.
- **WC-34b (done, 2026-12-14):** in the editor: a Mirrors group in Site settings, "Shown on" in Properties, choosing which version the canvas and the Code area show,
  and a mirror in the Export dialog.

## 27. Sealing: what a visitor sends, readable only with a key the server doesn't have (WC-35, designed 2026-12-11 by C)

Gap 17 of the Quiet Ledger dogfood run: a tip is stored as plain text. A copy of the disk, a backup or a later break-in then gives away every
tip. Sealing encrypts a tip to the journalist's OpenPGP key before anything is written, and WebCraft never holds the key that opens it.

### 27.1 What was found first (2026-12-11)

- **A tip is on disk before the `tips` service has it.** With services, the form's flow sends a message, and the message is a row in the *web*
  service's outbox. A marked value posted to the shop example was still in `services/web/site.db` after it was delivered, its row deleted and
  the server stopped: SQLite leaves deleted rows in the file. So encrypting in the flow that stores the tip is too late. It has to happen in
  the flow that takes the form, before its first write.
- **craft-openpgp reads keys and checks signatures, and doesn't encrypt,** at the commit WebCraft pins and on its `main` today. rPGP 0.21, which it
  is built on and WebCraft already has in its lockfile, does. n3xu5's mail uses the same library the same way.
- **What rPGP seals, GnuPG 2.4 opens:** messages of 12 to 64,000 bytes, to a Curve25519 key and an RSA 3072 key together, opened with either one
  alone. A message with one character changed was refused.
- **craft-openpgp checks a subkey's signatures but doesn't judge an encryption subkey** by its expiry or revocation. The code that seals must.

### 27.2 What it protects against, and what it doesn't

| Someone who | Sealed tips |
|---|---|
| copies the disk, a backup or the database, now or later | can't be read |
| breaks into the server after a tip arrived | can't be read |
| controls the server while a tip arrives | **can be read as they arrive** |
| stands between the visitor and the server | as safe as TLS or Tor makes it; not sealing's part |
| takes the journalist's key and its passphrase | **every tip can be read, old ones too** |

The server sees a tip for a moment, in memory, because the form posts it there. Encrypting in the visitor's browser would need script, which the onion
profile forbids, and the script would come from the same server: whoever controls it would change the script. A visitor who needs more can
encrypt a message to the key themselves and paste it in. It is then sealed twice, which does no harm. The editor, the guide and the status say
this in one sentence, as the onion profile says what it can't promise.

It also doesn't hide that a tip came, or roughly when: rows are in order, and a `Notify` file has the time in its name. And each sealed message names the
keys that open it by their ids, as OpenPGP does, so a copy of the database shows *which* keys could read the tips, the spare's included.

### 27.3 Decided

- **OpenPGP, and only OpenPGP.** Journalists have the tools, the operator already has a key for the canary (§21.1), and the code is in the stack.
  A second format needs a reason, and there isn't one yet.
- **The message form every tool opens:** encrypted data with integrity protection version 1 (RFC 9580 §5.13.1), AES-256, armoured. GnuPG doesn't
  read version 2. No compression, no file name, no date: each says something about the tip. It isn't signed, since a server's signature would
  prove nothing about who wrote it.
- **The code** is one module, `crates/serve/src/seal.rs`. craft-openpgp parses the key and checks its self-signatures, and rPGP, at the version
  craft-openpgp pins, encrypts. A panic inside rPGP is caught and is a fault, as craft-openpgp does. House rule 16 says this belongs in
  craft-libs: the module is written to move there as `craft_openpgp::seal`, and the proposal waits for Nova's go to post it.
- **Keys are the operator's, in the data folder,** never in the site file: whoever can edit a design must not be able to change who reads the tips.
  A `Seal` node names a list, such as `tips`, and the list is the file `seal/tips.pub.asc` in the folder given as `--data`.
  - The file holds 1 to 8 public keys, and a tip is sealed to all of them. **Two is the advice:** the one in use, and a spare kept somewhere
    else. With one key, losing it loses every tip.
  - **Nothing in the file is left out quietly.** Both libraries skip a key they don't know, such as GnuPG's Ed448 ones, without a word, and a spare
      that isn't there is worse than none. So the armour is read strictly, keys and subkeys are counted from the raw packets, and a file with one that can't be used, or with
    anything but whole public key blocks and blank lines, is refused, and so is a key with a part meant for encrypting that rPGP can't use: it would be passed over for an older
    part, where GnuPG would use it. (Found in the review of WC-35a.)
  - **A file with a secret key in it stops the start,** with a sentence saying to remove it and make a new key, because that one has been on the
    server.
  - A key whose primary key is expired or revoked can't be used at all, however good its subkeys look. Otherwise the newest encryption subkey
    that is valid now is used (bound to the key, flagged for encryption, not expired, not revoked), or the primary key when it may encrypt. This
    is the rule n3xu5's mail uses, which was checked against openpgp.js. RSA under 2048 bits is refused as well.
  - **At the start every key in the file must be usable,** or `serve` doesn't start and says which isn't and why. The operator is there to mend it.
  - The file is looked at again when it changes, at most once a minute, as the canary's files are. One that can't be read keeps the keys
    already in use, and says so in the log and the status.
- **It fails closed.** While it runs, a key that expires or is revoked is left out as long as another is left. When none is, the flow fails with
  a 503 that says nothing was saved, and nothing is written. It never stores a tip unsealed. (Nova, 2026-12-11: refuse the tip,
  rather than go on with a key past the end its owner set.) The log says so a month ahead, once a day, and the
  status says when each key ends.
- **`Seal { to, fields }` is a node.** It takes the fields wired to it and gives one output, `sealed`. All the fields go into one message, so which
  optional ones were filled in isn't visible. Inside, each field is its name and a colon on a line, then its value with every line indented four
  spaces. A visitor can't forge a field, since all they write is indented. The text is read in a terminal, so that holds for the screen too, when it is
  80 columns or wider: a long line is wrapped before the terminal would wrap it to its edge (it goes on after two spaces, a backslash and a
  space), and characters that move, reorder or hide text are replaced, those that show as nothing and could carry something hidden
  among them. The joiners and marks some scripts need are kept.
- **Length is hidden in steps.** The text is padded with spaces to the next of 1, 2, 4, 8, 16, 32 or 64 KiB before it is sealed. In the trial, tips of 1,
  300 and 1,000 characters gave messages of the same size. What is over 64 KiB is refused, naming no field's content.
- **`Sealed` is a field kind,** and it is what makes this hold. Only a `Seal` node makes one.
  - A collection whose field is `Sealed` can't store plain text in it: the wire doesn't fit. A message's field can be `Sealed` too, so a tip
    crosses services sealed. A form's or a request's can't, because nothing could say it was sealed to the right key.
  - It can be stored, sent, answered with, drawn on a page as its armoured text, and put in a `Notify`, which then mails a sealed message. It can't
    be compared, filtered or sorted.
  - Out: a string with `contentMediaType: application/pgp-encrypted` in JSON Schema, and `TEXT` with a check for the armour's first line in SQL.
- **What is sealed goes nowhere else.** In the flow that seals it, a value wired to a `Seal` may also go through `Validate` and be compared in an
  `If`, and that is all. Wired to a `Store`, a `Send`, a `Notify`, a `Respond` or a component as well, the site can't be exported or served, and
  `check` names the node. It is the mistake that would undo all of this without anyone seeing.
- **Sealing too late is caught.** A `Seal` whose value came in a message, or of nothing but rows read from a collection, seals what is already on
  disk; so does one whose value this flow stored and read back; and one whose value came in a request's address (`GET`, `DELETE`) seals what browsers and servers on the way have kept. It is the
  mistake of §27.1, and `check` says to seal it in the flow that takes the form.
- **Loosening is the designer's.** An agent may add a `Seal` or make a field `Sealed`. Only the designer, at the window, may change a field from
  `Sealed` to another kind or remove a `Seal` node, as with a component's grants (§23.1). More than that: **on a site
  that seals anything, what a visitor relies on is the designer's and stays as it is:**
  - every form: its controls, its words, where it sends and which versions show it, and no other form is added;
  - who may open a form's page: one that asks for signing in tells the server who writes;
  - code: no HTML island and no page code is added or changed, since either can hold a form or send one elsewhere; none is moved to a form's
    page, and scripts that are blocked stay blocked;
  - the profile and the ways to sign in, the site's and each mirror's (a profile may be put on, and a mirror added);
  - every flow that seals, or takes a message that holds something sealed, whole;
  - every collection those flows store into or read, since one more required field would make every tip fail while the visitor is thanked;
  - every field that takes only what is sealed.

  How a form looks, the words around it, pages, colours and every other flow are still an agent's to change. It is judged over everything an agent asks
  for at once, undo included. The rule says what is kept and not what is harmful. The first version counted and the second compared what might do harm,
  and the review of WC-35a went round each several ways. What an agent can still do is change a *link* or the words outside a form, and no rule can
  judge where those lead a visitor. The history shows every change it makes.
- **WebCraft never opens a tip.** There is no code to decrypt, in the editor, the command line or `serve`, and nothing asks for a passphrase. The
  journalist uses GnuPG, or any OpenPGP program, on a machine of their choosing.
- **Less is left on disk in general.** Every database is opened with `secure_delete` on, and its log is checkpointed and cut to nothing at stop and
  once an hour. That helps every site, since a person who is forgotten leaves the file too. It is no promise on a flash disk, and it is not a
  reason to seal less. The inbox keeps the day a message came, not the second.
- **The status** gains `sealing`: for each list, each key's fingerprint, when it ends and whether it is usable, and how many were sealed and how
  many failed. Never a name or an address from a key.

### 27.4 Limits, on purpose

- A data folder that has held plain tips still holds them. A design that starts sealing starts a new data folder, which `serve` asks for anyway
  when a collection changes, and the old one is the operator's to destroy.
- The server's memory can be written to a swap file or a crash dump. The guide says to encrypt swap and turn dumps off.
- **Not post-quantum, and flagged** (Nova, 2026-12-11: what isn't post-quantum is accepted, flagged in the system and in what designers
  and operators are told, and the standards kept current). Anyone who records sealed tips today could open them with a large enough quantum
  computer. The log says so when a list is read, the status has `post_quantum` for each key, and the guide says it where a key is made. The editor
  says it beside a `Seal` (WC-35d).
- An `If` may look at a value that is sealed, and where it goes next can tell one thing about it: a row stored only when a choice was "yes" says
  who chose it. Whoever designs such a flow decides that. The checks don't see it.
- The checks look inside one flow. A value kept by one form's flow and sealed later by another is sealed too late, and they can't know that the two are the
  same value.
- A revocation that another key was named to make (RFC 9580's "revocation key") isn't followed, since craft-openpgp doesn't. Put a file without that key
  in place instead.
- No files but pictures, which are sealed as §47.3 says.

### 27.5 The watch list (dated 2026-12-11; looked at every quarter, n3xu5-rs QUEUE row 69)

What would change §27.3, and what to look for each time:
- **Post-quantum encryption in OpenPGP.** The IETF draft (ML-KEM with X25519 or X448, in RFC 9580's form) and GnuPG 2.5's own Kyber keys, in an
  older form, don't open each other's messages. rPGP 0.21 has the IETF form behind a feature WebCraft doesn't turn on. **Switch when** the draft is an RFC
  and GnuPG, rPGP and one other program open the same key's messages. Then the guide makes such keys, and they are offered first.
- **Deadlines.** NIST IR 8547 plans to deprecate RSA and elliptic-curve keys by 2030 and disallow them by 2035. Look for a deadline moving earlier.
- **The integrity-protected form.** GnuPG still writes and reads version 1 only. Move to version 2 (AEAD) when it reads that too.
- **Argon2 for passphrases.** GnuPG 2.4 doesn't read Argon2-protected secret keys, so the sidecar (§28) uses iterated and salted SHA-256 until it does.

### 27.6 Slices, in order

- **WC-35a, sealing (done):** the module, the keys, the node, the kind, the checks, the status and the disk changes. The strongest model writes or reviews
  every line, and nothing in it is merged on a failed or skipped trial with real GnuPG.
- **WC-35b, getting them out:** a page that repeats over tips offers each as an `.asc` file, to those who may read the page; and the sealed
  tips can be put in a parcel (§28) for the offline machine, where the sidecar opens them (WC-37c) (The `.asc` part done 2026-12-14: a sealed value on a page is a
  link to a `data:application/pgp-encrypted` address named `<field>-<id>.asc`, before its text, so the page's own gate is the only one.
  The parcel part is WC-37c, done 2026-12-17: `parcel make --need open-tips`, and the sidecar's `openTips`.)
- **WC-35c, making the key:** done by the sidecar (§28): `makeKeys` and `checkKeys`, so **the journalist opens a test message before the form goes
  live.** `webcraft-cli seal check <file>` says whether a public key file can be used, for those who make keys with GnuPG. (`seal check` done 2026-12-14; `makeKeys` and
  `checkKeys` are the sidecar's core, WC-37a.)
- **WC-35d, in the editor:** the node and the kind in both views, "Seal what this form sends" on a form, and the sentence of §27.2 beside it,
  with "not yet post-quantum" in words (Done 2026-12-14: `sealForm` is one command, open to agents because it seals more and never
  less; the button is on the form's properties and the flow's settings; a sealed value's glyph is a padlock.)
- **Later:** a page that shows the key to visitors who want to encrypt a message themselves. It is off unless the operator turns it on, because a
  key holds the name and address it was made with.

## 28. The sidecar: a small app for the offline machine (WC-37, designed 2026-12-11 by C, from Nova's idea)

Sealing (§27) says keys are made offline and only public material reaches the server, and the roadmap promises a guide for "anything sensitive or
air-gapped". Nova, 2026-12-11: *a little sidecar AppImage that can carry a list of needs into the air-gapped space, walk a developer, designer,
operator or user through the steps, and bring back whatever information is needed.* This is that, for everyone and not only journalists.

### 28.1 What it is

- **A separate, small app, `webcraft-offline`** ("WebCraft Offline"), from this workspace, shipped as an AppImage on Linux and a zip elsewhere
  through the same release workflow (WC-29). It is the one thing that runs on the offline machine. The editor and `serve` never hold a secret key;
  this app is where one lives.
- **It has no network code at all.** Not switched off: not built in. CI checks its dependency tree for any HTTP, socket or DNS crate and fails if one
  appears. At start, and before every step that touches a secret, it looks at the machine's network interfaces and says plainly if any but loopback
  is up ("This machine is online. Unplug it, or turn its network off, before you go on"). It never refuses for that, since the person may know
  better, but it asks them to say so.
- **Accessible like every Craft app:** egui with AccessKit, every step by keyboard, read by a screen reader, large text, high contrast. The offline
  machine may be a borrowed laptop and its user may not be technical, so every step says what it is for, in a sentence, before it asks for anything.
- **Where it runs: Tails, in offline mode, is the recommendation** (Nova, 2026-12-11; n3xu5's own live images are shelved). Tails starts from a stick,
  keeps nothing unless told to, and can start with every network turned off; its Persistent Storage is encrypted, so the secret keys can live there.
  **With Qubes OS, a qube with no network** is better still, since the rest of the machine never touches it. Whonix belongs on the *online* side,
  for an operator who reaches the server over Tor; it isn't an offline machine. Any Linux machine with its network off will do, and the guide says
  what each choice gives up. **That the sidecar runs on the current Tails is checked before a release says so** (WC-37e): an AppImage needs FUSE, so a
  plain archive of the one binary is shipped beside it.

### 28.2 The parcel

What travels is a **parcel**: a folder, usually on a USB stick, that a person can open and read.

```
quiet-ledger.parcel/
  parcel.json        what is needed: the needs, in order, and who asked
  in/                what the needs bring: sealed tips, public keys, a canary's text
  out/               empty until the sidecar fills it: only what may come back
```

- **`parcel.json`** says the format and version, the site's name, when it was made, and the **needs**. A need is one of a fixed set of kinds, like a
  node (§18): a parcel names what to do and never carries code. An unknown kind is refused with a sentence, as an unknown node kind is.
- **Made by** `webcraft-cli parcel make <site> --data <dir> --need …` on the online side, or by hand. **Taken back by** `webcraft-cli parcel take
  <folder>`, which reads only `out/`.
- **What may come back is decided by the need's kind, on both sides.** The sidecar writes only those files into `out/`, and `parcel take` checks each
  one before using it: a public key must hold no secret key, which is the check §27.3 already makes; a check's answer must be only its lines; and, once a need returns
  one (`signCanary`), a signature must verify. Nothing else that it
  finds is used, and it says so. **A secret key, and anything a sealed tip held, can never come back**: there is no kind that carries either.
- **The online side believes its own record, not the parcel** (found in the review of WC-37a). `parcel make` keeps a record in the data folder:
  the needs it asked for, and for a check the digest of each key's test. `parcel take` acts on that record: a parcel whose needs differ from it is
  refused whole, one made elsewhere is refused, a check is judged against what only the record knows (so it can't be made up by whoever carries the
  stick), one take runs at a time in a data folder, and once everything in a parcel is settled it can't be taken again. A list's keys are put in
  place once: taken again, a parcel says they are in and doesn't put them in twice. A parcel made before a list's keys last changed can't put its
  keys in: it would bring back older ones (found in the third review).
- **Each key has a test of its own,** sealed to it alone and holding a random value. A key's line must carry its own test's value, so the main key's
  answer can't stand in for a spare that was lost (found in the second review). The sidecar sends a value back only when what it opened is a test, word
  for word: a sealed tip put in a test's place by a server that isn't trusted is answered "not opened", and nothing of it travels.
- **New keys are put in place only when the operator says so,** with `--accept` and each fingerprint, after comparing them with what the sidecar showed
  on the offline machine: a list's keys go in when every one of its fingerprints is named, and a fingerprint that came back for no list stops the
  take. `parcel take` shows only the first and last four digits of each, enough to find it on the sidecar's screen; the whole fingerprint given
  with `--accept` is typed from that screen, so the comparison is made by typing it. Two keys that can be
  sealed to, at least. The file they replace is kept, named for when, and never written over; the new one takes its place in one
  step, so a running server never finds none.
- **A parcel is untrusted on both sides.** Whoever controls the server can write the parcel, so every value in it is judged as hostile input with caps,
  and every text that someone will sign is shown whole, never summarised, before they sign it. Whoever finds the stick can read the parcel, so nothing
  secret is ever written to it unencrypted: the secret keys live on the offline machine, or on a second stick that never touches the online one.

### 28.3 The needs, first set

| Need | On the offline machine | Comes back |
|---|---|---|
| `makeKeys` (list `tips`) | Makes a key in use and a spare, each with its own passphrase, as GnuPG would read them. Asks for the spare to be saved to a second medium, and checks it can be read back. | Both public keys, in one file |
| `checkKeys` (§27, WC-35c) | Opens each key's own test, sealed to it alone, with that key | One line for each key: "opened" and its test's value, or "not opened" |
| `openTips` (WC-35b, WC-37c) | Opens the sealed tips it was given, shows them one at a time, and saves any the person chooses as plain files **on the offline medium only** | `<list>.read.txt`: the ids of the tips the person marked read, if they choose to send that back; else empty. Nothing a tip held |
| `signCanary` (§21.1) | Shows the text in full; the person edits it, dates it and signs it with the operator's key | `canary.txt.asc`, which `parcel take` verifies against `operator.pub.asc` |
| `rotateKeys` | `makeKeys`, and a revocation for the key it replaces, kept offline until it is needed | The new public keys |

Later needs follow the same shape: a wallet's watch-only key for the crypto nodes (ROADMAP), a member's n3xu5 recovery phrase (n3xu5-rs QUEUE 68),
and any of the identity parts of WC-36 that need a secret made somewhere safe.

### 28.4 Decided

- **One way to do the cryptography.** The sidecar uses rPGP, at the version craft-openpgp pins, as `serve` does (§27.3), and reads keys through
  craft-openpgp. Keys it makes are version 4 Ed25519 with a Curve25519 encryption subkey: what GnuPG 2.4 and every RFC 9580 program read today. They
  are not post-quantum, and it says so (§27.5); when the watch list says a post-quantum kind is ready, the sidecar makes that.
- **Every part of a secret key is protected, and must open with the passphrase:** a key read for use (one GnuPG exported, or a spare checked
  before it is put away) is read by craft-openpgp, must be one key protected all through, and must unlock whole. A message that says more than 16 MiB
  once opened is refused. Nothing is written into a parcel through a link.
- **Keys the sidecar makes don't expire yet: a limitation, not the design.** rPGP's key builder (0.21, and 0.22.1 and main as of 2026-12-11) can't
  set an expiry, though rPGP reads and writes the expiry subpacket and has an `ExpirationDuration` type. *For now:* a key is replaced with `rotateKeys`,
  and the guide says when. *The fix* (WC-37f): add an expiry option to rPGP's `SecretKeyParamsBuilder` upstream, offered as a pull request once
  Nova approves posting it; then move up to the release that has it and give the keys the sidecar makes a two-year expiry.
- **Secret keys are protected with a passphrase:** AES-256 with an iterated and salted SHA-256, which GnuPG 2.4 reads. Argon2, which RFC 9580 prefers,
  waits on the watch list (§27.5) until GnuPG reads it. The sidecar
  shows how to write it down and where to keep it, and says that a lost passphrase loses everything sealed.
- **It opens what GnuPG writes.** GnuPG compresses what it encrypts unless told not to, and the sidecar reads that. (rPGP and GnuPG 2.4.7 were tried
  both ways on 2026-12-11: a passphrase-protected key the sidecar would make opens in GnuPG, a key GnuPG exports opens in the sidecar, and a wrong
  passphrase is refused by both.)
- **The sidecar never sends, and never asks to.** It writes `out/` and says what is in it, in words, before the person takes the stick away.
- **It can be trusted only as far as its file.** The release workflow signs it, and the guide says how to check the signature on the online machine
  before copying it over. A reproducible build is a later step.
- **People bring their own keys too.** A key made by GnuPG works: `makeKeys` can import a secret key from a GnuPG export instead of making one, and
  `openTips` can use one.

### 28.5 Limits, on purpose

- Moving a stick between two machines is how most offline machines are attacked. The guide says to use a new or wiped stick for the parcel, and never
  to plug the offline stick into the online machine.
- The offline machine is only as safe as how it is kept. The sidecar can't tell whether it has been tampered with.
- Reading tips on a screen can be watched. The sidecar can't help with that.

### 28.6 Slices, in order

- **WC-37a, the parcel (done; the JSON Schema waits for WC-37b):** the format and its JSON Schema, `webcraft-cli parcel make` and `take` with the checks of §28.2, and the core of the sidecar with no
  interface (a library and its tests), each need's rule for what may come back.
- **WC-37b, the sidecar's window (done):** the steps, by keyboard and screen reader, with `makeKeys` and `checkKeys`, and the network check.
- **WC-37c, `openTips` (done 2026-12-17):** with WC-35b's export on the online side.
  - **Online:** `webcraft-cli parcel make --need open-tips=LIST:COLLECTION.FIELD[:before=ID]`. `LIST` must be a list a seal node of the
    site seals to. The field must be of kind sealed: `serve::admin::sealed_values` refuses any other and reads from the database of the
    service that owns the collection, newest first, or from the row before `ID` on. A value goes only when it is a sealed message by its
    packets, not just its armour (`webcraft_seal::is_sealed_message`: session keys encrypted to public keys, then one integrity-protected
    packet, nothing else), under an id that can name a file (`webcraft_model::tip_id_ok`); other rows are counted, said, and take no place.
    The CLI also keeps only tips with a session key for a key in `seal/LIST.pub.asc` (`Recipients::sealed_to_these`), so a field sealed to
    another list makes no parcel nobody can open. At most `MAX_TIPS` (256) go in a parcel; the CLI says how many older rows are left and the
    exact `:before=` that carries them. `parcel::make` checks each value again, so nothing readable reaches the stick, and brings each as
    `in/<list>.tip.<id>.asc`.
  - **What comes back** is `<list>.read.txt` (`Returned::ReadIds`): lines of ids, each one of the need's own tips, each once, **in the
    need's order**, or nothing. The sidecar writes only that (`send_back`), and `parcel take` reads it against its own record (`read_ids`),
    refusing anything else whole. With the order fixed, the one thing the file can carry is which of the tips are named: at most one bit a
    tip, 256 in all, chosen by the person, where `checkKeys` carries none (§28.3's table). A sidecar that ran someone else's code could hide
    that much in it; ours writes only what the person ticked. **Only `out/` is checked:** anything else on the stick is outside every check,
    so a stick that went to the offline machine is wiped before it goes again.
  - **Offline:** `open_tips` takes each key's passphrase off once (rPGP's `remove_password`, on a copy wiped when it is let go), then opens
    each tip, so 256 tips don't cost 256 passphrase derivations. A tip file is read only up to a sealed value's size, must be a sealed message
    by its packets, and opens to at most 1 MiB; one that isn't, or that no key opens, is said, not shown. `save_tip` writes `<list>-<id>.txt`
    (never over a file) only into a real folder that is not the parcel or inside it, judged by the folder itself (device and inode of every
    ancestor), not by how its path is spelt, since a FAT stick's `TIPS.PARCEL` is `tips.parcel`. The window also asks for a tick when the
    folder is on the parcel's disk, again for each folder. Between that check and the write, someone else on the offline machine could swap a
    folder; that machine is the person's own, and the final file is made new, never through a link.
  - **Memory, best effort:** what opens a tip reads into a buffer wiped when it is let go; a `Tip`'s text is wiped when it is dropped, and
    its `Debug` never shows it. The window shows a tip as a selectable label, never in a text field, whose undo history (egui keeps one for
    every field, for as long as the window is open) would keep copies; a passphrase field's undo history is emptied every frame, for every
    step that asks for one. rPGP's own buffers, and what egui lays out to draw, are let go and not wiped. Text the person copies goes to the
    clipboard, which the window says.
  - **Not authenticated:** anyone with the public keys can seal a message, so a tip carried on a stick could have been put there on the way.
    The window says so before the first tip; a tip is someone's words, never the server's. Signing what a parcel carries is not planned: the
    server's signature would say only that the server stored it.
  - **In the window:** what reading is for and that a screen can be watched (§28.5), the key (found by list in the keys' folder), then each
    tip with "I've read this one" and saving, then whether to send back the ids, off by default.
  - **Checked:** keys made through the window, tips sealed to them as `serve` seals, opened by either key in the core and through the
    window by keyboard and its accessibility tree; a tip sealed to another key is said; saving into the parcel, `out/`, `in/` or a link to
    them is refused; forged `read.txt` files (another id, an id twice, a tip's words, no final line feed, a carriage return) are refused by
    `take`; nothing a tip said is in any file of the parcel. `serve`'s sealing test sends real tips through a running server, one service
    and split, and reads them back with `sealed_values`; the CLI test makes a parcel from a seeded database and refuses a field that isn't
    sealed, a list no seal node names, and the rest.
  - **Reviewed** at Nova's word by a separate agent, 2026-12-17: no serious finding; five moderate and six minor, all mended above (tips kept
    in egui's undo history; tips past the newest 256 unreachable; the parcel check fooled by a path's case; the order of ids as a channel;
    a parcel that could fill memory), with the PR's own claims corrected where they said more than the code did.
- **WC-37d, `signCanary` and `rotateKeys`.**
- **WC-37e, getting it there:** the AppImage and a plain archive in the release workflow, their signature, and a check on the current Tails and a Qubes
  qube with no network.

## 29. Island scripts under `serve`'s page policy (issue #85, designed 2026-12-14 by C, built 2026-12-14 in #171–#173, held for review)

An HTML island (#83) keeps a hand-written page's `<script>` elements as they are. `webcraft-cli serve` sends every page with
`PAGE_CSP`, whose `script-src 'self'` lets only script files of the site run, so an island's inline script is blocked when the site
is served and runs through hosts that send no policy. That stays the default. This section is how a site can let those scripts
run under `serve` without weakening the policy for anything else.

### 29.1 Decided

- **Opt-in, per site.** One field, `Site.islandScripts`: `blocked` (the default, and every site today, not written to the file) or
  `hashed`. It is changed by one command (one undo step, open to agents) and shown in the site settings as "Let island scripts run
  when served", with one sentence under it: "Each script is allowed by its exact text. A changed script is blocked until the site
  is served again." Nothing turns it on by itself, importing included.
- **Hashes, never `'unsafe-inline'` and never nonces.** With `hashed`, a page's `script-src` gains one `'sha256-…'` source for each
  inline script its islands hold: `script-src 'self' 'sha256-A' 'sha256-B'`. The rest of the policy is unchanged, and so is the
  video line appended after it. A hash allows exactly one text, so an injected script still doesn't run. Nonces would need every
  response rewritten, and `serve` sends pages as the files the export wrote.
- **What is hashed.** A `<script>` with no `src` whose `type` is missing, empty, a JavaScript MIME type, `module` or `importmap`
  (inline import maps are governed by `script-src` too). Its text is taken from the island's source as the browser will see it: the
  characters between the start and end tags, with CR LF and lone CR made LF (the HTML parser does that before the script exists),
  as UTF-8, SHA-256, base64. Data blocks (`application/ld+json` and other types) don't run and aren't hashed.
- **What still doesn't run, and is said.** A script with a `src` on another origin (the policy names no other script origin; same
  origin ones already run), event-handler attributes (`onclick="…"`, which would need `'unsafe-hashes'`), and `javascript:` URLs.
  Each is listed once per island in the island's inspector and in `serve`'s start-up lines, by island and page, never by quoting
  the script.
- **Per page, not per site.** Each page's header carries only the hashes of the islands it serves, its shared parts included. `serve`
  already builds per-page state at start (`page_access`), so the policy becomes a map from page file to header value, with
  `PAGE_CSP` for every file that has no island script. At most 32 hashes on a page; more is a Problem in the editor, and `serve`
  refuses to start, naming the page, as it does for other broken rules (#61).
- **Computed from the model, checked against the files.** The hashes come from the islands in `Site`, which is what the designer
  approved, not from scanning the served HTML, so a script that reached a page some other way is never allowed. A test exports the
  test sites and checks that every hash matches a script in that page's file, so the export and the hash can't drift apart. They are
  computed when `serve` loads the site; a site saved later is served with new hashes when `serve` loads it again.
- **The onion profile is unchanged.** Rule 1 (§21.1) already refuses an HTML island holding a `<script>`, so under `onion` the field
  has nothing to allow. The editor greys the setting out under that profile and says why.
- **Ratings are unchanged.** An island is already unrated and makes the site rate `X` (§15, §12.5); allowing its script doesn't change
  that, and the rating's own page-policy server keeps `PAGE_CSP`.
- **What the operator sees.** At start `serve` prints one line, "3 island scripts on 2 pages may run (allowed by hash)", or nothing when
  the field is `blocked` and no island holds a script; with `blocked` and island scripts present it prints "2 island scripts are
  blocked by the page policy; the site setting can allow them". The status document (`/.well-known/webcraft-status`, WC-22d) gains
  `islandScripts: { allowed: n, blocked: n }`, counts only.
- **Other hosts.** The export writes no policy for non-onion sites, so other hosts keep running island scripts as they do today. A
  `<meta>` policy for exports is a separate question, not part of this.

### 29.2 Not decided here

- Hashing scripts that a page's own code (not an island) writes: page code is a framework target's business, and `serve` serves the
  plain export.
- `'strict-dynamic'`, which would let an allowed script load others. It widens what runs, so it waits for someone to need it.

### 29.3 Slices, in order

- **#85a, the field and the hashes:** `Site.islandScripts`, its command and schema, `webcraft_export::island_script_hashes(site,
  page)` with the rules above, the drift test against exported pages, and the Problem past 32.
- **#85b, `serve`:** the per-page header map, the start-up lines, the status counts, refusal past the limit; tests that an allowed
  script's hash is in its page's header and nowhere else, and that a changed script's old hash is gone after a reload.
- **#85c, the editor:** the setting, its sentence, the greyed state under `onion`, and the island inspector's line for each script that
  will or won't run.

**As built for #85a (2026-12-14):** the export re-indents an island to its place in the page, which changes the text between a script's
tags, so a hash of the island's source as stored would not match what the browser runs. The hashes are taken from the island's lines as the
plain export writes them, found by the line map the writer already keeps (`export_with_map`), and only from HTML islands of the model: a
script that reached the page any other way is never read. The function is `webcraft_export::island_scripts(site)`, every page at once, since
it renders the site; `island_script_hashes(site, page)` is one page's. A `<script src>` with a full address (a scheme or `//`) is counted as
another origin; one by a path runs already. The editor's problem for a page past 32 is computed only when the setting is on and an HTML island
holds `<script`, so a site without one costs nothing.

**As built for #85b (2026-12-14):** `crates/serve/src/islands.rs`. At start, unless the site is onion or has no HTML island, `serve` reads
`island_scripts(site)` once; with `hashed` it builds a map from page file to header value (the site's policy with the page's hashes added to
`script-src`, video origins kept), and with `blocked` it only counts. Each page answer carries a mark of its file name (the static page, or
the page drawn per request), and the handler picks that page's policy or the site's one. "Reload" is a fresh start: `serve` reads the site
once, so a saved change is served when it starts again. The status key is `island_scripts`, not `islandScripts`, because every key of the
status document is snake case; `blocked` counts the different scripts held back by the setting plus each thing an island holds that no policy
here allows, so it can be non-zero under `hashed`.

## 30. Alerts through the operator's own channel (WC-22e, issue #68, designed 2026-12-14 by C, built 2026-12-14 in #174–#176, held for review)

§16.3 asks for alerts sent where the operator already looks, never to a third-party tracker, and `docs/status.md` lists them as a later
slice. Status (WC-22d) is read when someone asks; an alert is the same counts, pushed when something crosses a line.

### 30.1 Decided

- **Off unless set up.** No channel, no alerts, and `serve` says nothing about it. Alerts never change how the site answers.
- **Two channels, both the operator's own:**
  - **ntfy:** an HTTP POST of a short text to a topic URL the operator gives, on their own ntfy server or ntfy.sh. HTTPS only, except
    `http://` to a loopback address (a server on the same machine). Sent with the workspace's `ureq` 3 and rustls, which `serve`
    already uses for sign-in, so no new dependency.
  - **mail:** a file in the same mail folder `Notify` writes for the operator's mail program (`storage.mail` in status), addressed to the
    owner address `serve` already has. WebCraft speaks no SMTP and keeps no SMTP settings: whatever sends the operator's `Notify` mail
    sends alerts too. An alert file counts against the folder's limit like any other, and when the folder is full the alert is dropped
    and logged, never the site's own mail.
  Either, both, or neither. A site with no `Notify` owner address can't use mail and is told so at start.
- **Where the settings live: one file in `--data`,** `alerts.toml`, never the site file (the site file is shared and published; the channel
  is the operator's).
  ```toml
  ntfy = "https://ntfy.example.org/my-site-alerts"
  ntfy_token_file = "ntfy.token"   # optional, relative to --data
  mail = true
  ```
  The token is in its own file, read at start and when its modification time changes (the canary's rule, §21.1). `serve` refuses to
  start if the token file can be read by anyone but its owner (mode wider than `0600` on Unix), naming the file and the mode. The token is
  sent only as `Authorization: Bearer …` to the topic's own host, never in a URL, and is never printed, logged, put in status or in an error
  (errors say "the ntfy server refused the token", not the token). A redirect to another host is not followed. `serve --alerts-test` sends one
  "test alert from <site name>" through each channel and exits, so the operator can check the setup.
- **What raises an alert.** Each is a line crossed, read from the counts status already keeps, checked once a minute:
  1. **A flow is failing:** `failures` for one flow up by 5 or more within 10 minutes.
  2. **A schedule is behind:** a scheduled flow with `failed_tries` of 3 or more.
  3. **The mail folder or an outbox is filling:** past 80% of its limit (8,000 of 10,000), and again at 95%.
  4. **Messages died:** a service's `dead` went up.
  5. **A peer is unreachable:** `serve --service` with a peer whose last 5 tries failed.
  6. **The rate limit is refusing a lot:** `rate.limited` up by 100 or more within 10 minutes (a flood, or a limit set too low).
  7. **The database is large:** `db_bytes` past a size the file sets (`db_alert_mb`, off unless set).
  8. **The canary is stale or doesn't verify** (§21.1), once a day while it stays so, the same rule as its log line.
  9. **A sealing key ends within 14 days, or sealing `failed` went up** (§27).
  The lines are fixed in this slice, except the database size; making the others settable waits until someone needs it.
- **No flood.** An alert is sent when a condition starts, not while it lasts. The same condition is sent again only after it has cleared
  and come back, or after 6 hours if it never cleared ("still: …"). Across all conditions at most 10 alerts an hour per channel; past that,
  one "alerts paused for an hour, N held back" and then nothing until the hour ends. A condition that clears sends "cleared: …" once, so
  the operator knows they can stop looking.
- **What an alert may say: what status may say, and less.** The site's name, the condition in words, flow ids, service ids, collection
  names, counts, ages and the time. Never a field value, a row, a message's data, an address, a path a visitor asked for, a header, a
  person, or a key's name: the same list as status's "What is never in it". The text is made only from those values, from fixed sentences,
  so nothing a visitor sends can reach it. Example: "contact-site: flow `contact` failed 7 times in the last 10 minutes (last at 14:02 UTC)."
- **Under the onion profile,** ntfy is allowed only to an `.onion` topic or loopback (`serve --onion` keeps no clearnet connection of its own),
  and mail as usual. The alert text never says the site is an onion site or gives its address.
- **Sending never holds up the site.** Alerts go through a small queue on their own task with a 10 s timeout per send; a failed send is
  retried once after a minute, then dropped and counted. Status gains `alerts: { sent, failed, held_back }` per channel, counts only.

### 30.2 Not decided here

- A history of alerts, other channels (Matrix, Signal, webhooks), and settable thresholds: each when someone asks.
- Alerts in the editor's Status tab: it reads status on demand (§16.3) and stays that way.

### 30.3 Slices, in order

- **WC-22e1, conditions and their state:** the checker over status's counts, start/still/cleared, the hourly cap, and the fixed sentences,
  tested with a clock and counts set by the test. No channel yet.
- **WC-22e2, the channels:** `alerts.toml`, the token file and its mode check, ntfy over `ureq` and mail into the mail folder,
  `--alerts-test`, the onion rule, and status's `alerts`. Tested against a local fake ntfy server on a free port, never a real service, with a
  test that no log line, error or status answer holds the token.
- **WC-22e3, the guide:** `docs/status.md` gains "Alerts", with the file, the conditions and an ntfy example.

**As built for WC-22e1 (2026-12-14):** the checker reads the status document itself (`Reading::from_status`), so an alert can only
say what status says. Two readings of §30.1 had to be made. Status counts a peer's failed tries since the start, not in a row, so "a peer is
unreachable" is 5 or more failed tries within 10 minutes with no delivery in that time. The cap's pause is one alert at the 11th, "more than
10 alerts this hour, so alerts are paused until 15:00 UTC; status counts the ones held back": the number held back isn't known when the
pause is sent, so it goes in status (`held_back` for each channel under `alerts`, WC-22e2) instead of the alert. Sealing counts are summed over every list, so no
list's name is in an alert. Messages that died and sends that couldn't be sealed are "went up within 10 minutes", so they clear 10 minutes
after the last one.

**As built for WC-22e2 (2026-12-14):** `alerts.toml` is read by a small parser of its own (a quoted string, true or false, or a whole
number, each key once, `#` comments), so no TOML crate is added; anything else stops the start, naming the line. serve has no owner address
to send to: the mail folder's files carry none, as `Notify`'s don't, so the mail channel writes the alert as one more file there (`Alert:`
names the site) for whatever already sends the operator's mail, and it counts against the folder's limit. The start is not refused for a
missing address. A failed send is tried once more at the next look, a minute later, then dropped, logged and counted. Status has `alerts:
{ ntfy, mail }`, each `{ on, sent, failed, held_back }`. The token file must be a plain file inside `--data`. `serve --alerts-test` reads
`alerts.toml` and sends through each channel without starting the server, printing a line for each and exiting with 1 if any failed.

## 31. Translations: how the editor gets other languages (issue #17, designed 2026-12-14 by C, not built)

Every string the editor shows already goes through `tr()` (`crates/ui/src/i18n.rs`) with the English text as the key, and
`crates/ui/tests/strings.rs` checks that nothing goes around it. This section is where the other languages come from and how one is
chosen.

### 31.1 What craft-libs already has (house rule 16)

`storytold/craft-libs` has the whole of it, at the revision WebCraft already pins (`62f7a7e`):
- **`craft-i18n`:** lookup with fallback (`pt-br` → `pt` → English), plurals on CLDR rules, `{name}` placeholders with right-to-left
  isolation, language names, the system's language, a pseudo locale, and a checker (`check_all`) for tests.
- **`craft-i18n-build`:** embeds the catalogs from a `build.rs`, from a checkout named by `CRAFT_I18N_DIR`, and embeds nothing when it is
  unset (English only, so a developer's build needs nothing).
- **The catalogs live in `storytold/craft-i18n`,** one folder per language, `locales/<locale>/<app>.tsv` beside a shared `common.tsv`.
  craft-libs' AGENTS.md rule 16: feature work adds English only, translations are added in craft-i18n, and a missing translation shows
  in English and never blocks a pull request or a release.

So WebCraft writes no format or lookup of its own. It is one more app on the craft-i18n catalogs, with the catalog name `webcraft`.

### 31.2 Decided

- **The file format is craft-i18n's,** one file per language, reviewable as text: `locales/fr/webcraft.tsv`, each row
  `context⇥English⇥translation`, `#` comment lines, `@plural` rows for counts ("{n} page|{n} pages"). A translator never touches
  WebCraft's repository.
- **`tr()` keeps its signature.** It becomes `I18N.t(current(), english)`. `I18N` is a `static` and the English text is `&'static`,
  so the answer is `&'static str` and none of the 2,270 calls change. `current()` reads one atomic set from the preference. The strings
  test stays as it is.
- **How a language is picked.** `Prefs.language`, `"auto"` by default: the system's language (`I18N.system_lang()`), else English.
  Preferences gains **Language** with "Same as the system" first, then each offered language by its own name (`I18N.name`), English
  always. A change shows at once: egui draws every string again each frame. Text already made into a sentence and kept (a status
  line) changes when it is next made. The web build uses the browser's language and keeps the choice in its stored settings, as it keeps
  the rest.
- **A missing string is English,** row by row, as craft-i18n does. Nothing warns the person using the editor.
- **Which languages are offered.** Only those whose catalog is embedded and whose script the editor can show: WebCraft passes its own
  list to `I18n::new`, so a catalog in craft-i18n doesn't by itself put a language in the menu. Left-to-right languages in Latin, Cyrillic
  and Greek come first. A right-to-left language (Arabic, Hebrew) is offered after the editor's panels are checked mirrored, and a CJK one
  after its interface font is embedded (craft-fonts-build's subset to the catalogs, as craft-i18n-build's README shows). Each is a slice
  of its own.
- **Release builds embed the catalogs.** A file `craft-i18n.rev` pins the craft-i18n commit (craft-libs does the same). The release
  workflow checks it out and builds with `CRAFT_I18N_DIR` set and `CRAFT_I18N_REQUIRED=1`, so a release can't ship English-only by
  mistake. Day-to-day builds and CI tests embed nothing unless asked.
- **What isn't translated.** The sites people make (their text is the designer's), exported files, log lines, and product and format
  names (WebCraft, Zola, Tailwind, SFTP). The CLI's messages are a later question.
- **Sentences built from pieces are fixed over time.** Today some lines join `tr()` pieces with `format!`, like
  `format!("{} {}: {}", tr("Couldn't select"), path, tr(…))`, which fixes the English word order. Each becomes one string with
  placeholders through `I18N.fmt` (and counts through `trn`), file by file. The strings test gains a check that lists `format!` templates
  holding more than one `tr()` call, so the list only shrinks.

### 31.3 How a translator checks their work without building Rust

1. **The rows:** craft-i18n's own CI checks every row on their pull request (columns, placeholders that match the English, plural form
   counts), with the same rules the app reads by.
2. **What to translate:** `webcraft-cli strings` (in the released CLI) prints every English string of the editor as a `webcraft.tsv` with
   empty translations, and `webcraft-cli strings --compare <file.tsv>` lists the rows the editor no longer has and the strings the file
   is missing. Both come from the same list `tests/strings.rs` builds.
3. **Seeing it in the editor:** the desktop editor's Preferences has **Try a translation file…**: it reads one `.tsv`, checks it with
   `check_all` and shows the problems with their line numbers, then shows the editor in it until the editor closes. Nothing is saved,
   the file is never sent anywhere, and the pseudo locale is offered there too, to spot strings that don't go through `tr()`.

### 31.4 Slices, in order

- **#17a, the wiring:** craft-i18n and craft-i18n-build from the pinned craft-libs, `build.rs` in `webcraft-ui`, `tr()` on `I18N`,
  `Prefs.language` and the Language choice, offering English only until a catalog exists, and `craft-i18n.rev` with the release workflow
  change (a CI file, so its own pull request, rule 17).
- **#17b, the translator's tools:** `webcraft-cli strings` and `--compare`, and Try a translation file.
- **#17c, whole sentences:** the strings test's `format!` check and the first files moved to `fmt` and `trn`.
- **Then languages,** each a contribution in craft-i18n plus one line in WebCraft's offered list; right-to-left and CJK after their own
  checks.

**As built for #17a (2026-12-14):** craft-libs at the pinned revision has `craft-i18n` but no `craft-i18n-build` crate; its README
leaves the embedding to each app's `build.rs`, following craft-i18n's `docs/integration.md`. So `crates/ui/build.rs` does it with the
standard library alone: each folder of `$CRAFT_I18N_DIR/locales/` with a `common.tsv` or a `webcraft.tsv`, as `include_str!`, and
`CRAFT_I18N_REQUIRED=1` stops a build that has none to embed (the rule craft-libs' `craft-proof` build script follows). The craft-i18n
README names the catalog repository `benandez/craft-i18n`; which one `craft-i18n.rev` pins is settled in that pull request. The current
language is held in a `RwLock`, not an atomic, since craft-i18n's `Lang` can't be made from a number; `tr()` takes its read lock once a
call. "Same as the system" is the browser's language in the web build (`sys-locale`'s `js` feature, which craft-i18n turns on there).

**As built for #17b (2026-12-14), the first half:** a small crate, `webcraft-strings`, lists in its `build.rs` every literal written
straight inside `tr(…)` in `crates/ui/src/` (folders too, leaving out unit tests after `#[cfg(test)]` and `tests.rs` files), escapes read, sorted, each once, as
`webcraft_strings::strings()`, so the CLI has the list without linking the editor. `webcraft-cli strings` prints them as a `webcraft.tsv` with the translations empty, after three `#`
lines for the translator; `webcraft-cli strings --compare FILE [--json]` names each row whose English the editor no longer shows (by
line), each string the file has no row for, and each line that isn't three columns with craft-i18n's escapes, and exits 1 when a row is
gone or a line unreadable (a missing row is normal: it shows in English). Rows in a reserved context (`@plural`, `@id`, `@msg`) are left
out, since the editor has none yet. The strings test checks that the list holds every string its own scan finds. **Not built yet:**
Try a translation file in Preferences, left for a slice of its own (#17b2) since it needs a catalog read at run time behind `tr()`.

**As built for #17b2 (2026-12-27), and what it changes above:**
- **The catalogs live here,** `locales/<language>/webcraft.tsv`, not in craft-i18n. craft-i18n keeps an app's rows in the app's own repository until the
  app's cutover (its `docs/integration.md`), and WebCraft isn't one of its apps yet. So there is no `craft-i18n.rev` and no change to the
  release workflow: a merged file is in the next build of any kind, and a translator waits for nobody but this repository. If WebCraft joins, craft-i18n's
  `tools/sync_app.py` takes the rows over. `crates/ui/build.rs` is now craft-libs' `craft-i18n-build`, whose `app_dir` is made for this;
  `CRAFT_I18N_DIR` still adds a checkout's rows and shared words to a build that asks for them.
- **A language is offered when its folder is there.** A test tries each file in the window and refuses one with a row craft-i18n can't use, without the
  language's own name, with a letter the editor's font lacks (Vietnamese's are among them), or read right to left. Whether enough of it is translated is judged at the merge, since
  "Same as the system" picks the language too.
- **Trying a file** reads it through the editor's `Files`, looks its rows up in a second `I18n` that is kept until the editor closes (`tr()` hands out
  `&'static str`), and touches no setting. The pseudo locale isn't offered: craft-i18n keeps it to debug builds.
- **`tc(context, english)`** is for a word with two meanings ("Fill" the button and "Fill" the size), a row each; without its own row it takes the plain one.
- **The menus are made again** when the language changes. They were kept from frame to frame, so a language chosen in Preferences left them in the old one.

**As built for #17c (2026-12-14), the first file:** `tf(english, args)` in `webcraft-ui` is `tr()` and craft-i18n's `fmt` together: one
sentence with `{name}` placeholders, looked up whole, so a translator can put the words in any order. Paths and numbers go in through
`ltr`, whose marks `fmt` takes off again in English. The scanners in `tests/strings.rs` and `webcraft-strings` read `tf(…)`'s text as
they read `tr(…)`'s. A new test counts, per file under `src/`, the `format!` calls that join two or more `tr()` pieces, against a list
(`PIECED`) that may only shrink: 134 such lines when it was written, 124 after `files_area.rs`, the first file moved, went to none. The
English each line shows is unchanged. Counts still say "1 files" in some places; those move to `trn` with the `@plural` rows, which
`webcraft-strings` doesn't list yet.

## 32. Publishing over FTPS (issue #15, designed 2026-12-14 by C, not built)

People coming from Dreamweaver publish over FTP (storytold/artcraft#2220). WebCraft publishes over SFTP, WebDAV, S3 and git. The issue
already decided the limits: **FTPS only** (explicit TLS, certificate checked), never plain FTP; the password only in the keychain; and
it is a `Store` (`crates/publish/src/store.rs`), so drafts, versions and approval come from `FilesHost` (WC-16f1) as for the others.
This section is what the issue asks for before code: the crate, its licence, its TLS, and craft-libs.

### 32.1 What already exists

- **craft-libs (house rule 16):** nothing. No crate or design names FTP (checked at the current `main`, `d180bd3`).
- **The crate: `suppaftp` 13.1.** MIT OR Apache-2.0 (to confirm on craft-contrib's `standards/licences.md`, rule 26, before the brief).
  It has a blocking client, which fits `crates/publish` (no async runtime there), and the feature `rustls-ring`: rustls 0.23 with the
  `ring` provider, which is what the workspace already builds for ureq (`rustls-no-provider` + `_ring`). Of its own dependencies, `jiff`,
  `thiserror`, `log` and `regex` are already in the lockfile; `lazy-regex` (MIT) and its macro crate are new. No OpenSSL, no native-tls.
  It speaks explicit FTPS (`AUTH TLS`, then `PBSZ 0` and `PROT P`), `MLSD`, `EPSV`/`PASV`, `RNFR`/`RNTO` and `DELE`.

### 32.2 Decided

- **A host kind `ftps`,** `HostRef::Ftps { host, port, user, folder }` in the site file, port 21 by default. The password is in the
  keychain under the host, as WebDAV's is. Nothing secret is in the site file, in `describe()`, in errors or in logs.
- **Explicit TLS before anything else.** Connect, `AUTH TLS` at once, and refuse the host if the server doesn't accept it. The user
  name and password are sent only after the handshake. The data connections are protected too (`PROT P`); a server that won't do
  `PROT P` is refused, because the site's files would otherwise cross in the clear. Implicit FTPS (port 990) isn't offered: it is
  the older form, and the issue chose explicit.
- **The certificate is checked by the operating system,** with `rustls-platform-verifier` (already in the lockfile for ureq), for the
  host name the person typed. A self-signed or expired certificate is refused with a sentence that says which. There is no "accept
  anyway"; a later slice can add pinning a certificate the person checked, if someone needs it.
- **Data connections are passive only:** `EPSV`, else `PASV`. The address in a `PASV` answer is ignored and the control connection's
  host is used (suppaftp's NAT workaround), so a server can't send WebCraft's data connection elsewhere. Active mode isn't offered.
- **Many FTPS servers require the data connection's TLS session to resume the control connection's** (vsftpd's
  `require_ssl_reuse`, FileZilla Server). The client config keeps rustls' session cache and uses it for both. The first brief's tests
  must show this works against such a server; if suppaftp can't do it, that stops the slice and comes back here.
- **Listing reads `MLSD`** (RFC 3659), whose lines are facts with a defined form, never `LIST`, whose output differs by server. A server
  without `MLSD` is refused with that reason. Types `file` and `dir` are read; `OS.unix=symlink` and anything else is reported as a
  link and never followed. `size` and `modify` fill `Listed`.
- **Writing is a temporary name, then a rename,** as for SFTP: `STOR` to `.webcraft-tmp-<n>`, then `RNFR`/`RNTO` over the final name. A
  server that refuses to rename over an existing file gets `DELE` then the rename, and the host is described as "replaces files
  with a short gap", since the live site is only ever moved by `FilesHost` and a visitor may see the gap. Folders are made with `MKD`
  as needed. Every path passes `path_ok` first, and a path with a character FTP can't carry in a command (a line break, a leading
  space) is refused.
- **One connection per batch.** `put_many`, `delete_many` and `get_many` sign in once, as the SFTP store does, with a 20 s connect timeout
  and a 60 s timeout on each command, and `QUIT` at the end.
- **The limits are `Store`'s:** 25 MB a file, 2,000 files, `MAX_LISTED`, so FTPS needs no rule of its own.
- **In the editor,** Publish › Add a host lists "FTPS (FTP over TLS)" with one sentence: "For hosts that only offer FTP. Your password
  and files are sent encrypted, and the server's certificate must be valid." A host that offers only plain FTP can't be used, and
  the sentence after a refused connection says so plainly, with SFTP as the suggestion.

### 32.3 Not decided here

- Pinning a certificate, implicit FTPS, active mode: each if someone needs it.
- Resuming a large upload that was cut off: `Store`'s 25 MB limit makes it unneeded today.

### 32.4 Slices

- **#15a, the store:** `ftps.rs` behind the `publish` feature (the web build has none of it), `HostRef::Ftps` and the keychain entry.
  Tested against a small FTPS server written for the test, in process, with a certificate made for the test: the order of `AUTH TLS`
  before `USER`, refusal without `PROT P`, a `PASV` address that is ignored, session reuse required, `MLSD` read, a symlink not
  followed, rename and the `DELE` fallback, and that no password appears in any error or log line. The credential and TLS code gets a
  line-by-line review, as the issue asks.
- **#15b, the editor:** the host in Add a host, its fields and sentence, and the refusals in words.

## 33. Editing text in the live preview (WC-20, issue #3, designed 2026-12-14 by C, WC-20a, WC-20b and WC-20c built 2026-12-14, held for review)

People coming from Dreamweaver change words on the rendered page (Live View), not only in the canvas or the code view
(storytold/artcraft#2220). WebCraft's canvas lays pages out with its own engine (`crates/preview`), whose text widths are approximate,
so the place to see the real page is a real browser. The review layer (WC-16b, §14.4) already runs a script of WebCraft's own in a
browser and turns what comes back into commands, never HTML. WC-20 is an edit layer on the same path.

### 33.1 Decided

- **"Edit in browser" (desktop, View menu).** The editor starts a small server on `127.0.0.1` at a free port, exports the current site
  as an **edit build** into memory, and opens the current page in the person's own browser (craft-platform's `open_external`). The
  server stops when the person chooses Stop editing in browser, closes the site, or closes the editor.
- **The edit build is the plain export plus two files**, `edit/edit.js` and `edit/edit.css` from `crates/export/assets/edit/`, written as
  the review layer's are (vanilla, every class `wce-`). Each element whose words are its own (`Element.text`) carries
  `data-wce-path="0/2/1"`, its path in the page, and `tabindex="0"`. Nothing else differs from the live export, so what the person sees
  is what publishes. Live export and the review build are unchanged.
- **Text only, in this slice.** The model has no inline content (§7), so an element's text is one plain string: the layer edits it as
  plain text (`contenteditable="plaintext-only"`, with a fallback that strips anything pasted down to text). Enter ends the edit in a
  one-line element (a heading, a button, a link) and adds a line break in a paragraph; Escape puts the words back; leaving the element
  saves. Islands, page code, data holes (WC-28) and form controls' values are outlined and say "Change this in WebCraft" instead. A
  breakpoint never holds text (`Overrides` has none), so the words are the same at every width.
- **Edits come back as commands.** Saving POSTs `{ page, path, version, text }`; the editor checks it and applies `SetText` as an ordinary
  command: one undo step, grouped with the next edit of the same element as typing is, seen by agents and the Problems list like any
  other change. The text passes the same checks as typing in the canvas (no control character but a line break, the same length limit).
  Nothing the browser sends is ever applied as HTML.
- **One version, no surprises.** Each answer carries the document's change counter. A POST made against an older version, or for a path
  that no longer has that element, is refused with 409, and the layer says "This page changed in WebCraft. Reload to edit it."
  The layer asks for the version once a second while its tab is visible, and reloads the page itself when the editor changed something
  (keeping the scroll position and, if it can, the element in focus), so the browser follows edits made in the canvas.
- **Locked to this computer and this session.**
  - It listens on loopback only, never another address, and has no setting to change that.
  - Every address is under a random 128-bit token (`/e/<token>/…`), made when the server starts and never written to disk or a log.
  - The `Host` header must be `127.0.0.1:<port>` (so a page on another site can't reach it by DNS rebinding), a POST must carry
    `Content-Type: application/json` and an `Origin` of the same address, and there are no CORS headers.
  - A body over 64 KiB is refused. Answers carry `Cache-Control: no-store` and `serve`'s page policy (`PAGE_CSP`), so the edit build runs only its
    own files.
- **The server is small and blocking.** The editor has no async runtime and this needs three files and two routes, so it is
  `std::net` in a thread of its own, one request per connection (`Connection: close`), with `Content-Length` required and a time limit on
  each read. The brief may choose a crate already in the lockfile instead, if one serves HTTP without an async runtime; it adds none.
- **Keyboard and screen readers.** Every editable element is reachable with Tab; Enter (or F2) starts editing; a polite live region says
  "Saved" or why not. The outline has a 3:1 contrast and follows forced colours, as the review layer's does.
- **Agents change nothing here.** They already edit text through commands; the browser is one more source of the same commands.

### 33.2 Not decided here

- Editing styles, moving elements, or choosing an element in the browser to select it in the editor's Layers (a likely next slice:
  Alt-click selects).
- The web build: it runs in a browser already, so its version is the edit build in a frame of the editor, talking by `postMessage`.
  Designed when the web build's canvas is settled.
- Servo or another engine inside the editor, noted in `docs/gaps.md`: this design doesn't need one.
- Inline content (bold words inside a paragraph): waits for §7.

### 33.3 Slices, in order

- **WC-20a, the edit build:** `webcraft_export::edit_build`, the `data-wce-path` and `tabindex` attributes, the two asset files and their
  tests (paths match the model's; live export and the review build stay byte for byte as they were).
- **WC-20b, the server and the commands:** the loopback server, token, `Host`/`Origin` checks, the version and 409, `SetText` through the
  editor's command path; tests over a real socket in process, including a rebinding `Host`, a foreign `Origin`, a stale version and a
  body too large.
- **WC-20c, in the editor:** the View menu item, opening the browser, Stop, and the status line saying where it is open. Driven by hand in
  a browser on the laptop (the cloud session has no browser).

**As built for WC-20a (2026-12-14, held for review):** `webcraft_export::edit_build` (`crates/export/src/edit.rs`) builds the site
through the same walk as the live export with a third kind of build beside live and review (`Build::Edit`), so every check and refusal is
the export's; the onion profile refuses it as it refuses a review draft. An element is marked only when its words are its own *and* it
holds no element, since the layer edits plain text and `innerText` would carry a child's words with it; such an element is left as it
is, unmarked. The path is filled in after the tree is whole, so with mirrors it is the whole design's path (`path_in_all`), the one
`SetText` needs. `<body>` carries `data-wce-page`. The pages name no address: `edit.js` finds the server from its own script's
address (`new URL("../", script.src)`), so the token stays out of the pages. It posts `{ page, path, version, text }` to `_wce/text` and
asks `_wce/version`, both under that base, which WC-20b serves; it never reads or writes HTML (`innerText` and `textContent` only), a
paste is inserted as text, and a form's submit is stopped. **Not built in WC-20a:** the "Change this in WebCraft" outline on islands,
page code and form controls' values; those elements are simply not offered yet.

**As built for WC-20b (2026-12-14, held for review):** the server is its own small crate, `crates/live` (`webcraft-live`), so it has
no egui or export dependency and its tests talk to it over a real socket: a wrong token is 404; a `Host` other than `127.0.0.1:<port>`
is 421, token or not; a POST with a foreign or missing `Origin` is 403 and one not sent as JSON is 415, before the editor sees it; a body
over 64 KiB is 413, a chunked one 411, a head over 8 KiB 431; a change that isn't page, path, version and words (or has a control
character but a line break) is 400. Answers carry `Cache-Control: no-store`, `webcraft-serve`'s `PAGE_CSP` (copied; a test reads
`crates/serve/src/app.rs` and checks the copy), `nosniff` and `no-referrer`, and no CORS headers. The editor's half is
`crates/ui/src/live_edit.rs` behind the `live-edit` feature (on for the desktop app, off for the web build): `App::start_live_edit`,
`stop_live_edit`, `live_edit_address` and `live_edit_step`, which `App::ui` calls each frame. A change made against another version,
or for a page or element that isn't there, is 409; one for an element that holds others is refused (422) with words through `tr`; one
on another page is applied there and the page and selection open in the editor stay as they were. It goes through `App::apply` as
`SetText` in a typing group of its own (from 2^62 up), shared with the next change of the same element while nothing else changed,
so one undo takes back a run of edits; emptied words leave the element with none, as an emptied field does. The build is remade at
once after a change from the browser, before the answer goes, so the version the browser is told is the one served; after a change
made in the editor it is remade at most every 300 ms. Opening another site stops the server. **Not built in WC-20b:** pictures and
other site files are not served (the edit build is its text files only).

**As built for WC-20c (2026-12-14, held for review, not yet driven by hand):** View > Edit in browser (`view.edit_in_browser`, a check
item, desktop only through the `live-edit` feature) starts the server and opens the open page through `Files::open_link`, the same
opener the Publish area uses for n3xu5's page; choosing it again stops it. The status line says "Editing in your browser, at
127.0.0.1:<port>" and how to stop; it never shows the address, which holds the token. If the browser can't be opened the server stops
at once and the status line says so. **Known, not changed here:** the address with its token passes through the system's opener
(`open`, `explorer.exe`, `xdg-open`), so another program of the same person could see it while it runs, and it stays in the browser's
history; both are harmless once the server stops, since a new start makes a new token and port. **Left:** driving it by hand in a
browser on the laptop (Enter, Escape, paste, a screen reader), and Stop when the editor closes is the process ending, which drops the
server.

## 34. Markdown (issue #185, designed 2026-12-16 by C, #185a built 2026-12-16)

Issue #185 asks for Markdown, "as many different forms as possible", starting with MultiMarkdown, because it is faster to write
than placing blocks one at a time. This section settles where Markdown sits in WebCraft, which flavour comes first, and how the
others follow, before any code.

### 34.1 What already exists

- **craft-libs (house rule 16): `craft-markdown`**, at the revision WebCraft pins (`7c069a8`). It reads and writes a CommonMark
  subset plus GitHub's pipe tables and strikethrough, to and from the `craft-flow` model: headings, paragraphs, block quotes,
  fenced and indented code, thematic breaks, nested lists, tables, emphasis, strong, code spans, inline, reference and autolinks,
  images, escapes and character references. Its input is treated as hostile (bounded nesting, capped tables, one warning per
  kind of thing left out). Raw HTML is not passed through: only comments, `<br>` and `<a id>` anchors are read. An image that isn't
  a `data:` address becomes its alt text. craft-libs already has an open issue for footnotes and front matter (#4328).
- **n3xu5** has its own small renderer for mail and member pages (`n3xu5-core`'s `markdown.rs`, D-42). It is not a second choice
  for WebCraft: it is n3xu5's, it emulates an older JavaScript renderer, and WebCraft takes its parts from craft-libs.
- **WebCraft itself** had no Markdown content when this was written. The importers reported the Markdown pages of Hugo, Jekyll,
  Eleventy, Astro and Zola projects and skipped them; the Zola export wrote front matter only; the site guide is Markdown, but
  only as output. (#185c reads and writes them for all but Astro.)
- **The model has no inline content** (§7). An element's text is one plain string written before its children, so "a *word* in a
  sentence" can't be held as elements today. Anything that turns Markdown into ordinary elements would lose emphasis and links
  inside paragraphs until inline content exists.

### 34.2 Decided

- **One way to read and write Markdown: `craft-markdown`.** No pulldown-cmark or comrak in WebCraft. A flavour or construct it
  lacks is added to `craft-markdown` upstream (D-50: it helps an upstream we like and supports another standard), never in a reader
  of our own.
- **Markdown is an element that keeps its source: `Tag::Markdown { flavour }`, its text the Markdown as written.** It sits where a
  paragraph or a section could, and its source is saved as typed, so it round-trips exactly and needs no inline content in the
  model. Converting a Markdown element into ordinary elements is a later command, offered only once inline content lands, so
  nothing is lost.
- **On export it is HTML, written by WebCraft's own writer from `craft-markdown`'s flow.** Headings, paragraphs, lists, quotes, code,
  tables, `em`, `strong`, `del`, `code` and `a`. Every link target goes through the model's `Href` rules, as a link element's would;
  a target they refuse is written as its text and listed in Problems. No raw HTML reaches the page, so a Markdown element adds no
  script, no style and nothing to the page policy. To Hugo, Jekyll, Eleventy, Astro and Zola a page made only of Markdown elements
  is written as a `.md` content file with front matter, so those generators render it themselves.
- **Images name the site's own files.** `![alt](images/chair.jpg)` is kept when the path is a file in the site's `images/`, and is
  written as an `img` with its alt text. Any other address (another origin, `data:`) is refused and listed in Problems, so a
  Markdown element never loads anything from elsewhere and needs no exception under the onion profile (`profile::other_origin`).
  Pictures from other sites stay what an image element is for.
  `craft-markdown` today makes such an image its alt text, so this needs an image hook upstream (the same shape as craft-latex's
  loader, craft-libs #3340).
- **The checks see what the visitor gets.** Heading order, empty links, contrast and the rest run on the expanded blocks, so a `###`
  straight after the page's `h1` is reported as a skipped level, with the element and line named.
- **The default flavour is CommonMark with GitHub's tables and strikethrough** (`flavour: "gfm"`). It is what GitHub, Forgejo, Hugo,
  Eleventy, Astro and Zola read, it is what `craft-markdown` already does, and it is what most people's notes are already in: the
  one marketable default (AGENTS rule 5).
- **Other flavours are added as `craft-markdown` options, in this order, each a value of `flavour`:**
  1. **Footnotes and metadata** (craft-libs #4328). MultiMarkdown, Pandoc, PHP Markdown Extra and GitHub write footnotes the same
     way (`[^1]`), and MultiMarkdown's metadata block maps to a page's title and description. This is most of what #185 means by
     MultiMarkdown being faster to write, so it comes first.
  2. **CriticMarkup** (`{++added++}`, `{--removed--}`, `{~~old~>new~~}`, `{==marked==}`, `{>>comment<<}`). In WebCraft these are
     review notes: a client's edits written as CriticMarkup arrive as proposals in the Notes area (WC-16c), to accept or dismiss
     one by one, never as marks left in the published page. Export refuses a Markdown element that still holds any.
  3. **The rest of MultiMarkdown 6:** definition lists, table captions, citations, abbreviations, and math written out as MathML.
     MultiMarkdown's transclusion (`{{file}}`) is not supported: it reads other files by name, and an element only holds its own
     text.
- **A flavour is set per element and checked against the export target.** Exporting a site whose Markdown uses footnotes to a
  generator whose Markdown has none writes that element as HTML instead of Markdown, and the export report says so.

### 34.3 Not decided here

- Converting Markdown to ordinary elements and back: waits for inline content (§7).
- MDX, AsciiDoc, Org mode and reStructuredText: not Markdown flavours; each if someone needs it, through craft-libs.
- Which MultiMarkdown constructs after footnotes and metadata are worth building first: from what people ask for once the first
  flavours are out.

### 34.4 Slices

- **#185a, the element:** `Tag::Markdown` in the model (file version 2, which older builds refuse), its HTML on export through
  `craft-markdown`, the `Href` check on links, the site-image rule, and the checks on the expanded blocks. Tested with hostile input
  (deep nesting, huge tables, `javascript:` and protocol-relative links, raw `<script>`), each to a fixed output.
  **Built** (2026-12-16): `Tag::Markdown { flavour }` (`MarkdownFlavour::Gfm`), `markdown_ok` (256 KiB an element, in file, edit
  and export), the content rule (flow content, no elements, never inside a link or button), file version 2, and
  `webcraft-export`'s `markdown` module, which writes the flow as the IR's own elements, so every target writes it. Where it differs
  from the plan above: the checks name the Markdown element, not the line, since the flow keeps no positions; a link with no
  words is dropped by `craft-markdown`, so it never reaches the page to be reported; it rates as a `div` until it has a catalogue
  entry of its own; protocol-relative and other links pass as a link element's do (`runs_code`). The writer needed one thing new:
  `ElementIr::inline`, so a paragraph's text and phrasing elements are written as they are, on one line (one child per line would
  put a space before the comma in `**late**,`, and fold a code block's lines in JSX); a code block's line breaks are `&#10;`. Not
  in the editor yet: the canvas draws the element's source as text, and nothing in the window adds one (#185b).
- **#185b, the editor:** Insert › Markdown text; the source in a text area in Properties with the rendered blocks on the canvas;
  pasting text that reads as Markdown offers "Paste as Markdown" beside plain paste; the MCP tools set and read it.
  **Built** (2026-12-16): Insert › Text › Markdown text (last in `tags::all`, so every other item keeps its command number), with a
  line to type over; a ten-line Markdown field in Properties in place of Text, applied as typed, one stay one undo step; the tag in
  the MCP schema, so the existing element and text tools add and set one. "Paste as Markdown" came later, as #185b3.
- **#185b2, the canvas** (built 2026-12-16): the preview reads the source with the same `craft-markdown` and lays it out as
  blocks inside the element's one box (`webcraft_preview::markdown`): headings at their sizes, list items and quotes indented
  by the list indent, numbered items counted on, code a line per line, a rule, table rows with their cells spaced. Blocks are
  spaced by the element's own gap when it is a column, which is what export writes (`display: flex; gap`) and what spaces the
  exported blocks; a new Markdown element starts as a column with a 12 px gap, and with no gap both are unspaced, as the reset
  leaves them. The element stays one box, so picking, moving and editing are unchanged. The canvas paints the blocks
  with italics, struck words, underlined links, code in a fixed width, a bar beside a quote and a band behind code; its
  screen-reader node reads the words, not the marks. Known gaps: egui has one weight, so bold (and headings, as everywhere
  on the canvas) isn't bolder; runs are measured as plain text, so a line can break a little differently than in a browser;
  a row layout puts the exported blocks side by side, which the canvas doesn't follow (it stacks them).
- **#185b3, paste** (built 2026-12-16): the page's first paste. Ctrl+V while the page or the layer tree has the keyboard and no
  text field does is taken from the frame's input before any widget (`App::take_paste`), so a field's paste stays the field's.
  The text goes where Insert would put a new element, as one undo step: a Markdown element when the same reader finds
  structure or formatting in it (`webcraft_preview::markdown::reads_as_markdown`), else a paragraph with the words as they are;
  the status line says when it read as Markdown and how to keep the marks instead. Edit › Paste as Text and Paste as Markdown
  ask the window for the clipboard (`ViewportCommand::RequestPaste`) and say which. Plain text of several paragraphs is one
  paragraph for now; pasted HTML and pictures aren't read (a picture's paste says the clipboard holds no text).
- **#185c, projects:** the importers read a generator's Markdown pages into pages of Markdown elements with their front matter, and
  export writes them back as `.md` files.
  **Built for Jekyll and Eleventy** (#185c1, 2026-12-17). The two generators render Markdown with their own readers (kramdown,
  markdown-it), which pass raw HTML and every address through and read more than GFM. They also run Liquid or Nunjucks over a
  `.md` file. So a page crosses only when its Markdown is *plain*: `webcraft_export::markdown::plain_for_generators` refuses
  `<`, `{`, `}`, `$$`, `[^`, any `script:` (whitespace and case squeezed out) and any link WebCraft refuses.
  - **Import:** a `.md` or `.markdown` file with front matter is a page; one without (Jekyll copies it as it is; a `README.md`
    is no page) is said before its route and skipped. Its front matter is read as an HTML page's (`title`, `layout`,
    `permalink`; WebCraft's own `render_with_liquid` and `templateEngineOverride` are nothing to keep). Its text, exactly, is
    one Markdown element, carried through the layout chain as a `#markdown` node whose `source` attribute `page::read` takes
    as the element's text without collapsing it. A page that isn't plain, or is over 256 KiB, is skipped with the reason. A
    layout that can't be followed leaves the page as its text alone.
  - **Export:** `PageIr::markdown` is set when the page has no code and its own content is one element, each holding only the
    next (no text, up to 16 deep), ending in a plain Markdown element with no attributes. Jekyll writes `<page>.md` with
    `layout`, `title` and `render_with_liquid: false`; Eleventy with `layout`, `title`, `permalink` and
    `templateEngineOverride: md`. The text is the source and a line break. With wrappers, the page goes in a layout of its
    own (`markdown`, `markdown-2`, … per distinct wrapper, in page order), which is the wrappers written with the content
    tag where the Markdown was, inside the site's layout.
  - **Checked:** a site with a Markdown page in its `main` exports to both, opens, and exports byte for byte the same; raw
    HTML or Liquid in the text keeps the page HTML. A real Eleventy 3 build of the export renders the list, the bold and the
    link inside the `main` with no template code left (`real_check.rs`, opt-in); Jekyll 4.2.2 (its official image, through
    podman) does too, checked with #185c2.
  - **Known gaps:** a Markdown element written as HTML (any other target, or Markdown that isn't plain) reads back as plain
    elements, losing inline formatting, as HTML import always does.

  **Built for Hugo and Zola** (#185c2, 2026-12-17). Goldmark (Hugo) and pulldown-cmark (Zola) read the same plain Markdown.
  - **Hugo:** a page is `content/<page>.md` (or `content/_index.md`) with TOML front matter, `title` and a `layout` when
    there are wrappers; the wrapper layout is `layouts/_default/markdown.html`, `{{ define "main" }}` around the wrappers
    with `{{ .Content }}` where the Markdown was. Goldmark's typographer and linkify are on by default and change the
    words (curly quotes, bare addresses as links), so a site with a Markdown page turns both off in `hugo.toml`. Hugo
    draws a content file with no front matter in its default template, so on import one is a page (unlike Jekyll's and
    Eleventy's). `has_front` takes TOML's `+++` fence as well as YAML's.
  - **Zola** writes a page's content file with front matter only, and the page's own template. A Markdown page's text goes
    after the front matter instead. Its template holds `{{ page.content | safe }}` (`section.content` for the home page),
    written as an HTML island (the one kind Tera writes verbatim) where the Markdown was, inside any wrappers. Zola serves
    `about/`, not `about.html`, and export rewrites the addresses of HTML for that, but can't inside Markdown. So Zola also
    needs every link absolute or a fragment (`plain_for_folders`); a relative one keeps the page HTML. On import, a content
    file's text that passes the same check replaces the template's one `{{ page.content | safe }}` (or `section.content`)
    island with the Markdown element; any other text is said and not kept, and the island stays.
  - **Checked:** the round trip of #185c1 for both, byte for byte; Hugo's fixture `notes.md` (no front matter) and a
    scratch Hugo site's `a.md` and `b.markdown` are pages; a Zola page whose template draws the content reads its text, and
    raw HTML or a relative link is said. Real builds with Hugo 0.170.1 and Zola 0.23.6 render the page in its `main`. Zola adds
    `rel="external"` to a link to another site, and both give headings an `id`; neither changes the words, so they are
    accepted.
- **#185d, upstream:** footnotes, metadata and the image hook in `craft-markdown`, through craft-libs' own process (claim first;
  Nova approves what is posted).
  **Checked 2026-12-17: all three are other contributors' already, so #185d is adopting them as they land, not writing them.**
  craft-libs never takes a competing pull request, and an open one is a live claim.
  - **The image hook is craft-libs #2201** (`import_with` / `parse_with` with a caller's `ImageLoader`, the shape of
    craft-html's), in craft-libs' landing queue. A loaded picture is an `Img` with the loader's bytes and no path, but
    `make_img` keeps the `Arc` it is given. So WebCraft's loader, which reads only the site's `images/`, records each `Arc` it
    hands out against its path, and export finds a picture's path with `Arc::ptr_eq` and writes `<img src="images/…">`. This
    was read in the source, not run. Once it lands: bump the pin, add the loader, and lift the site-image rule's refusal.
  - **Footnotes are craft-libs #9149**, open with CI green. It reads `[^1]` and Pandoc's `^[note]` into `Inline::Note`, and
    reports pictures it drops as `Dropped::Picture`. It and #2201 touch the same reader, so whichever lands second needs a
    small merge upstream. Once it lands: the footnotes flavour (`flavour`'s second value). WebCraft's writer puts the notes at
    the element's end with links back, and the generator Markdown check (#185c) takes `[^` only for the generators whose own
    Markdown reads footnotes (Hugo, Zola, Jekyll's kramdown; Eleventy's markdown-it needs a plugin, so it stays HTML there).
  - **Front matter and metadata are offered in craft-libs #4328** (11-29, no maintainer reply). WebCraft waits; nothing is
    built on our side first.
  - Nothing is posted upstream for #185d (Nova, 2026-12-17). The question of documenting that a loaded picture keeps the
    loader's bytes was set aside.
- **#185e, CriticMarkup as review notes**, then **#185f**, the rest of MultiMarkdown, each upstream first.

## 35. Audio and video from the site's own files (issue #196, designed 2026-12-17 by C, #196a built 2026-12-17)

Issue #196 asks for a media player to drag onto a page: audio, video, or a playlist. This section settles what plays the media, what
the model holds, which formats and checks apply, and the slices, before any code.

### 35.1 What already exists

- **`Tag::Video` is another party's video** (§15.6): a YouTube or similar player by its id, added only by the designer and rated as a
  third-party feature. Nothing plays a file of the site's own.
- **Files:** the Files area (WC-19) and review notes already tell MP4 and WebM by their first bytes, and export knows their types.
  No audio format and no caption format is known anywhere.
- **`serve` holds the exported site in memory and sends whole files only** (`app.rs`, `static_file`). A browser can't seek in a long
  file without `Range` requests, and a site with an hour of video would sit in memory.
- **The project the issue links** is a desktop image viewer. A web page can't run it: in a page, media is the browser's to play.

### 35.2 Decided

- **The browser's own player: `<audio controls>` and `<video controls>`.** No player framework, and none of our own. The built-in player
  works with no script, under `serve`'s page policy and the onion profile, with the keyboard and screen-reader support of each platform.
  WebCraft's own code stays Rust; what runs in the page is HTML. A player with its own look is out of scope here; if it is ever wanted, it
  comes as a rated catalogue part (§15) with a script file of the site's own, as §29 allows.
- **One element, `Tag::Media`:**
  - `kind`: `audio` or `video`;
  - `sources`: one or more paths in the site's folder, in the order the browser should try them;
  - `poster`: a picture from the site's folder (video only);
  - `tracks`: WebVTT files, each with its kind (`captions`, `subtitles`, `descriptions` or `chapters`), language, label and whether it is
    the default (at most one default of each kind). A video's only: browsers show no track of audio, which has its transcript instead;
  - `transcript`: a page of the site (`Href::Page`) or a file in its folder;
  - `loops`;
  - `speech`: whether it holds speech, `true` unless the designer says otherwise.

  The element's text is its title. It holds no children, stands where a `div` may, and never stands inside a link. A new tag means file
  version 2, as `Tag::Markdown` did.
- **What export writes**, for every target:

  ```html
  <figure>
    <video controls preload="metadata" playsinline aria-label="Title">
      <source src="…" type="…">
      <track kind="captions" srclang="…" label="…" src="….vtt">
    </video>
    <figcaption>Title · <a href="…">Transcript</a></figcaption>
  </figure>
  ```

  The title is visible as well as spoken. A link to the file itself follows the sources inside the element, for a browser that plays none.
  The figure takes the element's own styles; nothing is added to them.
- **Only the site's own files.** A source at another address is not a `Media`: it stays another party's video (§15.6) or an island,
  so a page with `Media` brings no other origin into it and keeps its first-party rating.
- **Never autoplay**, muted or not, and the controls are always there. A looping element can therefore always be paused (WCAG 2.2.2),
  and sound never starts on its own (WCAG 1.4.2).
- **Formats, told by their first bytes; the name must agree.**
  - **Video:** MP4 and WebM.
  - **Audio:** MP3, M4A (AAC), Ogg (Opus or Vorbis), WebM audio, FLAC and WAV.
  - **One marketable default:** the check notes when no source is MP4 for a video, or MP3 or M4A for audio, since those play in every
    current browser. Every other format can be added beside it.
  - **WebCraft doesn't convert media** (§35.3).
- **Captions are WebVTT in the page**, the one format browsers read: UTF-8, starting with `WEBVTT`, at most 1 MiB. SRT is accepted at
  the edge and converted to WebVTT when it is added (supporting another standard, D-50).
- **The checks**, for WCAG 2.2 AA:
  - **A video with speech needs a captions track (1.2.2).**
  - **Audio with speech needs a transcript (1.2.1).**
  - **A video with speech needs a descriptions track or a transcript (1.2.3, 1.2.5).**

  Each is a warning, not a refusal, because the designer may be adding it next. **A source, poster or track missing from the folder is
  an error, as a missing picture is. So is a poster on audio.**
- **`serve` sends media from disk, with `Range`.** Any file over 8 MiB, and every audio and video file, is read from the exported folder
  when asked for, not held in memory:
  - one byte range (RFC 9110 §14) gives `206`, and a range outside the file gives `416`;
  - every such file answers with `Accept-Ranges: bytes`;
  - a request for several ranges gets the whole file.

  The file is opened without following a link, as the parcel's files are.

  As built (#196b): the folder is looked at once, at start, and each such file is opened again for every request by
  `webcraft_export::open_plain`, the one safe opener that `read_plain` also uses. No part of the path may be a link, the file itself is
  opened with `O_NOFOLLOW`, and what was opened must be a plain file. A file that is gone or became a link answers `404`. The bytes are
  read on a blocking thread 64 KiB at a time, with at most four pieces waiting, so a slow reader holds little. A request with `If-Range`
  gets the whole file, since this server keeps no validator to judge it by. One file sent from disk may be up to 64 GiB; files left on
  disk don't count against the 100 MB a site may hold in memory. Publishing's limits are unchanged.
- **In the editor:**
  - Insert › Media › Audio and Video. Properties gives the files, chosen from the Files area: sources, poster and tracks. It also gives
    the title, transcript, loop, and "this has no speech", with a sentence saying what that changes.
  - On the canvas a video draws its poster, or a dark frame with a play sign and the title; audio draws a slim bar with its title. The
    editor doesn't play media: the browser preview does.
  - The Files area takes the audio formats above, plus WebVTT and SRT files.
- **A playlist is a list of `Media` elements**, an ordered list of figures, so each has its own title, captions and transcript. Playing
  the next one by itself needs a script, so it isn't offered by default (as in the third bullet).

### 35.3 Not decided here

- **Converting media** (a smaller encode, a second format, a poster from a frame). Bundling a converter is heavy; calling one the
  person already has (FFmpeg) is likelier. It waits for a slice of its own.
- **Live streams and adaptive streaming** (HLS, DASH). Both need a script in the page; out of scope until a rated part asks for them.
- **A podcast feed** (RSS with enclosures) from a page of audio. It is a standard worth supporting, in its own design: now §37.5,
  built in #203h.
- **Playing media inside the editor.** egui has no media pipeline, and bringing one in for this alone would be heavy.

### 35.4 Slices

- **#196a, the element (built 2026-12-17):**
  - `Tag::Media` in the model, with `media_ok` (`crates/model/src/media.rs`), run where `video_ok` is: on open and save, after every
    command, before export;
  - plain HTML in every export target (`crates/export/src/media.rs`); React writes `srcLang` and `playsInline`;
  - the checks as one `Problem::Media` with a `MediaFault`. The first four lower a rating as a missing alt text does; "plays nowhere by
    default" is advice. The accessibility standard (AX-NN) has no media rule yet, so the sentences name WCAG's criteria; adding them to
    the standard is a follow-up;
  - every file it names (sources, poster, tracks, a transcript file) is one the site carries, checked and published as pictures are;
    the shared table of media types gains M4A, M4V, FLAC, Opus and OGA;
  - file version 2; rated as the `figure` entry until media has a catalogue entry and a rating record of its own;
  - tests: `crates/export/tests/audio_video.rs`.
- **#196b, `serve` (built 2026-12-17):** media from disk with `Range`, `206` and `416`, tested with seeking requests and a link put in the
  folder before and after start (`crates/serve/tests/media_ranges.rs`).
- **#196c, the editor**, in two parts:
  - **#196c1 (built 2026-12-17):**
    - Insert › Media › Audio and Video file, each starting with a title to type over and a file in `media/` that the checks report
      missing until it is there. The model refuses media with no file, so Insert can't wait on a picker as an image does.
    - Properties (`crates/ui/src/properties/media_fields.rs`): title, the files one to a line, poster, tracks (kind, language, label,
      file, on at the start, remove, and "Add a captions track" beside the first file), transcript (`/slug` is a page), loop, and
      "This has no speech" with a sentence saying what it changes. Paths apply when the field is left; a refused one is said on the
      status line.
    - The canvas draws a dark frame with a play sign, or a slim bar for audio, with the title under it, at the browser's own size
      (300 × 150 for a video, a 54-pixel bar for audio). It doesn't draw the poster itself, as it draws no picture. Its node is a
      video or audio named by its title.
    - `media` in the MCP and JSON schemas, so tools can write one.
    - Tests: `crates/ui/tests/media.rs`.
  - **#196c2 (built 2026-12-17):** Properties' "Add a file…", "Choose a poster…" and "Add a track from a file…" ask the person in
    their own picker, filtered to what the field takes, and copy the file into `media/` under a name nothing has (`-2`, `-3`…). What a
    file is comes from its first bytes (`webcraft_model::sniff_media`), not its name; a poster must be a picture. A track must be
    WebVTT, or SRT, which `webcraft_model::srt_to_vtt` converts cue for cue and saves as `.vtt`; text that is neither is refused, so
    nothing half-converted is saved. Audio and video are copied a part at a time into a file created exclusively, and removed again
    if the copy fails. The change is judged on a copy of the document before anything is copied. The Files area lists `media/` beside
    `images/`, so those files can be put on a host one at a time like pictures. Only the person chooses a file; no agent tool does.
    Tests: `crates/ui/tests/media.rs`, the desktop's `a_media_file_is_copied_into_media_by_what_it_is_never_over_another`, and
    `crates/model/src/media_files.rs`.
- **#196d, opening projects (built 2026-12-18):** `<audio>` and `<video>` whose sources are the site's own files are read into
  `Media`, with their `<source>` and `<track>` elements, bare or inside the `figure` export writes (its caption read back as the title
  and the transcript link). A leading `/` or `./` is the site's folder. The title comes from the caption, else `aria-label`, else
  `title`. A track with no label is named by its language. `autoplay` is dropped, and that is said; `controls`, `preload`,
  `playsinline` and `muted` need no word; any other attribute is reported. Whatever `media_error` would refuse (another site's
  file, a format the kind doesn't play, a poster on audio, a track that isn't `.vtt`, fallback holding elements) is not read as
  media and stays what it was before. "This has no speech" isn't in the HTML, so an exported site opens with speech assumed; the
  site file keeps it. Tests: `crates/import/tests/media.rs`, `crates/import/src/media.rs`.
- **#196e, playlists (built 2026-12-23):** the catalogue widget `audio-playlist` (Insert › Parts › Widget…): a numbered list of three
  audio players, titled and marked as having no speech (music), to be given the site's files. It is rated **AS54** by the real run,
  which found three things, all fixed in this slice:
  - **The page scrolled sideways at 320 px** (WCAG 1.4.10): a browser draws its player 300 px wide whatever the room. A site with
    audio or a video now writes `MEDIA_RULES` (`crates/export/src/media.rs`): `:where(audio, video) { max-width: 100% }`, and a
    video keeps its shape. Only such a site writes them, so no other entry's fixture changes; the importer knows them as WebCraft's.
  - **The Tab walk called a player a trap:** a browser's player keeps focus on the element while Tab moves through its own buttons.
    The driver now lets an `audio` or `video` hold focus for up to eight presses before a repeat counts as a trap.
  - **A player's file must exist,** or the browser shows an error and drops it from the Tab order. The run serves half a second of
    silence (`crates/rate/src/silence.mp3`, made with FFmpeg's `anullsrc`, nobody's work) for every MP3 a fixture names, beside the
    poster it already serves. And `<audio controls>` / `<video controls>` count as working with scripts off, as §35.2 chose them to.

  Tests: `crates/rate/tests/media_page.rs` (in a real browser; skipped with none), `crates/catalogue/tests/rating.rs`.
- **#196f, audio and video rated as themselves (built 2026-12-23):** a `Media` element was rated as the `figure` entry
  (`element_id`), a stopgap from #196a. It now has the element entries `audio` and `video-file`, each rated **AS54** by the real run:
  a titled player with speech and what WCAG asks for it (audio a transcript file; video a captions track and a transcript file).
  The run serves a file of each kind a fixture's media names: the MP3 of silence, a half-second blank MP4
  (`crates/rate/src/blank.mp4`, 64 × 36, made with FFmpeg's `color` and `anullsrc`: nobody's work), one cue of WebVTT, and a line
  of transcript text. Tests: `crates/rate/tests/media_page.rs`.

## 36. A menu for narrow screens, carousels and an events calendar (issue #206, designed 2026-12-23 by C, #206c to #206e built 2026-12-23)

Issue #206 asks for three page parts: a navigation bar that works on a phone, a carousel, and a calendar of events. This section settles
what each one is in the model, what export writes, and the slices, before any code. The repositories the issue links are not used: two
have no licence, and the calendar's has no standard licence and is written for one game. Nothing is taken from them but the ideas.

### 36.1 What already exists

- **The Navigation bar widget** (`catalogue/navigation-bar`, rated AS54) is a `nav` holding one list of links. On a narrow screen the
  links wrap onto several lines; nothing folds them away.
- **Breakpoints** (§4) are `@media (min-width: …)` rules, smallest first. An element may change its layout at each one.
- **Scripts of the site's own.** Export writes a small script file only when a site needs it, as for the light and dark switch and a
  poster-first video (`crates/export/src/video.rs`), and `serve`'s page policy runs it (`script-src 'self'`). The onion profile writes
  none.
- **Pages that show data** (§24): `Repeat` draws a collection's rows and item pages show one row, both filled by `serve`. Rows can be
  filtered, ordered and limited, but not grouped, and a date is shown only as its value.
- **craft-libs has `craft-ical`** (RFC 5545: content lines, dates, time zones and common recurrence rules).

### 36.2 Decided: the menu for narrow screens

- **A field on `nav`: `menuBelow`**, the id of one of the site's breakpoints. Below that width, the nav's links fold behind a button;
  from it up, they show as they do now. With no value (every site today), nothing changes. A second field, `menuLabel`, is the
  button's text: "Menu" unless the designer types something else.
- **What export writes**, for every target:

  ```html
  <nav aria-label="Main navigation">
    <details class="wc-menu">
      <summary>Menu</summary>
      <ul>…</ul>
    </details>
  </nav>
  ```

  `details` and `summary` are the browser's own disclosure. They work with no script, under the onion profile, and screen readers
  announce the summary as a button that is expanded or collapsed. From the breakpoint up, inside `@supports
  selector(::details-content)`, the summary is hidden and the content is always shown. A browser that lacks `::details-content` keeps
  the Menu button at every width, so the links are always one press away and never lost.
- **Why not the popover attribute:** it also works without script, but it puts the list in the top layer and closes it on any click
  outside, which a page's navigation doesn't need. One way: `details`.
- **The model refuses** a `menuBelow` that names no breakpoint of the site, a nav whose children are not exactly one list, and an empty
  label.
- **The widget.** The Navigation bar's fragment gains a breakpoint and the narrow form, and is rated again. Its script adds `width
  320`, Tab to "Menu", and Enter, then expects the first link. If the rate driver can't express a step, that step is added to the
  driver in the same slice.
- **In the editor:** Properties for a nav gives "Fold the links behind a button below" with the site's breakpoints and "None". The
  canvas draws the Menu button when the preview is narrower than the breakpoint.
- **Opening projects:** a `details.wc-menu` in a `nav`, as export writes it, is read back into the two fields. Any other `details`
  stays what it is.

### 36.3 Decided: carousels

- **A new element, `Tag::Carousel`.** Its children are the slides, at least 2 (no upper limit since §38), each any element that a `div` may hold. Its text
  is its label ("Projects", "This week's photos"), which is required. A new tag means file version 2, as `Tag::Media` did.
- **It follows the WAI-ARIA carousel pattern** (APG), in its simplest form, and **never moves on its own**. There is no autoplay field,
  so a rotation control is never needed (WCAG 2.2.2).
- **What export writes**, for every target:

  ```html
  <section class="wc-carousel" aria-roledescription="carousel" aria-label="Projects">
    <div class="wc-slides" role="group" tabindex="0" aria-label="Projects, slides" aria-live="polite">
      <div role="group" aria-roledescription="slide" aria-label="1 of 3">…</div>
      …
    </div>
  </section>
  ```

  The strip of slides scrolls sideways with the browser's own scroll snapping (`scroll-snap-type: x mandatory`), one slide to a view.
  The strip can take focus, so arrow keys scroll it with scripts off (WCAG 2.1.1). Smooth scrolling happens only without
  `prefers-reduced-motion`.
- **A small script of the site's own, `carousel.js`,** is written only for a site with a carousel, as the video script is. It adds
  "Previous slide" and "Next slide" buttons before the strip, which move one slide and are disabled at either end. The strip is
  written `aria-live="polite"`, so the slide a button brings into view is read. With scripts off, or under the onion profile, there are no
  buttons, and every slide is still reached by scrolling and by Tab.
- **Why not Embla.** It is MIT and well made, but it would put a library on every page with a carousel, for two buttons. Why not
  CSS's `::scroll-button()` and `::scroll-marker`: they need no script, but not every current browser has them yet (§36.5).
- **Checks:** a slide with nothing in it is a warning. A carousel inside a carousel, or inside a link, is refused.
- **The entry:** `carousel` in the catalogue, three slides each holding a picture with its caption, rated in the real run. It is an
  element entry, as `audio` is, so a page holding a carousel is rated by it.
- **In the editor:** Insert › Media › Carousel gives it, with its label and three slides to fill. The canvas draws the first slide with "1 of 3" and both buttons, and the
  layers list shows every slide. Properties gives the label.

### 36.4 Decided: an events calendar

- **Built on §24.** Events are the rows of any collection with a `Date` or `DateTime` field, shown to the page's visitors as §24
  allows. `serve` fills the page; the static exports report it as they report every data page.
- **The list comes first.** `Repeat` gains `group: { field, by: month }`. The rows are grouped by the month of a date field, in date
  order, and each group gets a heading with the month and year ("December 2026"). A visitor reading the page in order, or with a
  screen reader, gets the events by month with no table to work through.
- **The month grid is a real table.** A new element, `Tag::MonthGrid { collection, field }`, inside a data page:
  - a `table` whose `caption` is the month;
  - seven column headers with the weekdays' short names, and the full name in `abbr`;
  - one row a week;
  - each cell holds its day number and a link to each event's item page.

  "Previous month" and "Next month" are links (`?month=2026-11`), so the grid needs no script. Every event on a day is
  shown and linked (no cap: see #206f1 in §36.6).
- **Dates in the site's language and time zone.** `Site.timeZone` is new: an IANA name, `UTC` unless set. A `DateTime` is shown in
  it, and a `Date` has no zone. Month and weekday names, and the first day of the week, come from the site's language, through what
  craft-libs already offers for locale data; the slice finds it (one way, house rule 16). A language it doesn't know falls back to
  English, and that is a warning.
- **A calendar file to subscribe to,** supporting a standard beside the page (D-50): `serve` answers `/<slug>.ics` for a calendar
  page, written with `craft-ical`, under the page's own access. The page links to it.
- **The widget:** `events-calendar` in the catalogue: a heading, the month grid, then the list by month, over a sample `events`
  collection (title, start, end, place, a few lines). It is rated in the real run, with `serve` filling it.

### 36.5 Not decided here

- **CSS-only carousel buttons** (`::scroll-button()`, `::scroll-marker`). When every current browser has them, they replace
  `carousel.js`; that goes on the dated watch list.
- **Recurring events.** `craft-ical` reads and writes the common recurrence rules, but a collection field for them needs its own
  design.
- **Reading another calendar's `.ics` into a collection.** This would be an import, with its own limits.
- **Menus inside menus** (a submenu in the nav). The narrow form holds one list.

### 36.6 Slices

- **#206a, the narrow menu:** `menuBelow` and `menuLabel` on `nav` in the model and its checks; export to every target; reading it
  back; the Navigation bar widget's new fragment, script and rating; tests in `crates/export/tests` and `crates/import/tests`.
- **#206b, the narrow menu in the editor:** the Properties field and the canvas below the breakpoint, with a kittest that sets the
  field by keyboard. A good first slice.
- **#206c, the carousel element (built 2026-12-23):**
  - `Tag::Carousel` in the model, with `carousel_ok` (`crates/model/src/carousel.rs`), run where `media_ok` is. A label of up to 200
    characters, and at least 2 slides (the ceiling of 30 was lifted, §38). The content model refuses one in a link, a button or another carousel. File version 2.
  - Export (`crates/export/src/carousel.rs`) writes the markup of §36.3. The hooks the rules and the script use are data attributes
    (`data-carousel`, `data-slides`, `data-slide`) rather than classes, as `video.js`'s are, so a designer's own classes stay
    theirs. `CAROUSEL_RULES` is written only for a site with a carousel. `carousel.js` is written only when the site may also run
    script, so never under the onion profile.
  - At either end, a button says it is unavailable with `aria-disabled` rather than `disabled`, so focus stays on it.
  - Driven in headless Chromium: the buttons move one slide each way, also in a right-to-left page, and arrow keys scroll the
    focused strip. Nothing scrolls sideways at 320 px. Moves are instant with reduced motion asked for, and there are no buttons
    with scripts off.
  - A slide with nothing in it is a Problem (`EmptySlide`), as advice. `carousel` is in the MCP and JSON schemas.
  - Until #206d gave it an entry rated in a real browser, a carousel was unrated (`element_id` gave none), so a page holding one was
    never rated better than it was measured.
  - Tests: `crates/export/tests/carousel.rs`.
- **#206d, the carousel entry (built 2026-12-23):**
  - `carousel` in the catalogue, an element entry: `element_id` gives it for `Tag::Carousel`. The real run rates it AS53-J.
  - The first run gave AS23-J and found three things, fixed here:
    - the strip had a name and no role, so it is now `role="group"`;
    - the buttons were 21 px high beside each other, so they are now at least 24 px;
    - the driver took the focusable strip for a control that needs script. A box that scrolls and takes focus now counts as
      working without script, since the arrow keys scroll it, and what it holds is not read as its label.
  - The live-region check knows the carousel pattern: each carousel's slides must be a polite live region, read from the exported
    page, where `aria-live="polite"` is now written rather than added by the script.
  - The security digit is 3: under `script-src 'none'` the browser blocks `carousel.js`, which the check counts as a failure, as it
    does `video.js`'s. Whether a site script that only adds to a page that works without it may still reach S4 is a question for
    the rating rules, not this slice.
  - In the editor: Insert › Media › Carousel places one labelled "Slides" with three slides. Properties gives Label in place of
    Text, with a line saying the page doesn't show it. The canvas draws the bar of buttons and "1 of 3" where the label would be,
    and the first slide only; the layers list has every slide. Tests: `crates/ui/tests/carousel.rs`, and
    `crates/preview/tests/layout.rs`.
- **#206e, months (built 2026-12-23):**
  - The model: `group: { field, by: month, level }` on a repeat, and `timeZone` on the site. `data_pages_ok` refuses a group by
    anything but a required `Date` or `DateTime` field of the collection (a row without one would belong to no month), an `order` by
    any other field, and a heading level outside 2 to 6. `time_zone_ok` judges the name's shape only; whether the zone exists is
    asked of the database when `serve` starts, which refuses a name it doesn't have. Both are left out of the file when unset; a site
    with a repeat is already version 2.
  - The zone database is chrono-tz, the IANA database for chrono, which the house rules send all time through. craft-libs has none
    (`craft-ical` leaves a TZID's meaning to the caller), and jiff, in the lockfile through rusty-s3, is kept to that crate's signing.
    It is a dependency of `serve` only, so the editor and the web build don't carry it.
  - The month names come from craft-i18n's CLDR dates: `DateFormat::year_month` gives "December 2026", "décembre 2026",
    "2026年12月". craft-i18n has no way to ask whether a language has data of its own, so `serve` asks whether January's name is
    CLDR's root `M01`, and if it is writes English and says so once at start. A real question for craft-i18n is the fix; it goes to
    craft-libs as a proposal, which needs a yes before it is posted.
  - `serve` reads a grouped repeat's rows in the grouped field's order, earliest first, or latest first when `order` names the field
    with `desc`. Each row's month is found from its stored value: a `DateTime` in the site's zone, a `Date` as it is. A heading is
    written wherever the month changes from the row before. The headings are a list beside the rows (`Rows::heads`) that the export's
    one writer puts in, text-escaped, as `<h2>` to `<h6>`; nothing else in the writer changed. After a More link, the month the page
    left off in gets its heading again.
  - Found while building it: a `DateTime` is stored as it was given, with any offset, and rows are ordered by the stored text, so two
    times with different offsets can come out of order. A grouped repeat never puts a row under the wrong month (a month out of order
    gets its heading again), but the order itself is only right when every time has the same offset. Storing every `DateTime` in UTC
    is the fix. It changes what is stored, so it is its own slice, reviewed as a migration.
  - Holes still show a `DateTime` as it is stored. Showing it in the site's zone and language, as §36.4 says, needs a date style for
    a hole; it comes with the month grid (#206f), which needs the same.
  - The editor has no field yet for a repeat's group or the site's time zone; agents set them through the file and the MCP schema.
  - Tests: `crates/serve/src/months.rs`, `crates/serve/tests/data_pages.rs` (New York and UTC, French, the English fallback, a zone
    the database lacks, More), `crates/model/tests/data_pages.rs`.
- **#206f, the month grid:** split in two.
  - **#206f1, the element (built 2026-12-23):**
    - `Tag::MonthGrid { collection, field, title }`. §36.4 named two fields; `title`, the field each link is named by (or `id`), is
      added, since a link needs words.
    - `data_pages_ok` refuses:
      - a field that isn't a required `Date` or `DateTime`;
      - a title that isn't a field, or is sealed;
      - a collection no item page shows, since each link leads to one;
      - a grid inside a repeat;
      - a second grid on one page, since `?month=` names one month.
    - It is flow content that holds nothing and has no text, never inside a link or button. It makes a page one that shows data,
      gated like a repeat (`shown_to`, and again at run time).
    - `serve` shows the month asked for (`?month=2026-11`, year 1 to 9999), or the current month in the site's time zone. Anything
      else asked for is the current month, as a bad cursor is ignored.
    - Rows are read with a new `between` on the store's query: stored text from the month's first day to the next month's first, with
      two days either side for a `DateTime`, since its offset can move its day. Each row is then put on its day in the site's zone, and
      one outside the month is dropped. Every row of the month is read, in batches of 500 that go on from
      the last row read (at first it read 500 and logged the rest; Nova's rule of 2026-12-23, hardware as the only limit, removed that).
    - The weekdays and the first day of the week come from craft-i18n (Sunday first in the United States, Monday in France), each
      head as `<abbr title="Sunday">Sun</abbr>`. Today's cell has `aria-current="date"`.
    - A day shows every event on it, each a link. At first it showed three and then "N more"; Nova asked (2026-12-23) that the only
      limits be what the hardware can hold, so the cap is gone (#206f2). A designer's own limit may come as an option, never a default.
    - "Previous month" and "Next month" are English, as the repeat's "More" is. Words in the site's language for what `serve`
      writes are their own slice.
    - `fill::grid_lines` writes the table, every text escaped. A link is written only to a path on the site, else the event is its
      name alone. A static export writes the empty box.
    - Unrated: `element_id` gives none, so a page holding a grid rates as unrated until #206f2.
    - Tests: `crates/serve/tests/data_pages.rs` (New York, today, three and more, other months, bad `?month=`, the item page),
      `crates/serve/src/months.rs` (weekdays by language, today by zone), `crates/export/src/fill.rs` (escaping, links),
      `crates/model/tests/data_pages.rs`.
  - **#206f2, the entry (built 2026-12-23):**
    - `events-calendar` in the catalogue: a section with its heading, the month grid, and the same events listed by month. It is
      an element entry, as `carousel` is, so `element_id` gives it for a month grid. The editor can't place pages that show data
      yet (WC-28c), so it isn't on the Insert menu. Since WC-28c, Insert… offers a month of any collection with a day in each row (§24.4).
    - **Rating a page `serve` fills.** A fixture whose page shows data gets a sample `events` collection and its item page.
      Its pages are written by the export's writer for filled pages, from the tree `serve` builds, with five fixed events,
      UTC, and no day marked today, so the hash holds. That is the same writer, escaping and month layout as `serve`
      (`fill::lay_out_month` is shared now). Only reading rows from the database is left out (`crates/rate/src/data.rs`).
      For a filled fixture, WebCraft's check no longer counts "a static export can't fill this page".
    - The real run rates it **AS54**. The first run gave AS04 and found two things the checks didn't know:
      - the heading check skipped the month headings a grouped repeat writes, so it now counts them at the group's level, before
        the repeat's rows;
      - the "static export" problem, as above.
    - The second run gave AS34. At 320 px the seven columns were 356 px wide, and a focused link was covered. `MONTH_GRID_RULES`
      (written only for a site with a grid, on its `data-month-grid` hook) now makes seven equal columns that fit, with long names
      wrapping inside their day. Both failures went.
- **#206g, the calendar file:** `/<slug>.ics` through `craft-ical`, tested against a calendar program's reading of it.

## 38. Limits are the machine's and the operator's (Nova, 2026-12-23)

Nova's rule: "We should always seek in all pursuits for the only limits to be hardware capacity", and "Abuse limits are by operator".
`docs/webcraft-caps-2026-12-23.md` in DevOps sorts every fixed limit found in the code into four groups: taste, what a designer
builds, outside standards, and abuse guards.

- **Decided:**
  - A limit chosen for taste or convenience is lifted.
  - Where a limit is a design choice, the designer may set one, and none is the default.
  - A limit against abuse belongs to whoever runs the server. It becomes a setting of theirs, with today's value as the default,
    and with none at all where the machine already bounds the work.
  - A limit a standard or format sets stays.
- **Lifted in the first slice (A1):**
  - A repeat's `limit` is optional (`Option<u32>`): left out, every row is drawn, and set, it is at least 1. It was 1 to 100, and
    required.
  - A page may have any number of repeats; it was 16.
  - A carousel may have any number of slides from 2; it was 30. Two stays, because one slide is a box, not a carousel.
  - The canary may be called stale after any number of days from 1; it was 365.
  - The month grid shows every event on a day, and reads every row of its month in batches of 500.
- **The operator's setting:** `pages.rows` in `limits.toml` (below) limits the rows one repeat or month grid reads for a request.
  The first slice had it as `--max-rows N`; the settings slice folded it into the file, so there is one way to set a limit.
  - Past it, a repeat's other rows are a "More" link away, and a month grid logs that it stopped.
  - Left out, there is no limit: a page with an unlimited repeat over a large collection reads all of it on every request. That
    is the site's and the operator's choice. A filled page is still cut short at 1 MiB of output, with a "More" link, which is the
    abuse guard that remains.
- **Lifted in the second slice (A2):**
  - Lists that stopped at a count now list everything: problems in the Publish dialog (5), what the handover dialog lists (12),
    the handover guide's items per page (40), and collections named in the project import report (8).
  - The agent tools `outline` (5000 elements), `pages` (2000), `find` (100 matches) and `review_notes` (500 notes, 2000
    characters each) now give everything.
  - Text that was shortened for taste is kept whole: import report excerpts (30, 40 and 80 characters), catalogue names (30),
    addresses in profile findings (80), names in the guide (80), and an offline key's name (100).
  - Some names are now cut only where a standard requires it:
    - a site's default slug at 63 characters, one DNS label;
    - picture and media file names at 200 characters, leaving room in a file name's 255 bytes;
    - an alert's subject at 989 characters, a mail line less "Subject: ".
  - **Not lifted:**
    - **Reclassified as abuse guards:** the import report's 10,000 items, which a hostile page could fill; the pages of history
      read from Netlify (5) and n3xu5 (50 and 100), against a host that lists forever; and `MAX_COMMANDS` (500 commands per
      agent call), which bounds one request. Each becomes an operator setting.
    - **Kept as it is:** `MAX_QUOTED` (240 characters of outside text in an error), which also limits leaking.
- **The server's settings (D1):** `limits.toml` in the `--data` folder holds every limit against abuse that the server keeps.
  - Each line is `key = whole number`. A key left out keeps today's value, and 0 means no limit, so only the machine bounds that
    work. An unknown key, a key given twice or a value that isn't a whole number stops the start, with the line's number.
  - `webcraft-cli serve --print-limits` prints the file with every key explained: today's values, or what the folder's file sets.
  - The keys: `posts.burst`, `posts.per_hour`, `posts.peers_remembered`; `requests.at_once`, `requests.body_bytes`,
    `requests.fields`, `requests.seconds`; `pictures.bytes`, `pictures.pixels`, `pictures.seconds`, `pictures.arriving`,
    `pictures.opening`, `pictures.kept_bytes` (§47.2); `onion.waiting`; `sign_in.form_bytes`, `sign_in.param_chars`,
    `sign_in.failures_remembered`; `pages.bytes`, `pages.rows`; `flows.steps`, `flows.each`, `flows.depth`, `flows.seals`,
    `flows.seconds`; `outbox.messages`; `messages.waiting`, `messages.wait_seconds`; `outside.answer_bytes`.
  - The post limit is per hour, a whole number, where the code had a fraction per second: 3600 an hour is the old one a second.
    Either `posts.burst` or `posts.per_hour` at 0 turns the post limit off.
  - A message's data between services may be twice `requests.body_bytes`, as before, since sealing makes it larger.
  - `alerts.toml` takes `per_hour` (alerts a channel sends in an hour; 10 by default, 0 for no limit).
  - **Kept fixed:** the limits that are a standard's or that keep a promise, not a guard against load. These are the PROXY
    line's 107 bytes, the time skew a signed event may have, the sign-in wait's doubling, a key's least length, and the
    passphrase's least 12 characters. The rest of these are in the caps list kept with the DevOps notes.
  - Every change to these limits changes how much work one visitor can cause, so a server's `limits.toml` is reviewed on
    deploy day like code.
- **The app's settings (D2a):** `[limits]` in WebCraft's `config.toml` holds the limits the desktop app, the web build and
  `webcraft-cli` keep against hostile files and hosts. The person running WebCraft is the operator here.
  - The section has tables, `[limits.files]` and `[limits.agents]` so far, of whole numbers. 0 is no limit, and a key left out
    keeps today's value. A section that can't be understood keeps every one of today's values, because the defaults are the
    guards.
  - Each program reads the section once at start and installs it (`webcraft_model::limits::install`). The code that keeps a
    limit asks `webcraft_model::limits::current()`. This is one value per process, where `serve` passes its own per server,
    because one process reads one settings file and `serve` may run several sites with different operators.
  - `[limits.files]`: `site_bytes` (also every file `webcraft-cli` reads whole), `images`, `image_depth`, `manifest_bytes`,
    `hashed_bytes`, `catalog_bytes`.
  - `[limits.agents]`: `line_bytes`, `path_steps`, `text_chars`, `query_chars`, `walk`, and `elements`. The caps list called
    the last one `answer_chars`, but it counts the elements of a page listed at once, not characters.
- **Import (D2b):** `[limits.import]` holds `folder_pages`, `folder_bytes`, `project_files`, `project_file_bytes`,
  `project_entries`, `jsx_bytes`, `work`, `css_work`, `css_classes`, `tailwind_classes` and `font_faces`.
  - `jsx_bytes` set to 0 reads a file of any size as code. Its parsing thread is still given stack for the deepest nesting that
    size can have, and when the machine has no room for that thread the file is skipped with a sentence. That is the hardware
    bound.
  - Kept fixed: how deep brackets (256), open elements (1024) and components or layouts (16) nest. Each level costs stack, and
    past the stack the program stops rather than slows. These limits are the machine's already.
  - The cascade's work and classes became fields of `webcraft-htmlread`'s `CssLimits` (`classes`, `cascade_work`),
    so that crate still depends on nothing of ours. The import fills them from `[limits]`.
  - The skip reasons no longer name a number ("more pages than the limit"), since the number is the person's.
- **Publishing, checking and notes (D2c):**
  - `[limits.publish]`: `file_bytes`, `answer_bytes`, `listing_bytes`, `listing_pages`, `listing_depth`, `netlify_pages`,
    `version_pages`, `note_pages`, `index_entries`, `index_bytes`, `inlined_bytes` and `sign_in_answer_bytes`.
  - A host's own limits stay fixed, because they are the host's: Cloudflare's and n3xu5's largest file, and the WebDAV answer
    size that craft-dav sets.
  - `[limits.check]`: `pages`, `refs_per_page`, `robots_bytes`, and `outbox`, the outbox size a served site's status is judged
    against.
  - `[limits.notes]`: `file_bytes` and `open_bytes`.
  - Every value is a TOML integer, so the app can write the whole section back. A default can't be a marker such as
    `u64::MAX`: the history pages are three keys, one per host.
- **Not moved, and why:** the offline sidecar (`webcraft-offline`) and parcels keep their limits fixed for now.
  - The sidecar reads no settings file, since it keeps nothing.
  - A parcel is read on both sides. A limit set on the online side alone would let it make parcels the sidecar refuses.
  - A way to set them that fits the sidecar is still to be decided. Carrying them in the parcel would let the side we trust
    less loosen the side we trust more, so it isn't that.
  - The model's address lengths, the review draft's fields and the key file size stay fixed as format guards. The
    passphrase's least 12 characters stays fixed as a security floor.

## 37. Math, LaTeX pages and XML languages (issue #203, designed 2026-12-23 by C, not built)

Issue #203 asks for LaTeX and for XML languages. LaTeX is two things: math on a page, and whole documents opened as pages. XML has
hundreds of languages; this section takes the ones that do something for a website, one at a time.

### 37.1 What already exists

- **craft-math** reads LaTeX math into one tree. `parse_latex_checked` names anything the tree can't carry. It writes presentation
  MathML (`mathml::to_mathml`) and the linear format (UnicodeMath, `math::to_linear`). Every reader is bounded and never panics.
- **craft-latex** reads the everyday subset of LaTeX (`import`): the title, sections, paragraphs, lists, quotes, `tabular`, inline and
  display math, links and text formatting. It reads them into a craft-wordmodel `Document`. It is not a TeX engine: macros aren't
  expanded, and unknown commands are dropped with their text kept.
- **craft-markdown has no math syntax.** §34 planned MultiMarkdown's math, written as MathML, as its third step.
- **craft-xml** reads and writes bounded, hostile-safe XML. WebCraft already depends on it.
- **The `math` generic font family** is already allowed (§13).
- **`webcraft-cli check` reads a site's sitemap** (`crates/check`) but nothing writes one. **The site's host holds its public
  address** (WC-22b2, `HostRef::public_address`: typed under Host details, or worked out for GitHub and Codeberg Pages), but a mirror
  has none, and nothing writes the absolute addresses that a sitemap and a feed need.

### 37.2 Decided: math

- **A new element, `Tag::Math { display }`.** Its text is the LaTeX source, kept as written, as Markdown keeps its source. Inline math
  stands where text runs may, as a `Hole` does (§24). Display math (`display: true`) stands where a `div` may. New tag, file version 2.
- **Export writes MathML**, for every target: `parse_latex_checked`, then `to_mathml`, as `<math>` (`display="block"` for display math).
  The LaTeX source goes with it as an `annotation` (`application/x-tex`), so copying gives the source back. If craft-math doesn't write
  the annotation, it is added there, upstream, not in WebCraft. Every current browser draws MathML Core with no script and no web
  font, and screen readers read it. The page's rules give `math` the `math` font family.
- **LaTeX the tree can't carry is an error,** naming what was lost, and export refuses that element as it refuses a missing file. The
  source is never changed to make it pass.
- **In the editor:** Insert › Text › Math. Properties gives the LaTeX and "On its own line". The canvas can't draw MathML, so it draws
  the linear form (`to_linear`, for example `a/b + ∑_(i=1)^n`) in a chip, which reads close to how it looks.
- **Opening projects:** MathML that WebCraft wrote, with its annotation, opens as its source. Other MathML becomes a `Math` element
  when craft-math reads it back to LaTeX without loss; otherwise it stays as it was imported before.
- **In Markdown, `$…$` and `$$…$$`,** once craft-markdown reads them. That is upstream work, offered to craft-libs, and posted only
  with Nova's yes (house rule 9). Until it lands, a Math element goes beside the Markdown.
- **Rating:** the `math` element entry, with a fraction and a sum, rated in the real run.

### 37.3 Decided: LaTeX pages

- **File › Open a LaTeX file as a page:** `craft_latex::import` reads it, and the `Document` maps onto the site's own elements:
  - sections become headings, and paragraphs, lists, quotes and tables become their own elements;
  - links stay links, and math becomes `Math`;
  - `\title` becomes the page's title.
- **What doesn't map is reported,** as the importers report today: commands dropped, by name and count, with their words kept. No
  macro is expanded, and the report says so once.
- **Limits:** craft-latex's input cap (`MAX_SOURCE`), and the page's usual limits after it.
- **Writing a page out as `.tex` is not part of this** (§37.6).

### 37.4 Decided: an address, and a sitemap

- **The address is the host's public address** for the site itself, and **`Mirror.address`** for each mirror (§26).
  `Site::public_address` gives a version's: the host's for the main version, the mirror's for a mirror, which never takes the main
  version's address. Both are judged by the one rule a host's public address already has (`public_address_ok`).
  - *Changed when built (#203e, 2026-12-24):* this first said `Site.address`, `https://` only, or `http://` for `.onion`. The
    host already keeps the public address, so a second field would be a second way to say where the site is (one way to do each
    thing). The host's rule allows plain `http://` too. A sitemap at an `http://` address gives nothing away that the site doesn't.
  - Without an address, the files below aren't written, and Site settings says why in one sentence.
- **`sitemap.xml`** (sitemaps.org 0.9), written by export with craft-xml beside the stylesheet, so every target puts it at the top of
  the site, and `serve` answers it. It lists every page anyone may see, at the address its target serves it from: `/` for the home
  page, `/about.html` for the others, and `/about/` under Zola. Pages behind sign-in aren't listed, and neither are data item pages,
  a review draft or an edit build. It is on whenever an address is set, with a setting to turn it off (`Site.sitemap`, the
  `setSitemap` command, Site settings › Sitemap).
  - WebCraft writes no `robots.txt`, so there is no `Sitemap:` line to write yet. `webcraft-cli check` finds `/sitemap.xml`
    without one.

### 37.5 Decided: feeds and OPML

- **Atom** (RFC 4287) is the default feed, as the IETF standard. A data page (§24) that repeats a collection shown to anyone can offer
  one. The designer picks the fields that give each entry its title, date, summary and link; the link is to the row's item page.
  `serve` answers `/<slug>.atom`, and the page carries `<link rel="alternate" type="application/atom+xml">`.
  - *As built (#203g, 2026-12-24):*
    - `Page.feed` (`PageFeed`: collection, title, date, an optional summary) is set by `setPageFeed`. It is protected while the
      site is handed over, as the rest of the backend is.
    - `data_pages_ok` asks for all of these: the page and the collection are for anyone, the page repeats the collection, the
      collection's item page is for anyone, the title and summary are text fields, and the date is a date or date-and-time field.
      So hiding the collection, or making its item page private, is refused while a page has a feed of it.
    - `webcraft_export::atom` writes the XML with craft-xml. Ids are whole addresses at the version's public address
      (`Site::public_address`), so with no address there is no feed, and the page doesn't link to one. The feed's author is the
      site's name.
    - A date is the start of its day in the site's zone, and a date and time keeps its stored offset. A row with no date is left
      out. The feed reads every row unless the operator's `pages.rows` limits it.
    - The editor has no control for it yet (§24.3).
    - Found while building it: an optional date-and-time field's SQL check refused NULL, so the field could never be left empty.
      The check now allows NULL. A database made before the fix keeps the old check, since `0001_init.sql` runs once.
- **A podcast is RSS 2.0,** because podcast apps and directories read RSS. It has one enclosure an episode, an audio file of the
  site's own in `media/`. `serve` gives its length and type from the file itself (§35's sniffing). An episode's transcript (§35)
  goes in the Podcasting 2.0 `podcast:transcript` tag, so apps that show transcripts get it. This is the podcast feed that §35.3 set
  aside.
  - *As built (#203h, 2026-12-24):*
    - A podcast is a page feed (§37.5, Atom above) that also names an `audio` text field, and optionally a `transcript` one. Each
      row's value is a file of the site's `media/` folder (`media/one.mp3`, with or without a leading `/`). It is served as RSS 2.0
      at `/<slug>.rss` instead of Atom, so each feed has one address, and the page's head links to that.
    - An episode is a dated row whose audio is an audio file there, by the one media-type table (`media_type`). It is opened with
      `open_plain`, so a path that climbs out or passes through a link is refused, and its length is the file's own. A row whose
      audio is missing, isn't audio, or is outside `media/` is left out, and the log says how many were. A transcript is
      `text/vtt`, and one that isn't there is left out of its episode.
    - `serve` normally sends only the files a page names. A podcast's files are named by rows, so `serve` also sends a file of
      `media/` while a row of a podcast feed names it, checked per request, with ranges as for any audio. Nothing else in the
      folder becomes public, and a file whose row is deleted stops being served.
    - Dates are RFC 822, `guid` is the row's whole address, and the channel's `atom:link rel="self"` names the feed.
      Directories' own tags (an image, a category, `itunes:explicit`) aren't written yet: they need settings the site doesn't have.
    - The type is read from the file's ending, not sniffed from its bytes. That is the one table `serve` and publishing already
      use, so there is one way to say what a file is.
- **OPML 2.0, in and out:** an OPML file (a podcast app's subscriptions, or any outline) opens as a nested list of links, each with its
  outline text. A list can be written back as OPML from Export. craft-xml's limits apply.
  - *As built (#203f, 2026-12-24):* `webcraft_import::opml`.
    - An outline's `htmlUrl` (or a link outline's `url`) is a link named "Page link", and its `xmlUrl` a link named "Feed link":
      the second link of the item when it has a page, the only one when it hasn't. The layer names are how a list is written back,
      so a list read in is written out unchanged.
    - An address that would run code is dropped. Other attributes, and what isn't an outline, are reported once by name.
    - The file is at most `[limits.import] outline_bytes` (4 MiB) before craft-xml's own limits, and no walk recurses.
    - In the editor: Insert › Parts › Outline from OPML… and File › Export List as OPML…. From the shell: `webcraft-cli outline
      read` (an `add` command for `apply`) and `outline write`.
- **Other XML languages** wait on what people ask for. SVG and MathML already live inside pages.

### 37.6 Not decided here

- **Writing a page as `.tex`.** craft-latex writes a `Document`, so this needs the mapping in reverse. It waits for someone to ask.
- **Feeds from ordinary pages.** Pages have no date, so a feed of a static site's pages needs one first.
- **Telling a podcast directory or a WebSub hub about new entries.** Either would contact a service the site doesn't name, so it
  needs a design of its own.

### 37.7 Slices

- **#203a, the Math element:** model, file version 2, export through craft-math, the error for lost LaTeX, the schemas, and the
  `math` catalogue entry rated. If craft-math doesn't write the annotation, that is offered upstream first.
- **#203b, math in the editor and on opening:** Insert, Properties, the canvas chip, and MathML read back.
- **#203c, `$…$` in Markdown:** the craft-markdown change offered upstream (Nova's yes first), then adopted, as §34.4 does.
- **#203d, LaTeX pages:** File › Open a LaTeX file as a page, with its report; tests on documents with each mapped part.
- **#203e, the address and the sitemap (built 2026-12-24):** the host's address and per-mirror addresses, and `sitemap.xml`.
  `webcraft-cli check`'s reader reads the result back in a test, for every target.
- **#203f, OPML (built 2026-12-24):** opening and writing outlines.
- **#203g, Atom feeds (built 2026-12-24):** the feed fields on a data page and `/<slug>.atom` in `serve`, checked against an Atom validator's rules in a
  test.
- **#203h, podcasts (built 2026-12-24):** RSS 2.0 with enclosures and transcripts. It closes §35.3's feed item.

## 39. Sample projects, and a CRM (issue #217, designed 2026-12-24 by C, WC-38a to WC-38e built 2026-12-24)

Issue #217 asks for a sales tool. Nova's decision (2026-12-24): "Webcraft should be capable of building a CRM, we can spec and start
building that as one of the sample/example/template/prebuild projects, of which there should be many of various levels of complexity."
So the CRM is a site made with WebCraft, never a feature inside it, and what it lacks is work on the node library and on data pages
that every other site gets too. The project the issue links is not used: nothing is taken from it, code, wording or screens.

### 39.1 What already exists

- **A CRM's first half can be built today:** forms that reach flows (§18), rows shown on pages (§24), a list grouped by month and a
  month grid (§36.4), and pages and flows for a role only (§20), with accounts the site keeps itself (§21.3).
- **`docs/examples/` holds test sites,** one for each feature and named after its brief. They aren't written for a person to start from.
- **`presets/blueprint` and the catalogue** give a look and parts of a page. Neither is a whole site with a backend.
- **The Quiet Ledger** (`docs/dogfood/`) is a whole site, built to find gaps. Its list of gaps is where several of §39.6's began.

### 39.2 The samples, from simple to complex

Each one teaches one step past the one before. "Now" means it can be built with what WebCraft has today.

| # | Sample | What it teaches | Tier (§17.2) | Can be built |
|---|---|---|---|---|
| 1 | One page: a page of links, or an event | Elements, text, colours | 1 | Built (`samples/links`, `samples/event`) |
| 2 | A portfolio or a zine | Several pages, breakpoints, light and dark, a carousel | 1 | Built (`samples/zine`) |
| 3 | A small business, with a contact form | A form, a flow, a collection, a page for the people who work there | 2, and 3 for that page | Built (`samples/cycles`) |
| 4 | A blog with a feed | A list that opens each post, Atom, drafts that go out, a page for the people who write | 2, and 3 for the writers' pages | Built (`samples/blog`) |
| 5 | A venue's events | The month grid, lists by month, a sign-up form, a page for the crew | 2, and 3 for the crew's page | Built (`samples/venue`) |
| 6 | A members' club | Accounts, roles, pages for some people | 3 | Built (`samples/club`) |
| 7 | **A CRM** | Records that belong to each other, a team's work | 3 | Begun (WC-38a to e); §39.6 is the rest |
| 8 | A help desk | A queue, a state that changes, who has what | 3 | Built (`samples/helpdesk`) |
| 9 | A tipline | The onion profile, sealing, a page for the people who read it, the offline machine | 4 | Built (`samples/tipline`) |
| 10 | A shop | Stock, orders, paid in crypto by one buyer to one seller | 5 | After the payments design (§41) |
| 11 | A platform in several services | Messages between services, containers | 5 | After 7 and 10, which it is made from |
| 12 | A forum over Tor | Threads and answers, counts kept by flows, moderation in the open, taking back what one wrote | 4 | Built (`samples/forum`), §39.10 |
| 13 | A search engine | A search with the best match first, pages of other sites gathered by a job the operator runs | 4 | Built (`samples/finder`), §39.10 |
| 14 | A marketplace | Rows only for the people they name, parts of a page that depend on who reads it, disputes, reviews; escrow | 5 | Built (`samples/market`), §39.10, with escrow on test coins, §41 |
| 15 | A VPN service's site | Accounts with devices, a limit on them, handing out what there is a limited number of, settings to copy | 4 | Built (`samples/tunnel`), §39.10 |

They are built in the order that finds the most missing pieces, not from the top: the CRM first, then 3, 4 and 8.

### 39.3 Decided, for every sample

- **A folder in `samples/`,** holding one `.webcraft` file and any files it names. `samples/README.md` says what each is for and how to
  run it. The site file is the source: it is opened, changed and saved in WebCraft like anyone's, and no script writes it.
- **It works, and a test says so.** `crates/serve/tests/samples.rs` opens every sample, exports it, serves it, and refuses one with any
  problem but "only `serve` fills this page". A sample with a backend also has a test of what it is for.
- **It uses only what every site can use.** A sample never gets a node, a tag or a rule of its own. When it needs one, that goes into
  the model for everyone, or the sample does without and this section says so.
- **No real person is in one.** Names are made up, addresses are at `example.org`, and the business is invented.
- **Safe as it stands:** nobody can make an account without a code, nothing is sent to another site, and a form that takes a person's
  details says who reads them.

### 39.4 Decided: the CRM

`samples/crm/crm.webcraft` is for a print shop with a few people selling. A stranger asks for a quote on the front page; the team keeps
contacts, writes down each call, and follows deals to an answer.

| Collection | Its fields | Who sees it |
|---|---|---|
| `leads` | name, email, company, message | the role `sales` |
| `contacts` | name, company, email, phone | `sales` |
| `activities` | contact, how (call, email, meeting, note), day, note, who wrote it | `sales` |
| `deals` | contact, title, amount, stage (new, talking, quoted, won, lost), the day an answer is expected, who has it | `sales` |

- **Pages:** the public front page and its thanks page; then, for `sales`, Requests, Contacts, one contact with their history and deals,
  Deals by month, a Board by stage (WC-38e), a Calendar, My deals (WC-38g), and one deal.
- **A contact has a page of its own** (WC-38b), opened from the list or from a deal, with an address to keep or send. Its forms, to log a
  call and to add a deal, carry the contact's id in a hidden field, and the flow reads that contact before it stores anything, so a
  form changed on its way stores nothing. (WC-38a found contacts by a code a person typed, since no list could link to a row yet.)
- **What is written down stays written down.** An activity has its day and who wrote it, taken from the session and never from the form. It
  goes only when its contact does.
- **A deal is added from its contact's page, or from the deals** (WC-38d), where the contact is chosen by name. No two contacts have one email.
- **Changing and removing** (WC-38c) are on pages of their own, reached from the contact, the deal or the request. Removing a contact takes
  their deals and history too, and the page that asks lists them.
- **Not in it, on purpose:** sending mail to contacts. `Notify` writes to the site's owner only. Mail to other people needs their consent
  kept and a way out, which is a design of its own. Payments are §39.2's shop's.

### 39.5 Where people's details are, and who can read them

- **They are rows in `site.db`,** a SQLite file in the folder given to `webcraft-cli serve --data`, on the machine that runs the site. The
  `.webcraft` file never holds a row, so a designer, or an agent editing the site, sees the fields and never the people.
- **On the site, only signed-in people with the role `sales` read them.** Each collection's `shownTo` says so, each page and flow asks for
  the role, and `serve` judges both again when it draws a page. Accounts are by code only (`people add <name> --role sales`), and taking
  the role away (`people revoke`) works from the next request.
- **Whoever can read the data folder can read everything.** The file isn't encrypted, so its safety is the machine's: the disk, the
  account `serve` runs under, and the backups, which hold the same details. Sealing (§27) isn't used, since a sealed value can't be
  listed, searched or shown to the team.
- **Nothing is copied elsewhere.** The mail to the owner says only that a request came. No value is in a log or in the status (§16.3).
- **What a person can ask for:** to see what is kept about them, to have it corrected and to have it removed. All three are done from their
  contact's page (WC-38c), and a request can be removed from its own. What was removed is overwritten in the database, and gone from its log
  within the hour. Backups keep it until they are deleted, and the README says so.

### 39.6 What is missing for a CRM

In the order it hurts. "Where" is the layer that has to learn it. Numbers 3, 4, 5 and 7 were WC-38b's, 1, 2 and 6 were WC-38c's, 8 and
9 were WC-38d's, 10 and 11 were WC-38e's, 12 and 13 were WC-38f's, 14
was WC-38g's, 15, one header for every page, was WC-39's (§40), and 16, making such pages in the editor, was WC-28c's (§24.4); all of them are built.

| # | Missing | What it means in the CRM today | Where | Slice |
|---|---|---|---|---|
| 17 | Rows to begin with | A sample opens empty | the command line | WC-38h2 |

### 39.7 Slices

Each is one pull request with its tests, and each changes the sample to use what it adds.

- **WC-38a, the folder and the CRM's first part (built 2026-12-24):**
  - `samples/`, its README, and the CRM of §39.4 made only of what WebCraft had. No crate's code changed.
  - Tests (`crates/serve/tests/samples.rs`): every sample is served with nothing to mend; a request is read by `sales` and nobody else,
    and the mail about it says nothing of it; no staff page or flow answers a stranger or a member without the role, and nothing is
    stored; a contact's page shows that contact's history and deals only; an unknown code stores nothing; a deal is under its month and
    linked from the calendar.
- **WC-38b, rows that know each other (built 2026-12-24):**
  - **A link to a row,** `Href::Row { page, row }`: `/<page>/<id>`, written by `serve`. `row` is `id`, the row where the link stands, or the
    name of a reference, for the row it refers to, so a deal links to its contact. `page` is named, since one collection may have
    several item pages (one to read, later one to change it). It is refused when that page doesn't show a row of the collection, or
    is stricter than the page the link is on.
  - **On an item page, a repeat filters by its row:** `filter.value` is `id`, or a field of the row.
  - **A hidden field filled from a hole,** `Input.from`. It holds one short value. What comes back is what a browser sent, so the flow checks it.
  - **A hole that follows one reference,** `contact.name`, wherever a hole may stand. One step only. The rows referred to are read once
    each for a page, and a row that is gone shows nothing.
  - **A flow answers with an item page,** which §24 refused: `Respond`'s one value is `id`, and the visitor is sent there (303), so reading the
    page again doesn't send the form again. The page's own gate then judges who may see it.
  - **`shown_to` is judged for every collection a value comes from,** by one function (`collections_shown`) that the model, `serve`'s check as
    it draws, and the check for services run apart all use. The last had missed the month grid.
  - **No new file version:** each of these is something a build before this one refuses to open, never something it drops.
  - The CRM's contact became an item page, and the typed codes went with two pages and one flow.
- **WC-38c, changing and removing (built 2026-12-24):** the nodes `Update` (the row, and one input for each field to change) and `Delete`, each
  refused for a row that isn't there; a row that others refer to isn't removed until they are, unless the designer says to remove them
  too. A form on an item page may start from the row's values. A delete asks first, on a page of its own, with no script.
  - **`Update` changes what is wired and nothing else.** A wired field with no value was left empty, so it is emptied; if the row must have it,
    the form is refused. So a flow for one field needs one wire, and a field the form doesn't have can't be lost by saving it.
  - **`Delete { withReferrers }`,** false unless set. `serve` looks for the rows itself, lists of references included, which SQL's own rule
    can't see, and removes them in one transaction. A row that only refers to itself is in nobody's way.
  - **`from` on every field of a form,** not only a hidden one. A field starts only from a value it can hold whole (`starts_ok`): a choice list
    needs every option the row may have, and a field that is never empty, since a browser would choose its first option otherwise.
    So opening a form and sending it back changes nothing.
  - **File version 3** when a field a person fills in has `from`: a build that reads version 2 would open the file and drop it.
  - **Who may:** the flow's own `access`, as for any flow. Nothing new decides it. A flow for a `get` may hold neither node: a link on another
    site can ask for one, with the cookie of whoever follows it.
  - **No undo, on purpose for now.** A bin would keep the details of someone who asked for them to be removed. The page that asks says that
    nobody can bring it back, and the guide says to back up.
  - **Two people changing one row:** the last to save wins, for the fields their form has. A check that the row is still as it was opened
    waits until someone needs it.
  - The CRM gained a change page for contacts and deals, and a page that asks for contacts, deals and requests. What was written down about
    a contact goes with them and can't be changed by itself (§39.4).
- **WC-38d, choosing (built 2026-12-24):** a `select` whose options are a collection's rows, and `unique` on a field, kept by the table.
  - **`Select.rows { collection, label }`.** Each option sends a row's id and shows its `label`, a required field with one short value, in the
    order of those words with capitals aside. So the form's field is a reference, and the flow needs no `Get` to learn that the row is there:
    the table refuses one that has gone, and the answer says so in words. The page is as strict as the collection's `shownTo`.
  - **An option with an empty value,** first in its list, is no choice made. It works in every list, so a list may now start from a field that
    may be left out. The importer keeps one too.
  - **The row a form holds stays chosen** even when it isn't among the options (another service's row that is gone, or an operator's
    `pages.rows`): it is shown by its id, never changed to the first of the list.
  - **Two rows with one name look the same in the list.** A second field beside the name waits until someone needs it.
  - **`Field.unique`,** for a kind that is one short value. No value isn't alike, and an email's capitals don't count. A flow that would store
    a value twice is refused with the field's name and never the value.
  - **An index of its own, not a column's rule.** The export writes `migrations/0002_unique.sql`, so the first migration is as it was, and
    `serve` makes and drops the indexes as it starts. A data folder already in use can therefore take a field that became unique; two rows
    alike are named by their ids, and nothing is changed.
  - **It tells whoever may use the form that a value is taken.** On a form anyone can send, that says who is in the list, so the guide warns
    of it. The CRM's is on a page for the team.
  - The CRM adds a deal from the deals, for a contact chosen by name, can give a deal to another contact, and keeps one contact for an email.
- **WC-38e, the board (built 2026-12-24):** rows by a fixed value, counts and sums, words for an empty list, and a line left out when its value
  is missing.
  - **`RepeatFilter` is by a page's `value`, as before, or `is`,** a value written in the site that the field can hold. A build before this one
    refuses the second.
  - **`Total { collection, filter, sum }`,** where a hole may stand: how many rows there are, or what a number field of theirs comes to. SQLite
    works it out for each visit, over every row, whatever limit the operator set on the rows drawn. A sum is written to 15 digits, so
    80.1 and 80.2 make 160.3. Not inside a repeat, where each row would ask again.
  - **`Repeat.empty`,** one line drawn as a paragraph when there are no rows. An empty list with no words is a fault a reader meets, so the CRM's
    lists all have them.
  - **`Hole.needed`** leaves out the element that holds the hole when there is no value. It is refused where that would take more than a line or
    break what it is part of: in a repeat, `main`, a table's cell, a summary or a label.
  - **File version 3** for the last two, since an older build would open the file and drop them.
  - The CRM's Board has a column for each stage, in reading order, each with its count and its worth. A stage is changed on the deal's own page:
    dragging would need a script. A contact's page adds up their deals.
- **WC-38f, finding and moving (built 2026-12-24):** a search box over the text fields a page names, through SQLite's own full-text index, and CSV
  (RFC 4180) out of and into a collection, with a report of the lines refused. A cell that a spreadsheet would run as a formula is written so it
  can't.
  - **A filter that `finds`** is one more way to filter a repeat or a total: it names a text input of the page, and the fields to look in. One box
    can so narrow several lists and their totals, stand anywhere, and look as the designer wants. An older build refuses the file by itself.
  - **The form of that input** has no action and no flow. It is written with `role="search"` and no method, so it asks for its own page again
    with the words in the address: no script, and a search can be kept as a bookmark. The words are in the browser's history too. The box
    keeps what was typed, and the "More" link carries it.
  - **What is found:** rows with every word typed, each as the start of a word, in any of the fields. Capitals and accents don't count. A word is
    letters and digits, so nothing typed is read as the index's own language. Nothing typed is every row, and signs alone are none.
  - **The index** is an FTS5 table beside the collection, kept by triggers. It has the words and which rows they are in, and no copy of the
    text. It is made anew at every start, so a changed site or a file that was vacuumed is never searched by an old one. It forgets a removed row's
    words at once, as `secure_delete` does the row. For a million contacts it took about 5 seconds to make, and a search about 2 milliseconds.
  - **Not covered:** a word in the middle of another, languages written without spaces (only the start of a run is found), and a word of the row that
    a reference names, such as deals by their contact's name.
  - **Moving** is `webcraft-cli rows`, on the data folder, with the site running or not. Out, a line for each row, oldest first, with its `id`. In, a line
    with the `id` of a row changes it in the columns the file has, and any other adds one, so a collection can be changed in a spreadsheet and
    brought back. A value is judged by the rule a form's is, and a refusal names the line and the field, never the value.
  - **All or nothing:** one transaction, dropped when a line is refused, unless the rest is asked for. `--try` always drops it.
  - **Formulas:** a text that starts with `=`, `+`, `-`, `@`, a tab or a carriage return gets a `'` before it going out, and loses it coming in, so
    nothing is changed by the trip. A number is written bare.
  - **Not covered:** out and in from the site's own pages, for people with no command line; a reference by something people know, such as a contact's
    email, in place of the row's id; dates and numbers as a country writes them.
- **WC-38g, mine and late (built 2026-12-24):** a repeat filtered by who is asking (§24.1 left it for later), and by today, so a page can show
  what is late and a daily schedule can tell the owner how many answers are.
  - **Mine:** a filter's `value` may be `person.id`, the name a flow has for whoever is signed in, for a field that is a person. The page must not be
    for anyone. `serve` takes the id from the session as it judges who may open the page, and never from the address or a form.
  - **It is a way to see less, not a lock.** Who may read a collection is still its `shownTo`: a page beside it may show everyone's rows.
  - **`and`,** a second filter after the first, as many as are wanted: mine, and still open. An older build would drop it and draw too much, so a
    file with one is version 3.
  - The CRM's deals have who they are with. My deals lists the open ones by stage, and a deal's page has a button to take it over.
  - **Handing a row to someone else** needs a list of the site's people to choose from, which no page has. The help desk
    keeps one of its own: each fixer puts themselves on it, and a request is given to someone who is.
  - **Late:** a filter by days from today, `beforeDay` and `fromDay`, for a date field, in the site's time zone. 0 is today, so `beforeDay: 0` is
    late, and `fromDay: 0` with `beforeDay: 8` is the week to come. A row with no day is neither. `isNot` keeps what isn't a value, no value
    included, so late and still open is one filter.
  - **Two nodes.** `Total` is the page's total in a flow, with the same filters but a page's `value`. `Text` puts values in words, each input named
    between braces, which closes gap 13 of the Quiet Ledger. Sealing follows a value through it, as through a component.
  - **A date as a value in a flow** wasn't needed for this. Comparing times to the hour (gap 22, the dead-man switch) still waits.
  - The CRM has a Late part on Deals and on My deals. Once a day, when any answer is late, its owner is told how many, and never whose.
- **WC-38h1, starting from a sample (built 2026-12-25):** File, New from a Sample… lists every site in `samples/`, simplest first, with a sentence on each,
  and opens a copy as a new site that isn't saved yet.
  - **In the program,** so it needs no network and no folder, and works in the browser too. The files are as they are in `samples/`, and a test fails
    when a folder there isn't on the list (`crates/ui/src/samples.rs`).
  - **A sample's pictures, and the VPN service's script,** are put beside the site's file when it is first saved, and never over a file that is there.
- **WC-38h2, rows to begin with** that a person chooses to load. A sample opens empty until then.

### 39.8 Not decided here

One thing is: **pictures in example files are procedural or in the public domain** (Nova, 2026-12-24). A sample's folder holds the program that
drew them, or its README names where they are from. A picture made by an image model doesn't go in.

- **The licence of the samples.** They are MIT OR Apache-2.0, as the repository is. Under CC0, a site begun from one would owe no
  notice to anyone, which fits what a sample is for. It is Nova's to choose.
- **Mail to contacts**, as §39.4 says.
- **Fields the team adds while the site runs.** A CRM's fields are the designer's, changed in the site file, with a migration.
- **Reading another CRM's database.** CSV comes first.

### 39.9 What the smaller samples found

Gaps met while building the samples below the CRM, each worked around in the sample. None has a slice yet. Seven are
built or fixed since: 2, the link to the page it is on (plain exports and `serve`; a framework's shared menu can't say it yet); 4, text made
from parts in a flow, and 6, rows from today on (both WC-38g); 7, dates as people write them; 8, a day's names in the month grid on a phone; 10,
a title from an item page's row; and 16, when a row was saved (`time.now`).

| # | Missing | Met in | What the sample does instead |
|---|---|---|---|
| 1 | Aligning text (`text-align`). Built since, in WC-47 (§46); the event hasn't taken it up | The event's programme | A row's heading cell stays centred over its column, as browsers draw it |
| 3 | One masthead for every page (gap 26 of `docs/dogfood/quiet-ledger.md`). Built since, in WC-39 (§40), and its bold link in WC-42 (§43); the zine hasn't taken it up | The zine | It is repeated on each page |
| 5 | Fields sized to be read and tapped without being told. Built since, in WC-41 (§42); of the samples, only the CRM has taken it up | The repair shop's form | Each field is given 44 pixels and 16-pixel text by hand; left alone, a browser draws it about half as tall |
| 9 | Straight to the form when there is one way to sign in | Every sample with accounts | A page with one link comes first |
| 11 | Pictures, links and headings in text that a person writes on the site. Links and headings built since, in WC-48a, and pictures in WC-48b (§47); the blog hasn't taken up the second | The blog's posts | A post has no pictures |
| 12 | Saying on the page where its feed is, only when there is one | The blog | The About page says that a feed reader finds it by itself |
| 13 | Showing something only to the person a row belongs to (beside §39.6's row 14). Built since, with the marketplace (§24.3); not yet on a page for anyone | The club's log | The forum, whose threads anyone can read, asks for a second page: "Is it yours?" |
| 14 | Words of the site's own when a value two rows can't share is refused | The help desk's list of fixers | Pressing "Put me on the list" twice says "person is the same as one that is already here" |
| 15 | Mail to the person a row belongs to | The help desk | Someone who asked looks at the page to see whether theirs has moved. `notify` writes to the site's owner alone |
| 17 | Breaking a long word in a heading | The VPN's devices | A device's name is at most 24 characters. Values break after 30 characters without a space, and a big heading on a phone holds about 20 |
| 18 | A field that says what its text must look like. Built since, in WC-45 (§44); the VPN has taken it up | The VPN's keys | A key must be 44 base64 characters or the form refuses it. A text of 44 correct characters can still be a key of nobody, so `peers.py` still leaves out what isn't a key |

### 39.10 The big ones (Nova, 2026-12-24)

Nova asked for samples that work like services with millions of people behind them: a marketplace, a search engine, a VPN service and a
Dread-style forum. A sample is one site on one machine, so what it copies is **how the thing works, never its scale, its name or its look**.
Each is invented from the start, and each says on its own pages what it doesn't do.

| # | Sample | Works today | What Webcraft lacked or lacks | The sample's line |
|---|---|---|---|---|
| 12 | A forum, over Tor | Boards, threads, answers, a search, own words taken back, reports, a desk, a public log | A flow that counts by what it was given (built with it); blank text refused where a field must have some (built with it); rows of one second in the order they came (built with it); answers to answers; a page that differs by who reads it | No script, no email, no private messages. It says what it keeps |
| 13 | A search engine | The search itself, a list of sites, asking to be added or left out | Reading other sites (built with it, WC-44); the best match first (built with it); sites over Tor; words that mean the same | It has only what its owner chose and what a site's `robots.txt` allows, and it keeps no searches |
| 14 | A marketplace | Shops, listings, orders with clocks, disputes and a mediator, reviews tied to an order, reports, a rule on what can't be sold, a stock kept by counting orders | Rows only for the people they name (built with it); buttons only for whoever may press them (built with it); pictures sent in by a visitor (built since, §47.2); an average, for which it counts Good and Not good; an address sealed to the seller; the payment (§41) | The order stops before the money until §41 is built, and says so |
| 15 | A VPN service's site | Accounts, devices with their WireGuard public key, a limit on devices (the forum's count), an address each from a list the operator brings in, the servers, the settings to copy | A field that says what its text must look like, so a wrong key is refused while the person is there; one file, or a code to scan, made from a row | The site moves no traffic. The tunnel is WireGuard on machines the operator runs, and a device's private key never reaches the site |

They are built in that order: the forum needs no design of its own, and the marketplace waits on one.

**Decided for all four:**

- **People's details stay out of the reach of whoever runs it, as far as the thing can work that way.** A forum's reports don't say who sent
  them. A search is never written down. A VPN device is a name its owner chose and a public key. What the operator can still read is said in
  the README, since a site that hides it is worse than one that says it.
- **The rule on what isn't allowed is in the site,** on a page anyone can read, with a report button by everything a person can post and a role
  for the people who act on it. Removing something writes a line in a public log: what was done and why, never whose it was.
- **Gathering pages for the search engine is an operator's command,** `webcraft-cli gather` (WC-44, built 2026-12-25), not something a visitor can start. It is
  `webcraft-check`'s reader with the same manners, and the rows are `serve`'s: the first never sees a row, and the second never sends a request. It reads the list of
  sites from the site's own rows, asks each for `robots.txt` first and does as it says, and refuses addresses of the machine and its network, since the list may
  name what a stranger suggested. A schedule inside `serve` would need §23's grants, so the machine's own timer runs it.
- **The best match is FTS5's `bm25`,** with the searched field at eight. Nothing about who asks, or what was asked before, goes into the order.

## 40. Parts that pages share (issue #217, WC-39, built 2026-12-24)

A site has one header, and a file had one for each page. Adding a page to the menu meant the same change on every page, and the one that was
missed is the one a visitor finds. The Quiet Ledger (gap 26) and every sample with more than one page met it.

### 40.1 Decided

- **A shared part is an element that stands in more than one place.** A header, a footer, a notice, a box to sign up: any element but one that
  is in another part. It has a name, written as a page's is.
- **A change of one is a change of all, in one undo step.** There is no master copy to go and find and no "edit the component" mode. The
  part is changed wherever a person happens to be looking at it, by any command: text, style, order, what is in it.
- **In memory each place has a whole copy,** and copies of one part are equal. So the export, `serve`, the checks, the canvas and a page's
  own rules find plain elements, and none of them changed. `edit` keeps the copies equal after every command, before it judges the result, so a
  change that would break another page (an id that page already has, a link to nowhere) is refused where it is made.
- **In the file a part is written once,** in `parts` beside `site`, and each place is `{"part": "header"}`. A change of the menu is one change in
  the file's history too. The place keeps where it is drawn, when it is in a drawing: that belongs to the page.
- **Sharing finds what is the same already.** Naming an element a part makes every element equal to it that part as well, so an old site's
  eight equal headers become one with one press.
- **`{"part": "header"}` is also how one is added** by an agent or a command: an element that says it is a part the site has becomes that part.
- **Taking one copy out** makes it an element of its page alone. A part with one place left is still a part. One with none is gone, as any
  element that is deleted is, and Undo brings it back.
- **No part holds another.** With one inside another, which of the two a change belongs to stops being plain. It can be allowed later without
  changing a file.
- **Refused in a file:** a place for a part the file hasn't, a part no page has a place for (it would be lost with the next save), and a name that
  isn't written as a page's is. A file with parts is version 3, since an older build would open pages with nothing where their header stood.
- **While the site is handed over,** what is in a part keeps its roles, and changing its words changes them everywhere. Which parts are
  shared is the designer's.

### 40.2 In the window

- Properties has a group "Shared part" for the selected element: where it stands, in words; "Share with other pages", or "Stop sharing here"; and what
  the part is called. For an element inside a part it says which one, and in how many places.
- Insert… lists the site's shared parts that fit, under "Shared parts".
- The layer list says "(shared)" after a part's name. An agent's `outline` has its `part`.

### 40.3 Not decided here

- **A part with a difference on each page,** such as a heading of its own. The one that menus want, marking the page a person is on, needs no
  difference in the file: the plain export and `serve` know which page they write, and say so on its link (`aria-current`, §39.9). How that
  link looks is not something a file can say yet.
- **Parts shared between sites.** A template's or a designer's own set belongs with components (§18).

## 41. Paying in crypto, and escrow (designed 2026-12-24 by C, reworked for Monero 2026-12-26, built for test coins only; Nova reads it before anything touches real money)

A marketplace is two strangers, one of whom has to go first. Escrow is the answer both eBay's kind and the crypto markets came to: the money
waits in the middle until the goods are there. The markets that held it themselves also showed the danger. Whoever holds everyone's money can
leave with it, lose it to a thief, or be made to hand it over. So this design starts from one rule:

> **No one can take an order's money alone. Not the buyer, not the seller, not the mediator, not whoever runs the site, and not someone who
> breaks into it.**

**Crypto only.** Nova, 2026-12-24: "we don't touch fiat". Webcraft's own parts and samples take no card and no bank payment. From some time in 2027
other people may offer catalogue parts that do. They are listed as made by them and rated (§15.9), never made or endorsed here.

**Monero first.** Nova, 2026-12-26: "Monero first". Bitcoin can follow (§41.4). The choice buys privacy and costs certainty: Monero's own documentation calls
shared wallets experimental and says that money sent to one might not be spendable at all. So the design starts from the ways money gets stuck (§41.3), each of
which is a test before there is a page.

### 41.1 The three keys

- **Each order has a wallet of its own that takes two signatures of three:** the buyer's, the seller's and a mediator's. Buyer and seller
  agree on nearly every order, and then the mediator signs nothing.
- **The three make it together, before anyone can pay.** Each one's wallet writes a message for the other two, three times over. So the mediator has to
  answer for every order, not only for a disputed one. That is Monero's way, and it is why an order can't be paid the moment it is placed.
- **The site has none of the keys, and doesn't look.** It is the board on which the three leave each other messages, and it keeps the clocks. It never
  speaks to the Monero network and never says whether money came in: the seller's own wallet shows that to the seller, who is the one who has to know
  before shipping.
- **Whoever runs the site can't read what the order's wallet holds, when all three use the helper.** The first round's messages carry the half of the key that shows amounts, so that the
  three can each see them, and they pass through the site. Nobody can pay with it. The helper seals each to the other two (§41.8), and the page says how it is for people who type by hand. The price of the
  order is on the site either way.
- **People sign in their own wallet, never on the page.** A page that made or used a key would come from the server, so whoever holds the server
  would hold the key. It would also need script, which an onion site hasn't got.
- **The mediator's wallet is not on the server.** It has to be online to answer each order, so it can't be on §28's offline machine as Bitcoin's could. It is on
  a machine of the mediator's own that asks the site for messages and that the site can't reach. A mediator who signs from the server would make a break-in enough to win every dispute.
- **A deputy stands behind the mediator.** Monero has no rule that lets a second key count after a time. So the mediator's copy of each order's wallet also goes, sealed (§27), to
  a deputy the site names. It is the same key twice, still one of the three, and the two of them can't pay the money out. The page names both.

**What two people can still do together.** Any two of the three can pay the money out, so a mediator who sides with one party can rob the other.
That is what a mediator is. The design makes it visible (every decision goes in the public log with its reason). It doesn't make it impossible, and the sample says so on the
page where a person chooses to buy.

**Whoever runs the site is never its mediator or a deputy** (decided by Nova, 2026-12-26: "Bar the owner"). The site carries the messages between the three. An owner who also held the
mediator's key could put their own messages in the seller's place, hold two keys of three, and take the money, and the mediator's signature that shows a swap would be theirs. So the
sample keeps the two roles apart (§45): an account that keeps the market, however it came to, can't stand between two people, write for an order's wallet, or decide a dispute, and a mediator who
is made a keeper loses all of it in that moment, for the orders they already had as well. Those orders end by buyer and seller, or by a deputy.

**A second account can't be ruled out.** Someone who runs the site can sign up again under another name and be given the role, and no software on their machine could tell. It is more
work, and it has to be kept up in public: the page says so before anyone pays, and shows the buyer where the mediator says that they print their address, and since when. The buyer looks there. A place
as new as the order proves nothing. This is the same look that finds a swapped message, so it is asked for once.

**What a site that lies could do.** It carries the messages, so it could put its own in their place, and the buyer would pay into a wallet whose other two keys
are the site's. This isn't a guess. By one published account, in May 2026 people trading on a Monero exchange built from Haveno had the mediator's place taken in just this way: a forged message changed which machine
their program believed was the mediator's, before the money went in. So:

- **the three are fixed when the order is made,** and no later message changes who they are. If one has to change, the order is dropped and a new one is made;
- **the mediator and the seller each sign the finished address with a key the buyer already knows:** the one the mediator prints on their own page somewhere else, and the
  one from the seller's earlier orders. Monero's wallets can sign a text and check a signature, so nothing new is needed;
- **the buyer's wallet checks both before it pays,** and the page says that a buyer who skips this is trusting the site with the money.

### 41.2 An order's life

```mermaid
stateDiagram-v2
    [*] --> Making: the buyer orders, the seller's stock is held
    Making --> Dropped: the wallet isn't finished in time
    Making --> Waiting: all three report the same address
    Waiting --> Dropped: nothing paid in time
    Waiting --> Paid: the whole amount is in, and confirmed
    Paid --> Shipped: the seller says so
    Paid --> Disputed: either asks
    Shipped --> Received: the buyer says so
    Shipped --> Disputed: either asks
    Received --> Settled: buyer and seller sign, all to the seller
    Disputed --> Settled: buyer and seller agree after all, in any split
    Disputed --> Settled: the mediator decides, and the one it favours signs too
    Paid --> Settled: the seller went silent, all to the buyer
    Shipped --> Settled: the buyer went silent, all to the seller
```

Each step is a row that is added and never changed: what happened, when, and by which of the three. Buyer, seller and mediator read the same list.

| Moment | What the site does | Who has to act |
|---|---|---|
| **Ordered** | Holds the stock, fixes the price in the coin itself, seals the buyer's postal address to the seller (§27), and passes on the three rounds of messages. **Shows no address** | All three wallets answer, within two days |
| **Ready** | Shows the address only when all three have reported the same one, finished, and each has opened their copy, which is the wallet they use from then on (§41.3) | The buyer checks the two signatures and pays within a day |
| **Paid in** | Notes that the seller says so. The buyer says it first, with the payment's number, so a seller who denies it is a dispute, and the mediator's wallet shows it too | The seller's wallet shows it, 10 blocks deep (about 20 minutes, when Monero lets it be spent) and with no lock on it. The seller ships |
| **Too little** | Offers it all back. It never asks for the rest: an order is one payment in and one payment out (§41.3) | The buyer and the seller sign the refund, and the buyer orders again |
| **Too much** | Goes on, and gives back what is over when the order is settled | Nobody |
| **Paid late** | The order was dropped, so it offers a refund, or goes on if the seller still has the thing | The seller chooses, and signs |
| **Shipped** | Starts the buyer's clock | The buyer says it came, or that it didn't |
| **Received** | Prepares the payment to the seller | The buyer signs, then the seller, who sends it |
| **Disputed** | Stops every clock, and opens a page only the three can read | Both say what happened. The mediator decides |
| **Partial refund** | Prepares one payment with two parts, in any split | Any two of the three sign the same split |
| **Settled** | Takes the word of whoever was paid, opens the review, and removes the postal address and the messages 30 days later | Nobody |

**When someone goes silent.** The site can't pay by itself, so nothing "releases itself". A clock that runs out tells the mediator, who signs with
whoever is still there. These are the operator's to change, and the order shows them in dates before the buyer pays:

| Silent | After | What happens |
|---|---|---|
| Any of the three, while the wallet is made | 2 days | The order is dropped and the stock goes back. No money is in |
| Buyer, before paying | 1 day | The order is dropped and the stock goes back |
| Seller, paid and not shipped | 7 days | Mediator and buyer sign: all back to the buyer |
| Buyer, shipped and not a word | 21 days, with a reminder on the buyer's own page after 7 and after 14 | Mediator and seller sign: all to the seller |
| One side of a dispute | 7 days after being asked | The mediator decides on what the other said |
| The mediator | 7 days into a dispute | The deputy signs with the same key |
| The mediator and the deputy | No limit | The money waits until buyer and seller agree. **This is the one that Bitcoin's design could end by itself and Monero's can't** |
| Buyer and seller both | No limit | The money stays where it is. Either can come back |

**When a key is lost:**

| Lost | What still works |
|---|---|
| One of the three | The other two sign. An order that would have needed no one needs the mediator now |
| The mediator's | Buyer and seller settle as always. The deputy's copy decides disputes |
| One of theirs and the mediator's | The one who is left and the deputy sign. Without a deputy, nobody can move it, ever |
| The buyer's and the seller's | Nobody can move it, ever: the mediator has one key of the two it takes. The page says so before the first message is made |

**Where the money may go** is fixed when the order is made: one address for the buyer and one for the seller. A change after that is shown to all three, and
a payment that goes anywhere else is refused before anyone is asked to sign it. This is the usual way to steal from an escrow without a key.

**What it costs.** The network's fee comes out of the payment when it is settled, and the page shows it before the buyer pays. An order worth less
than about twenty times that fee is refused, since a dispute would eat it. A mediator's share is the operator's to set, is the same whoever wins, and is
nothing in the sample.

### 41.3 How money gets stuck, and what stops it

Each row but the seventh is a test on a private chain, with a node and wallets of Monero's own: `crates/serve/tests/monero.rs`, written 2026-12-26 before any page. **Where a test shows
that a row is wrong, the row changes and not the test,** and a row that can't be made to hold stops the work: the sample then stays without a payment. The tests changed rows 1 and 2 and
found rows 9 and 10, none of which stands in the guides we read. They ran with 0.18.3.1, the version Ubuntu ships. The newest one hasn't been tried, and has to be before a page is built.

| | How it gets stuck | What stops it | What the test shows |
|---|---|---|---|
| 1 | The buyer pays before the shared wallet is finished. After the first round all three wallets already show an address, the same one, that looks like any other. **It isn't the order's. Money sent there is gone, and the wallets say that it came** | That all three report the same address isn't enough. From the third step on they show the order's real address and still aren't finished. So each also leaves what only a finished wallet can write (an export of its half-signatures), the site refuses the early address, which has a long run of ones in it, and it shows no address before all three have done both | The early address, the money that is seen there and can't be had, and that a missing message stops the wallet from being finished |
| 2 | A copy that doesn't bring the key back. **The 25 words a wallet shows when it is new open another wallet, an empty one** | Two things do bring it back: the wallet's `.keys` file and the long code (592 characters) of the finished wallet. Each of the three opens their copy, and it must show the same address, before the address is shown to the buyer | Brings a wallet back from each of the two **and signs with it**, and shows where the 25 words lead |
| 3 | One of the three is gone for good | Two are enough, also for the exchange of messages that comes before a payment | Every pair pays out without the third. **The third wallet goes on showing the money,** so a mediator can't tell from theirs that an order was settled |
| 4 | "Stale data": a signature made before the wallets last exchanged messages is refused | One payment at a time, and a fresh exchange before each try | Repeats the exchange between making and signing, sees the refusal, and gets out of it |
| 5 | Money that arrives with a lock on it, so it is there and can't be spent | The seller's step says to look for the lock, and an order with one isn't "paid" | Pays in with a lock |
| 6 | A signer is brought to sign twice and pays twice, which Monero's documentation warns of | One payment in and one out, for the whole amount. After it there is nothing left to pay from | Asks for a second signature after a first that "failed" |
| 7 | Monero changes its rules while an order is open | No new escrow from 60 days before an announced change until shared wallets are known to work after it | The date is the operator's to set. The page refuses |
| 8 | Buyer and seller both lose theirs, or mediator and deputy do and there is a dispute | Nothing. It is said before anyone pays | One key alone pays nobody. The mediator and the deputy together are one key |
| 9 | **A little money sent to the early address (row 1) while the wallet is being made.** A wallet that saw it puts it into the payment, and the network refuses the whole. Any of the three could do this on purpose | From then on each uses the copy of row 2, opened after the wallet was finished. It never saw the early money | A thousandth of a coin holds up two whole ones, and the copies pay them out |
| 10 | **A wallet that was closed between the third step and the fourth.** In Monero's command-line wallet the last exchange then fails ("Failed to derive public key"), and the three have to start again. The wallet program that the tests use isn't affected | Before the first step each types `set ask-password 0`, and the page says so. No money is in yet | Tried by hand with the command-line wallet, with and without it |

**Row 7 is near.** Monero's developers are preparing a large change to how it pays (FCMP++). A tentative date of March 2027 was reported this month, one of its developers' own charts
pointed to June, and support for shared wallets was still being worked on. Whether a wallet made before the change can still pay after it isn't written anywhere we found. A sample on test coins loses nothing by that. A real shop could.

**What each person has to keep,** which the page says in these words before the first message is made:

- **your order's wallet file and its password, or its long code,** copied after the wallet is finished and kept until the order is settled. There is one for each order, and it isn't your usual wallet. The 25 words from before are no use;
- **a second copy somewhere else.** If you lose yours, the other two can still finish. If two of you lose theirs, the money is gone and nobody can help, whoever they say they are;
- **nothing on this site.** If the site disappears, the three of you can finish by passing the same messages in any other way.

**The limits stand on the sample's own pages,** above the button that orders and not in a README, so that whoever copies the sample copies them: test coins only; experimental, in the words of
the people who make it; the ways it gets stuck; that two of the three can always act against the third; and that a real shop needs the law of its place (§41.5).
A test looks for them, so a copy that ships with ours keeps them.

### 41.4 The coin sits behind a small interface

The orders, the clocks, the disputes and the board don't know which coin they serve. A coin says only this:

| What a coin says | Monero | Bitcoin, later |
|---|---|---|
| The smallest unit, and how many make one | piconero, 10¹² | satoshi, 10⁸ |
| Which networks there are, and which are tests | stagenet, testnet, a private chain | testnet, signet, a private chain |
| What an address of a test network looks like, so that a real one is refused | its first character | its first characters |
| How many rounds of messages come before the address | 3, from all three | 1: the public keys |
| How many come before a payment | 1, from the two who sign, then the payment to sign | none, then the payment to sign |
| When a payment in can be spent | 10 blocks | the operator's number |
| What stands behind the mediator | a deputy with the same key | a second key that counts after 90 days, in the address itself |

**The messages are text to the site.** It checks their size, their first letters and whose turn it is, and nothing else. It can't tell a right one from a wrong one, and it says so.
Everything that decides who gets paid is done by **Monero's own wallet, as a program of its own** that each person runs. Nothing of it is written, linked or shipped here, so no crate is added. Its licence is
the three-clause BSD one, with parts under MIT, which leaves that open later. A Rust library with shared keys exists (`monero-wallet`), but it is a scheme of its own, its page says nothing
of working with Monero's wallets, and its shared-key part is kept out of its promise of stability.

**What this isn't yet: easy.** Shared wallets are only in Monero's command-line wallet. The sample prints what to type at each step, which will do for someone trying it with test coins. For a shop it won't,
for a second reason too: a site that lies could print a command that pays the site. So the same commands stand in the guide, the page says to use those, and a helper that runs on the
person's own machine and shows what a payment does before it is signed comes before any talk of real money.

**What Bitcoin does better, for when it follows:** it has done two of three since 2012, by a rule in the address, with a mediator who does nothing unless asked. Everyone can see the amount, and that it was an escrow, for ever.
As a policy, with `B`, `S`, `M` and `M2` the four public keys and 12,960 blocks about 90 days: `thresh(2, pk(B), pk(S), or(pk(M), and(pk(M2), older(12960))))`. Its address, payment and checks
come from the Bitcoin project's own Rust libraries (`bitcoin`, `miniscript`).

### 41.5 The law

This is written down, not advice. Holding other people's money, or deciding who gets it, is licensed work in many places, and what counts
as holding it differs. The United States' 2019 guidance (FinCEN) says that someone who only adds a second signature at the owner's request doesn't have "total
independent control" of the money, and that such a provider isn't by that alone a money transmitter. It doesn't speak for a mediator who decides disputes, for a
state's own rules, or for any other country. So:

- the README and the page that switches payments on say that running an escrow or mediating for others can need a licence, and that whoever runs the site
  has to ask someone who knows the law where they are;
- **n3xu5 itself should run none of this for other people** before its own counsel has said that it may.

Read for this section: [Monero's page on multisignature](https://docs.getmonero.org/multisignature/), [its wallet's commands](https://docs.getmonero.org/rpc-library/wallet-rpc/) and
[its guide to passing the messages](https://getmonero.org/resources/user-guides/multisig-messaging-system.html), which says that a signer needs the messages of only enough others to sign;
[an account of the attack in May 2026](https://www.sambent.com/haveno-brought-back-the-arbitrator-multisig-and-attackers-just-hijacked-it/);
[Monero's research notes of December 2026](https://monero.love/news/monero-research-lab-2026-12-02/) and [the report of a March date](https://www.tokenpost.com/news/technology/73715); Goldfeder and others,
[Escrow protocols for cryptocurrencies](https://www.cs.princeton.edu/~arvindn/publications/cryptocurrency-escrow.pdf), which names what two of
three can't stop (a mediator who sides with one party, or won't answer); and
[Coin Center on the 2019 guidance](https://coincenter.org/fincens-new-cryptocurrency-guidance-matches-coin-center-recommendations/), which quotes it.

### 41.6 Test coins only, and the order it is built in

**The site file can name only a test network,** and `serve` refuses the real one. Lifting that is a change of its own, made after Nova has read this section
and said yes, and after someone outside the project has tried to break it.

- **WC-40a** (built 2026-12-25, `samples/market`): the marketplace up to the payment, with its orders, clocks, disputes and reviews, and a page that says that no payment is taken yet.
- **WC-40b** (built 2026-12-26, `crates/serve/tests/monero.rs`): §41.3 as tests, with Monero's own node and wallets on a private chain. No page. They run by hand: CI hasn't got the programs.
- **WC-40c, d and e** (built 2026-12-26, `samples/market`): the board on the order's own page, the limits above every payment, settling, and a page on what to type. A whole order with
  three of Monero's own wallets is a test (`crates/serve/tests/samples.rs`), once as it should go and once with a seller who is never heard from again.
  - **No new kind of field for money.** A price is a whole number of thousandths of a Monero, and whole numbers are exact up to 9,007,199,254,740,991. The site
    never adds or compares money: the wallets do.
  - **What it needed** is a field that says what its text must look like (§44): a real network's address is refused, and so is the early one.
  - **The coin's interface** (§41.4) isn't code yet. In the sample it is six fields and one page. It becomes code when there is a second coin to tell apart.
  - **Not there yet:** one mediator's word is final as soon as either side signs with them; the clocks tell the mediators' desk and the buyer's own page, and nobody by mail; and
    nothing was tried on Monero's public test network, which can't be reached from where this was built.
- **WC-40f** (built 2026-12-26, `webcraft-cli escrow`): the helper on a person's own machine (§41.8).
- **WC-40g:** Bitcoin, behind the same interface.

### 41.7 Nova's to decide

1. **Bitcoin or Monero first for escrow.** Decided 2026-12-26: "Monero first".
2. **Who may mediate.** Decided 2026-12-26: "Bar the owner. Still can't prevent them from running multiple accounts, but at least it's unwieldy." See §41.1 and §45.
3. **Who a silent buyer's money goes to.** Decided 2026-12-26: "Pay the seller", after 21 days, as markets commonly do. The other way would protect a buyer who is ill or in hospital, and
   invite one who isn't to say nothing. So the rule stands among the limits that a buyer reads before paying.

### 41.8 The helper on a person's own machine (WC-40f)

`webcraft-cli escrow` does one person's side of an order, for any of the three. It starts Monero's own wallet program (`monero-wallet-rpc`), asks it for one thing, and stops it. The guide is
[`docs/guide/escrow.md`](guide/escrow.md).

- **Decided: it never speaks to the marketplace.** People carry the text, by copying the order's page into a file. That is more work than a program that signs in and answers by itself, which this section's
  first plan had in mind for the mediator. But the site is what this whole design doesn't trust. A helper with an account there would hold a password beside a key, would have to believe
  what the site says about who wrote what, and could be asked for a signature at any hour. This one can't be asked for anything.
- **Decided: a step is made in a copy of the one before, and takes its place whole.** Four steps over several days are four chances to stop halfway. A wrong message, a machine that stops or
  a program that fails leaves the step before as it was. The next message is written down before the step counts.
- **Decided: signing takes the address, not a yes.** `sign` alone says what a payment does and signs nothing. With `--to` it signs only a payment that is one, takes everything the wallet
  holds, locks nothing, gives no change, pays exactly the people named, and costs less than a twentieth in fees. A person who types where the money should go has looked in a way that pressing yes doesn't show.
- **What it refuses** are the rows of §41.3: no address before the wallet is finished (1); the copy is opened, and is the wallet from then on (2, 9); an export is written once and shown again, so
  a second look doesn't make the first one stale (4); money with a lock on it isn't in (5); a payment that was signed is sent again, never signed twice (6).
- **Closing the wallet between the steps** has a second trap beside row 10. `prepare_multisig` marks the wallet as one that may be shared, and `monero-wallet-rpc` 0.18.3.1 doesn't write that down. If it stops
  before the second step, the third is refused. The helper asks for the first message again before the second step, and the second step keeps the mark.
- **The password is made up, and stands in the folder beside the key.** One key pays nobody, and a lost password loses a key as surely as a lost file. So there is one thing to keep.
- **The wallet program listens** on this machine alone, on a port chosen each time, and takes only a login made up each time. The login is in a file that only this person can read, since
  anyone on a machine can read a command line. A page open in a browser can reach a port too, and gets nowhere without it.
- **The real network has no name in it.** A private chain writes its addresses as the real one does, so that one is taken only when a node on this machine says that it is private.

- **One of the three can still type by hand.** An order with two helpers and Monero's command-line wallet was made and paid out twice, once with each side signing last. So what the helper leaves is
  base64, as the page asks for, and it reads hex as well.
- **Sharing leaves a little behind.** The wallet program tried here can't take its fee out of what several people get. So a two-hundredth is held back for it, and what the fee leaves of that goes back to the
  order's wallet. Newer versions may do better.

**Sealing the first message** (WC-40h, built 2026-12-26). The site used to be able to work out the key that shows what an order's wallet holds.

- **Only the first message gives it away.** Each one's holds a part of that key, and whoever has all three has the key. The later rounds hold public keys only. What the wallets write before a payment, and
  the payment itself, are encrypted by Monero with that same key. So one message is sealed and the rest stay as they are.
- **Before the first step the three swap keys,** made for the order, and seal to them with the code that seals a tip (§27): OpenPGP, Curve25519 and AES-256. The page takes them as one more kind of text. Nobody has to: with `--by-hand` the helper seals nothing, for an order in which someone types into Monero's command-line wallet.
- **GnuPG makes the key and opens what comes.** WebCraft's own code that opens is kept off every machine that is online (§28), CI checks that, and this isn't a reason to change it. The person's own GnuPG keys are
  never in reach: each call has a folder of its own, which is deleted after it.
- **The site carries the keys, so it could put its own in one's place,** read the message and pass it on sealed anew. Nobody would see it in the wallet's address. So the mediator and the seller
  sign the address together with a code made from all three keys, and the buyer checks that, which they do before paying anyway. A swapped key gives another code. A test does the swap.
- **What the site still knows:** the price, who the three are, when each did what, and the payment's number that the buyer leaves. It isn't post-quantum (§27.5).

**Open:** Monero's public test network and its newest version are untried; a node reached
through Tor isn't offered yet; and for many orders at once a mediator types everything many times.

## 42. Fields and buttons sized to be read and tapped (issue #217, WC-41, built 2026-12-24)

A browser draws a field 21 pixels tall, in 13-pixel letters. A finger misses it, and an iPhone zooms the page in when one is tapped, since its letters
are under 16 pixels. Every sample with a form set the height, the font size and the button's padding of every field by hand, and a person who
starts from Insert › Field got none of it.

- **Decided: the stylesheet says it, once,** for a site with a field or a button that has no size of its own:

  | | Before | Now |
  |---|---|---|
  | The letters | the browser's 13⅓ px | those of the text around it (`font: inherit`) |
  | A one-line field, a list of choices | 21 px tall | 44 px, 10 px beside the text |
  | A text area | 36 px | 140 px, about seven lines |
  | A checkbox, a radio button | 13 px | 24 px |
  | A button | 1 and 6 px around its words | 12 and 18 px |
  | The widest any may be | as it comes | the box it is in, so none makes a phone scroll sideways |

  44 pixels is WCAG 2.5.5's target and 24 is 2.5.8's.
- **Any size the designer gives wins.** The rules are under `:where`, which weighs nothing, and each is the property the designer's own would set, so
  there is no `min-height` that a smaller height would run into.
- **The canvas lays out the same sizes,** from the same numbers in `webcraft_style`. Before, it drew a field's letters as the browser would, and a
  button's (of a `button`) as the text around it, which was neither.
- **A width isn't set.** A field is about 20 characters wide until it is told to fill its label, which is one setting and depends on the form.
- **A carousel's buttons** keep their own rules.
- **With Tailwind** the same rules go in its base layer. The rules of videos, audio, carousels and month grids now go there too: before, a Tailwind
  export left them out.
- **A site already out** looks different once it is exported or published again, where its fields had no size.
- The nine catalogue entries whose files changed were rated again, in Chromium 158. Each came out as it was.

## 43. A list in a menu (issue #217, WC-42, built 2026-12-24)

A menu is a list of links in a `nav`, which is what a screen reader counts for a person who can't see how long it is. A browser draws a bullet before
each, indents them all, and WebCraft had no way to say otherwise. So most samples have no list in their menu, and the CRM's, which does, had bullets
between its links.

- **Decided: a list in a `nav` has no bullets and no indent,** by one rule for a site with a `nav`. The canvas, which never drew the bullets, now
  leaves out the indent too.
- **Any other list keeps both.** Safari stops calling a list a list to VoiceOver when its bullets are gone, but not in a `nav`. A setting for other
  lists, such as a row of cards, would have to say so; nobody has met the need in a sample yet.
- **The link of the page a person is on is bold,** where `aria-current` says so to a screen reader, unless the designer gave it a weight. Every
  sample made it so by hand, which is a difference between pages, so none of them could share its header (§40).
- A padding the designer gives the list wins, as it did over the indent.

## 44. A field that says what its text must look like (issue #217, WC-45, built 2026-12-26)

People paste things into forms: a key, an address, a payment's number. A flow could say how long the text may be, and nothing else, so a wrong one was kept and found out later by
whoever used it (§39.9, gap 18). For the marketplace's escrow later is too late.

- **Decided: four plain questions, and no pattern.** A field of a `validate` node may have `looks`: what it may begin with (`starts`), the only characters it may hold (`letters`: digits, hex, plain or
  base64), the fewest characters (`min`), and what must not be in it (`without`). A regular expression could say more. It is also easy to get wrong, can't be read by most people who
  open the file, and a refusal could only say "doesn't match".
- **The refusal says what is wrong,** as every other does: "wallet must begin with 5", "key must hold only digits and the letters a to z". It never repeats what was sent.
- **Spaces and line ends around the text are taken off first,** since a paste often brings them.
- **Only where a form is checked.** A collection's field, a page's input or a message can't have it, so there is one place that refuses and one set of words.
- An older build would drop it, so a file with one says version 3.

**Open:** the editor keeps it and can't set it yet; the file and an agent's tools can. The browser isn't told, so the refusal comes from the server and not before the form is sent.

## 45. Roles that one person can't have together (issue #217, WC-46, built 2026-12-26)

Some jobs are only worth something when two people do them: who runs a market and who settles its quarrels (§41.1), who pays a bill and who approves it. A site could name both roles, and nothing kept one
account from having both. `serve --owner` even gave them both.

- **Decided: the site says which roles are kept apart.** `"rolesApart": [{"role": "mediator", "notWith": ["keeper"]}]` means that nobody has `mediator` while they have `keeper`. It names the one that goes, so the
  person who runs the site isn't locked out of it by mistake. Two roles that each name the other both go.
- **It is asked at every request,** where the roles of whoever is signed in are read. So it holds for every page, flow, list and row, whatever road the roles came by: a grant, a code to sign up with,
  `--owner`, or a data folder from before the rule.
- **The roads say so too.** `people grant` and `people add` refuse, and name the role to take away first. An owner gets every role but the ones kept apart, and loses one they had.
- **It is about accounts, not people.** Someone with two accounts is two people here. A site that uses this says so where it matters, as the marketplace does.
- `keepRoleApart` sets it. A role can't be removed while a rule names it, so none is emptied without a word. A file with a rule says version 3, since an older build would drop it.

**Open:** the editor keeps a rule and can't set one yet; the file and an agent's tools can.

## 46. How words are set, in the window (issue #217, WC-47, built 2026-12-27)

The site file has held a weight, a line height, letter spacing and capitals since WC-15, and the window set none of them. Which side a text stands
against, no file could say.

- **Decided: `align` on a style,** one of `start`, `center` and `end`, written as `text-align` and inherited as CSS inherits it. The start and the end go by the
  way the page is read, so nothing says left or right. The importer reads `left` as the start and `right` as the end: WebCraft writes no `dir`, so every
  page it exports is read from the left. **`justify` isn't held.** The uneven gaps it makes between words are hard to read for some people with
  dyslexia (WCAG 1.4.8), and the importer says that it left one out.
- **A file with it is version 3,** since an older build would drop it without a word.
- **Properties has a Text style group:** the font (one of the site's), the weight, the line height, the letter spacing, capitals and the side. Each starts at
  "Same as around it", which is what a style with nothing in it means. Making a font is still the file's.
- **The canvas shows all but the font.** `webcraft_preview::Words` says how an element's words are set, by its style, by what a browser gives its tag, or by what is
  around it, and the boxes are measured with it. Before, the canvas drew every text with one line height and one weight, whatever the file said.
  - **Bold is the letters drawn twice,** a little apart, since egui has one weight. Headings and header cells are bold, as browsers draw them.
  - A header cell and a table's caption stand in the middle, as a button's words do. A header cell in something that is given a side other than the start has that
    side.
  - Text being typed on the canvas is shown as typed, without the capitals.

## 47. What visitors write and send: formatted text and pictures (issue #217, WC-48, designed 2026-12-28 by C)

A visitor to a site could send words and nothing else (§39.9, gap 11; §39.10, row 14). Two things are added: text that a person formats, and pictures that a person sends. Both come from anyone at all,
so this section starts from what a stranger may try. Both work with no script.

### 47.1 Decided: formatted text (WC-48a)

- **It is Markdown, and the element that shows it is the one there is (§34).** A Markdown element may take its text from a row: `{"type": "markdown", "value": {"from": "words"}}`, by the names a hole has,
  as a field of a form starts from one (`from`). The row keeps what was typed, so it is a long text like any other: it can be changed, searched and given back as it was. Whoever designs the site
  chooses where it is formatted and where it is plain.
- **`serve` writes it with the one writer there is.** `craft-markdown` reads it, the elements come from a fixed list, and every word and address is escaped as any value is. Raw HTML is never read as HTML.
- **A visitor may say less than the designer:**

| What they write | What the page gets |
|---|---|
| A heading | One under the page's own: the first is a level below the last heading before it, a deeper one is a level below that, and none is past 6. So nobody writes a second `h1` or skips a level |
| A link | One if it leads to an `http` or `https` address or to a path on the site. Any other is its words: no `javascript:`, `data:`, `mailto:` or `//elsewhere` |
| A link to another site | One that says which: "our notes (example.org)", unless its words are that site's name or the whole address. The host is the one a browser reads, so nothing that a visitor puts in the words or the address passes one site off as another. It carries `rel="nofollow ugc"`: the site doesn't vouch for it, and spam earns nothing |
| A picture | Its words, as in any Markdown element. Pictures come by §47.2, since one from elsewhere would tell that other site who reads the page |
| Marks that turn letters round (U+202A to U+202E, U+2066 to U+2069) | Nothing: they make one address look like another |
| A text that would come to much more than itself | The text as it was typed. An address is written once and can be linked to from everywhere, and a row of a table can leave its cells out, so 10,000 characters could come to 20 MB |

- **No word is wider than a phone,** and a quote is seen to be one. The element's box carries `data-written`, whose rules break long words, wrap lines of code and draw a line
  beside a quote.
- **What it costs the server.** The longest text is the field's `max`, which the designer sets. No text comes to more than 16 times itself and 64 KiB. Reading can take long and come to nothing, so each byte
  read counts as four towards `pages.bytes` (§38), and a page of many stops there with a "More" link.
- **Not in a table's caption or header cell,** where a designer's Markdown may stand: a visitor may write a heading or a table.
- An older build would drop `from`, so a file with one says version 4.

**Open:** a feed's summary shows the marks as typed. Nobody sees how it will look before it is sent; the blog's drafts do that for its writers.

### 47.2 Decided: pictures (WC-48b)

- **A picture is a field's kind,** `{"type": "picture", "side": 1600}`, sent by an `input` of the kind `picture` (a file field) and shown by an image whose source is the row's (`hole:photo`). `side` is the most
  pixels its longer side is kept with, if the designer sets one; when one flow puts a picture in several fields, the least of theirs. A form with such a field is sent as `multipart/form-data`, the one way
  a browser sends a file without a script. It goes from a form into a row, or into a `seal` node first (§47.3), and nowhere else: no request, message, JSON answer, list or component carries one, and nothing is found, ordered or compared by one.
- **What is kept is never the file that was sent.** `serve` reads the picture to its pixels and writes a new file from them, and only that is kept. So a file that isn't a picture is refused whatever it is called, a
  page or program hidden in one is gone, and so is everything a camera adds: the place, the time, the phone. The way up that a camera notes is applied first. The file's name is never read.
- **JPEG, PNG and WebP,** which are what browsers send, by the readers in the lockfile, all in Rust. A JPEG with more than a hundred scans, or sixteen where it doesn't go from coarse to fine, is refused before it is opened: a small file can hold a million, each of which costs
  a reader as much as a picture. Any other is refused, in words that say which are taken. What is written is a JPEG, or a PNG for one that is clear in
  places or was a drawing: a PNG that takes no more than a byte a pixel.
- **Cheap things first.** The order is: the gate for whoever sends it and the limit on posts, the size of the request, every other field of the form, the size in pixels that the file itself declares, and only then
  the pixels. A picture is opened on a thread of its own, so nothing else waits for it.
- **The operator's limits (§38), in `limits.toml`:**

| Key | Without the file | What it holds back |
|---|---|---|
| `pictures.bytes` | 20 MiB | One request with pictures, and one picture as it is kept |
| `pictures.pixels` | 50 million | A small file that opens to an enormous picture. Opening one takes four to twelve bytes of memory a pixel |
| `pictures.seconds` | 60 | A request that never ends |
| `pictures.arriving` | 16 | Memory and places taken by many at once: up to this many times `pictures.bytes`, 320 MiB. One more is asked to come back in a moment; no other request waits for it. So sixteen who send slowly on purpose keep others from sending pictures, and from nothing else |
| `pictures.opening` | 1 | Pixels of many pictures in memory at once |
| `pictures.kept_bytes` | 10 GiB | A full disk. Past it no picture is taken, the row it came with isn't kept either, and the log says why |

- **Pictures are kept in the site's database,** in a table of their own (`_pictures`) beside the rows, so a row and its picture are saved together or not at all, and a backup is still one file. The bytes stand apart, 64 KiB to a row, and are read as
  they are sent, so someone who asks for a picture on many connections and reads none of them makes the server hold a piece or two of each. Triggers take a picture away, in the same transaction, when no row names it any more: its row went, or got another. Nothing is left behind in a folder.
- **Who may see one is who may see its row.** Its address is `/_webcraft/pictures/<id>`, with an id nobody can guess, and each time it is asked for, `serve` finds the rows that name it and judges `shownTo` for
  whoever asks. Without such a row, or for anyone else, there is nothing at that address, in the same words. One for anyone is asked about again each time a page shows it, so one that is taken away is gone. One
  that isn't is kept by no cache.
- **Nobody can name a picture they didn't send.** A request's words are never read as a picture's id, so a row can't be made to show another's.
- **Who may change or remove one** is who may change its row, by the site's own flows. A browser can't show in a form the file a row already has, so an `update` whose file field was left empty leaves the picture as
  it is; an empty literal, behind a button of its own, takes it away.
- **What the operator can read:** a picture in the database, as any value that isn't sealed. One that is meant for certain people is sealed (§47.3). A site that asks for one and doesn't seal it must say so on the page.
- **An image still can't be without words** (§7). They may take values of the same row: `{title}: {photo_shows}`. So a form that takes a picture asks what it shows, and without an answer there is still the title.
- **Where there is no picture, there is no image,** and no `figure` that holds one, with whatever else stands in it. A page says how wide and how high each picture is, so nothing moves when it comes, and each
  comes when its reader is near it.

**Open:** HEIC, which phones keep photos in. An iPhone sends a JPEG instead, since the field asks for one; some Android phones don't, and are told what is taken. The colours of a photo made for a wide-gamut screen
come out a little paler, since its colour profile goes with the rest. A sender sees no picture before they send it. One picture a field.

### 47.3 Decided: sealed pictures (WC-48c)

This section is in Simplified Technical English (ASD-STE100), as Nova asked for documents on 2026-12-30.

Some photos are for certain people only: a tip, a medical photo, a photo of an injury at work. The operator of the server must not be able to open them. This function uses the keys, the rules and the limits of §27.

**How it works**

- A `seal` node accepts a picture. The node gives it back as an output with the same name as the field. The kind of the output is `sealedPicture`.
- Only this output can go into a `sealedPicture` field of a collection. It cannot go into a message, a request, a component or an image.
- The node seals the words together, in the output `sealed`. In those words, the text for the picture says only that there is a picture.
- The form uses no script. Thus the server receives the photo in the clear. In memory, the server makes a new picture from the pixels (§47.2). This removes the location, the time and the camera data.
- Then the server encrypts the new picture. The server writes to the disk only after that. It never writes the photo that the visitor sent, or the new picture, without encryption.
- If a visitor changes a row and selects no photo, the row keeps its sealed photo.

**Who can see a sealed photo**

| Person | Result |
|---|---|
| The operator, from the database, the data folder or a backup | Cannot open it |
| A person who copies the disk, or who breaks into the server after the photo arrives | Cannot open it |
| A person who controls the server, or changes its program, when the photo arrives | **Can see the photo as it arrives** |
| A person who can read a reverse proxy in front of the server, or the files of that proxy | **Can see the photo, if the proxy keeps or reads the request** |
| A person who can read the memory, the swap space or a crash dump of the server | **Can see the photo, if it is still there** |
| A person who can read the page but has no key | Can save the locked file. Cannot open it |
| A person who has a key and its passphrase | Can open all photos that are sealed to that key |

**What the operator can still see**

- There is a photo, and the row that it belongs to.
- The approximate time when the photo arrived.
- The identifiers of the keys that can open it.
- The size, as the next power of two from 64 KiB. The server adds zero bytes after the end of the picture. JPEG and PNG files contain their own end mark, so programs ignore these bytes.
- The network address of the visitor, unless the visitor uses Tor.

**Why the browser of the visitor does not encrypt the photo**

- Encryption in the browser needs a script. The onion profile does not permit scripts.
- The script comes from the same server. A person who controls the server can change the script.
- The server could not remove the location from a photo that it cannot read.
- A visitor who needs more protection can encrypt the photo to the public key and send it by a different method.

**The file**

- The file is a binary OpenPGP message. Its name is `photo-<row id>.gpg`. GnuPG opens it: `gpg --output photo.jpg --decrypt photo-….gpg`.
- A page shows it as a link, from a hole with the name of the field. A link element whose address is the field can have different words.
- The address is `/_webcraft/pictures/<id>.gpg`. The server applies `shownTo` as it does for all pictures. The browser saves the file and does not show it.

**Protection against errors**

- The end `.gpg` is part of the identifier of a sealed picture. The database column for each kind refuses an identifier of the other kind.
- A change of a field between `picture` and `sealedPicture` needs a new data folder, as each change of a collection does. The old folder keeps its pictures without encryption. The operator must destroy it.
- If no key is usable, the server refuses the form and keeps nothing (§27.3).
- The server seals at most `pictures.opening` pictures at the same time. These places are separate from the places for opening pictures. Thus large photos on one form do not stop another form that seals.
- "Seal what this form sends" also seals the pictures of the form.
- `seal_faults` refuses a flow that seals a picture and also stores it. It also refuses a flow that seals a picture from a row.

**Limits**

- A reverse proxy in front of the server can write the photo to its own disk before the server gets it. nginx does this by default for a request that is larger than its buffer (8 or 16 KiB). The guide tells the operator which setting stops this. The onion profile uses no reverse proxy.
- The server holds the photo in memory for a short time. The server does not erase that memory. The operator must encrypt the swap space and stop crash dumps.
- The seal does not show who sealed a file. It also does not show that a photo and the words in the same row belong together. A person who controls the database can move a photo to a different row.
- A photo is much larger than words. A person who monitors the connection of the visitor can match it to a new tip more easily. Tor does not prevent this.
- A parcel for WebCraft Offline (§28) does not carry a sealed picture. Save the file from the page and open it with GnuPG.
- Each person who has the public key can seal a file to it. A server that an attacker controls can put a dangerous file in the place of a photo. Open the files on a computer that has no other use.
- Sealing does not change what the photo shows. The pixels can also identify a camera. The sample tells the visitor this.
- A form in a split site (§22) cannot send a picture to a different service.

### 47.4 Slices

- **WC-48a, formatted text,** used in the blog. **Built** (2026-12-28).
- **WC-48b, pictures,** used in the marketplace. **Built** (2026-12-28).
- **WC-48c, sealed pictures,** used in the tipline. **Built** (2026-12-28).
- **WC-48d, sealed pictures in a parcel,** for the offline machine. Not started.

## 48. Parts for sign-in, recovery codes, sealed forms and the canary (WC-36, designed 2026-12-30 by C)

This section is in Simplified Technical English (ASD-STE100).

`serve` already does the work for sign-in (§20, §21.3), sealing (§27) and the canary (§21.1). But a designer cannot put these functions on a page. The forms for a local account are on plain pages
that `serve` writes. The list of sessions does not exist. A visitor cannot see that a form is sealed. This section gives a rated catalogue part for each function.

### 48.1 Decided: `serve` draws the part

- **A part is one element, `Tag::Served { part }`.** It holds nothing. `serve` writes its content for each request, as it does for a month grid (§36.4). A designer selects the position, the width, the
  colours and the words around it.
- **The designer cannot change the fields or the words in the part.** There are two reasons:
  - A password field is not in the model, and must not be. A design comes from files that people send, and agents can change it. If a page could hold a password field, a design could send passwords to
    a flow. With a fixed part, only `serve` can read what a person types there.
  - The words tell a person what the part protects. A design must not be able to change them into a promise that is not true.
- **One writer.** `webcraft_export::served` changes data (sentences, fields, errors, a code) into HTML. The pages under `/_webcraft/auth/`, the parts on a page and the fixture of the rating run all use it.
  It escapes each value.
- **The checks and the cryptography stay in `serve`.** The writer gets only the result. A part has no script.
- **A page with a part needs `serve`,** as each page that shows data does. The plain export says so in its report.
- **Rules of the model:**
  - A page has each part one time at most. Thus the identifiers of its fields are unique.
  - A part is not in a form, a link, a button or a repeat, and not on an item page. It is not in a `details`: the page comes back with the box closed, and the recovery code would be out of sight.
  - A page with a part that takes a password or a code holds no code island and no page code. A script on that page could read what a person types.
    This rule does not stop code on a different page of the site, or a style island of the whole site: both can read or change what a person sees. `doesNotProtect` says so.
  - A page with `signIn` or `signUp` is for anyone. A person who must sign in first cannot get to a page that is for signed-in people only.
  - A part that needs an account needs a way to sign in. This is a problem that stops the export, as it is for the sign-out button. It does not stop an edit.
- **Agents can add a part.** On a site that seals something, a part counts as a form (§27.3): only the designer can add, change, move or remove it.

### 48.2 Decided: how a form comes back

- The part sends its form to the same address as the plain page (`/_webcraft/auth/local/…`), with the name of its page. If there is an error, `serve` draws that page again, with the error in the part.
  `serve` looks for the name in the list of its pages. It never uses the name as an address. Before it draws the page, it applies the access rule of the page.
- `next` follows `safe_next` (§20.1), as before.
- **If a page of the site has the part `signIn`, `serve` sends people to that page** and not to its own plain page. This is also true for the links between parts ("Make an account"). If two pages have the
  part, `serve` uses the first.
- `signIn` shows the local form and a link for each other provider. A site can have one, the other or both.

### 48.3 Decided: the rules for people

| Subject | Rule |
|---|---|
| A code (recovery, invitation, one-time) | One field. Never one box for each character. Paste works, with or without spaces and hyphens, in capital or small letters |
| Passwords | `autocomplete` has the correct value, so a password manager can fill the field. Paste always works. There is no puzzle and no memory test (WCAG 3.3.8) |
| Time | The form does not stop working while a person types. The token of the form is valid for ten minutes after the page was loaded. If it is too old, `serve` draws the form again, with a new token and with what the person typed. The person sends it again (WCAG 2.2.1) |
| Errors | `serve` finds all errors in one pass. Each error is a sentence that says what to do. It is next to its field (`aria-describedby`, `aria-invalid`), and the first wrong field gets the focus (`autofocus`, no script). The title of the page starts with "Error:" |
| What the person typed | The name and the code stay in their fields. A password does not: a page must never contain a password. The error says to type it again |
| A code that a person must keep | Six groups of four characters. The code is in one read-only field, so the Tab key selects all of it and one copy takes it. A link saves it as a text file. A list gives each group and each character, for a screen reader or for a person who writes it down. The alphabet has no I, L, O or U. The text says that a round character is always zero |
| A fingerprint | Groups of four characters, in the same kind of field and list |
| State | Always in words. Never by colour or shape only |

### 48.4 Decided: what a part protects

A rating (§15) says that all people can use a part and that the part contacts nobody. It does not say that the cryptography is correct. Thus each part of this section has three more sentences in `entry.json`:

- `protects`: what the part protects, and from whom;
- `doesNotProtect`: what it does not protect;
- `evidence`: what stands behind the first two. It names the tests and the date of the review. It also says that no external expert has examined the part, until one has.

The sentences are in words only. There is no digit, letter, colour or symbol, so they do not look like a third grade. A person reads them in the details of the part in Insert and in Properties, and in `webcraft-cli rating`.
Agents get them from `list_widgets`. A test fails if an entry for a `Served` part does not have all three, or if a test file that `evidence` names does not exist.

**The S digit of the account parts is 2, and this is correct.** The sign-in uses two cookies, which tell one reader from another. S3 does not permit that (§15.2). The ladder does not change for this. The letter `D`
shows that something is stored, and the line about visitors' data says that only this site gets it.

### 48.5 The parts of the first group

| Part | What it shows | Pattern | Protects | Does not protect |
|---|---|---|---|---|
| `signIn` | The local form, and a link for each other provider | `form` | Passwords in a stolen database: only an Argon2id hash is kept. Guessing: after five wrong tries for a name, the next tries must wait | From a person who controls the server, from the designer's own code or styles, or from a copy of the page at a different address. A weak password in a stolen database. A person who knows your name can make you wait |
| `signUp` | Name, password two times, and a code if the site asks for one. Then the recovery code | `form` | As above. The site asks for no email address or telephone number | As above. If you lose the password and the code, nobody can give the account back |
| `recover` | Name, recovery code, new password. Then the new recovery code | `form` | The account when you forget the password. The server keeps only a hash of the code | From a person who has your code |
| `password` | The password now, and the new one two times. Then a new recovery code | `form` | Ends all other sessions and the old recovery code: a person who had the old password could have made one | From a person who controls your device |
| `recoveryCode` | A form that asks for the password. Then a new recovery code, one time | `form` | Makes the old code useless | From a person who has your password |
| `sessions` | Each place where you are signed in: the day it started, the day of its last use, the provider and which one is this one. A button ends one, and a button ends all others | `list` | Lets you end a session on a lost device | It cannot say which device a session is on. The site does not record that |
| `sealed`, `sealedKeys` | That what the form sends is sealed, how many keys open it, and until when. `sealedKeys` shows the fingerprints too. If no key can be used, that the form is closed | `note` | What you send, on the disk and in each backup (§27.2) | From a person who controls the server when you send it |
| `canary` | When the operator signed the canary, how many days ago, if that is too old, if the signature is correct, and a link to the file | `note` | Shows that the operator's key signed a recent statement | The same server says so. Get the file and the key, and examine the signature yourself |

**Faults of the first forms, corrected in WC-36a** after a separate review:

- `closed` and `invite` sites said "That name is taken" to a person without a code. Thus a person could find which names exist. `serve` examines the code first, before the password is hashed.
- Two requests with one recovery code at the same time could both succeed. The change is now one statement that names the old password and the old code, in one transaction with the end of the sessions.
- Many guesses at the same time were all examined before the first one was counted. A try is now counted before the password is examined, and a correct password removes the count.
- The wait after wrong tries also stopped a correct recovery code. It does not now: the code has 120 random bits.
- If a person pushes the button two times, the browser shows the second answer. The recovery code of a form comes from a key that `serve` makes at start and from the token of the form (HMAC-SHA-256). Thus the second
  answer shows the same code as the first. Only a browser that has the token, with the correct password, gets it.
- A sign-in with the old password could finish just after a recovery and keep its session. `serve` now examines the password again after it makes the session.
- The limit of four hashes at one time applied to requests, not to the work. A browser that closed the connection removed the limit.
- The roles of an invitation code are given in the same transaction as the account.
- A new sign-in ends the session that the browser had.

**A person who is signed in (WC-36b).** `password` and `recoveryCode` ask for the password, because an open session is not sufficient. A code that a person asks for comes from the key of `serve`, the token of the form and the
minute: two presses of the button give one code, and the same browser gets a different code a minute later. A person from a different provider gets no password field here. `leads` can send a person to a page for
signed-in people for these two parts only.

The count of wrong tries is in memory only, so a restart of `serve` removes it.

**A session has no device name.** `serve` does not keep the network address or the name of the browser, and this design does not change that. A list that says "Firefox on Linux, Savannah" needs a record of where each
person was. The days are sufficient to find a session that you did not start. A name that the person writes is a possible later addition.

**The list asks for no password (WC-36c).** A person who fears that a device is stolen must be able to sign out there quickly, and to sign out gives nobody anything. A form names a session with a hash of the token of the form
and of the session. `serve` looks for it only in the sessions of the person who asks. A person can be signed in at 100 places. After that, `serve` signs out the one that was used longest ago (`sign_in.sessions` in `limits.toml`).

**The part finds the list itself (WC-36d).** The design had `sealedTo { list, fingerprints }`. The part now has no list to select: it looks at the forms of its page and at the flows that they start. Thus a designer cannot
select a wrong list, and the part cannot say something that is not correct. The check and the export refuse the part on a page:

- with no form;
- with a form that no flow seals, also a search form;
- with a form that sends a field that is not sealed (the message gives the name of the field);
- with forms that are sealed to two different lists;
- with a form whose flow makes a choice (`If`, `ForEach`) before it seals, or by a value that it seals: the result of the choice can show what a person sent, and one way could keep it with no key;
- with a form whose flow keeps or sends who the person is (`person.…`) and does not seal it;
- with a part for a password, because its form is not sealed;
- with code (an island or page code), because code can read the words while a person writes them.

`serve` reads the keys at each request. A process that does not seal to the list, on a site with services, says nothing about the number of keys. This part sets no cookie.

**A fingerprint can identify a person.** A public key often has a name and an address on a key server. Thus the fingerprints are a different part, `sealedKeys`. Its line "Doesn't protect" gives this reason in the
editor and in the catalogue. The names and addresses in a key never go on the page.

**A canary that is gone is news (WC-36e).** If there is no file, the part says so and tells the reader to ask the operator why. It does not stay empty: an operator who can no longer sign may be able to remove only the file.
The part does not say what is in the statement, because `serve` examines the signature and not the words. If there is no key to examine the file with, the part says that. `serve` now examines the signature each time it looks at the files (one time each minute at most), not only when a file changes. Thus a signature that has an end
is no longer correct after that end. A signature with a date more than 10 minutes after the time of the server is not correct: its age would be zero until that day.

### 48.6 Without script, and passkeys

All parts of the first group work with no script, and under the onion profile. A passkey needs the script interface of the browser, so it is not in this group. When it comes, it is an addition to the password and the
recovery code, never a replacement. A person with no script uses those two.

### 48.7 Slices, in order

- **WC-36a:** `Tag::Served`, the writer, the three sentences, `signIn` and `signUp`.
- **WC-36b:** `recover`, `password` and `recoveryCode`.
- **WC-36c:** `sessions`.
- **WC-36d:** `sealed` and `sealedKeys`, and the sealed form in the tipline sample.
- **WC-36e:** `canary`.
- **Later:** a passkey, a one-time code, the comparison of a fingerprint, a public key to give to people, the check of a signed file, "leave for good", and what a site asks for and keeps.

A second person or agent, who did not write the code, reads each slice before its merge.
