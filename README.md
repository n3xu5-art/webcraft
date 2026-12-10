# WebCraft

A visual web design app: you draw pages and get plain, semantic, responsive, accessible HTML and
CSS files that you own and can host anywhere.

**Status:** early. There is no editor yet. What exists is the site model and the exporter: a
site of pages made of real HTML elements (header, nav, main, sections, headings, lists, links,
buttons, images with alt text), laid out in rows, columns and grids that reflow, with breakpoints
from small screens up, written out as one HTML file per page and one stylesheet. See
`crates/export/tests/golden/` for what it writes today.

This is a candidate for the ArtCraft suite, built to its house rules (`AGENTS.md`). The plan is in
`docs/design.md`; the work, as small briefs, is in `docs/gaps.md`.

```sh
cargo xtask ci      # the gate: format, lints, tests
cargo run -p webcraft           # the editor window (binary: webcraft)
cargo run -p webcraft-cli -- --help
```

## Scripts and agents

`webcraft-cli` does from a shell what the editor does, so scripts, CI and agents can too:

```sh
webcraft-cli export site.webcraft out/            # HTML and CSS files
webcraft-cli export --target hugo site.webcraft out/   # or eleventy, jekyll, astro, askama, react, solid, vue, svelte, web-components
webcraft-cli check site.webcraft [--json] [--strict]   # problems; --strict exits 1 when there are any
webcraft-cli apply site.webcraft commands.json [--out changed.webcraft] [--page about]
webcraft-cli import ./dist site.webcraft [--json]  # a folder of .html files and a style.css
webcraft-cli schema command                         # or: schema file
```

`apply` reads an array of edit commands and applies them in order, all or nothing: the first command
the document refuses is printed with its index and nothing is written. Element paths are child
indices from the page body down, on the first page unless `--page` names another by its slug. A
command is JSON tagged by `command`:

```json
[
  {"command": "setText", "path": [1, 0], "text": "A new title", "group": null},
  {"command": "editSite", "name": "My site", "lang": "en-GB"},
  {"command": "addBreakpoint", "breakpoint": {"id": "huge", "minWidth": 1400}},
  {"command": "setWidth", "path": [1, 2], "length": {"type": "max", "value": 640}}
]
```

The formats are published as JSON Schema (draft 2020-12) in `docs/schema/`:
`webcraft-command.schema.json` (one command) and `webcraft-file.schema.json` (a `.webcraft` file).
A schema says what to write; a command or file that matches it can still be refused, by the same
checks the editor makes.

### Serving a site, and watching it

`webcraft-cli serve <site.webcraft> [--listen ADDR] [--data DIR]` serves a site's pages and runs its backend flows. Add
`--status 127.0.0.1:8081` to open a second listener that answers `GET /.well-known/webcraft-status` with counts as JSON (flow runs
and failures, rows per collection, the outbox, posts refused by the rate limit) and nothing else. It is off unless given, has no
password, and an address beyond this machine needs `--status-public`. The shape is `docs/status.schema.json`; `docs/status.md`
says what is in it and what never is.

**As a Tor onion service.** A site with the onion profile (Site settings, Profile) is served only with `--onion`, and `--onion` is
refused for any other site, so the two always go together. `--listen` and `--status` must be loopback, and `--status-public` and
`--public-url` are refused. Tor must be told `HiddenServiceExportCircuitID haproxy`: it then starts every connection with a PROXY
protocol version 1 line (one text line) whose source address carries the circuit's id, and `serve` closes, sending nothing, a
connection that doesn't begin with exactly that line (at most 107 bytes, read within 5 seconds). Posts are limited per circuit, since
every visitor reaches the server from Tor's own address; the circuit id lives only in the limiter's memory, only while its bucket isn't
full, and is never logged, and no address is kept. Answers carry the onion page policy, `Referrer-Policy: no-referrer`,
`X-Frame-Options: DENY` and `Cross-Origin-Opener-Policy: same-origin`, and no `Server` header. `webcraft-cli serve site.webcraft --onion
--print-torrc /var/lib/tor/my-site` prints the `torrc` lines to add (each with a comment; proof of work needs Tor 0.4.8) and starts
nothing. The signed canary and mirrors list (WC-25c) and local accounts (WC-25d) come later.

A site with sign-in providers needs one more thing: `--public-url https://example.org`, the address people reach it at, where providers
send them back (it can be left out on a loopback `--listen` address, which then stands for itself, and it is `https` unless it is
loopback). Each provider's client id and secret are read from the environment as `WEBCRAFT_AUTH_<ID>_CLIENT_ID` and
`WEBCRAFT_AUTH_<ID>_SECRET`, with the provider's id in capitals, and the site file never holds them.

Who has which role is kept with the people, in the data folder's `site.db`, and is read at every request, so a change is seen by the
next one. `webcraft-cli people <site.webcraft> --data DIR list` prints each person as an opaque id, a name, the provider's id and
their roles (never the `sub` or the issuer's address; `--json` gives the same as JSON). `grant <ID> <ROLE>` and `revoke <ID> <ROLE>` take
one of the site's roles and an id as `list` printed it, or its first 8 or more characters when they name one person. `forget <ID>`
deletes the person and their sessions; rows they wrote keep the id, which then names no one. These work with no server running; if one
is, a command waits up to 5 seconds for the file. To start a new site with someone able to moderate, add `--owner <provider-id>:<sub>`
to `serve`: that person is given every role of the site at start, or at their first sign-in if they haven't signed in yet. A `Store`
node can wire `person.id` into a `person` field to keep who wrote a row.

**Accounts on the site itself.** A site whose sign-in provider is the `local` kind keeps names and passwords in `site.db`, with no email
(a person who loses both their password and their recovery code loses the account), under `/_webcraft/auth/local/`. Who may make one is
the provider's `signUp` setting. `webcraft-cli people <site.webcraft> --data DIR add <NAME>` prints a code that lets that one name make
an account: it works once, for 7 days, and is the only way in on a `closed` site. `people ... invite` prints a code that works once for
any name, on a site whose sign-up is `invite`; it is refused on a closed site (use `add`) and on an open one (needs none). The codes are
shown once and only their SHA-256 is kept. A site has at most one local provider; the onion profile allows it.

**Messages between services.** A site that lists services (WC-26a) runs them all in the one `serve` process, each with its own database:
`--data DIR/services/<id>/site.db`, made from that service's own migration, instead of one `site.db` (a site with no services is one
service, `site`, with its `site.db` as before; the people and sessions of sign-in are in the front service's database, and
`webcraft-cli people` looks there). A `Send` node writes the message into its service's outbox in the same transaction as the flow that
sends it, so a flow that fails sends nothing. Then a dispatcher hands it to the flow that takes it, in that flow's transaction, which also
records the message's id in the receiving service's inbox: an id already there has run, so it is only cleared from the outbox. That is
delivery that is exactly once in effect, and is **not ordered**. A fault (a node fault, a busy database) is tried again after 1 s, 2 s,
4 s and so on up to 5 minutes, and after 7 days the message is dead; data that doesn't fit the receiving trigger's fields, or a message no
flow takes, is dead at once. At most 10,000 messages wait per service; past that the flow that sends fails ("the outbox of service X is
full") and nothing is dropped. `GET /.well-known/webcraft-status` (the status listener) has a `services` entry with each outbox's waiting,
oldest age and dead messages and each inbox's count. The dead stay in the table for you: `webcraft-cli messages <site.webcraft> --data DIR
list` prints each one's id, service, name, tries and reason (never its data, which may hold what a visitor sent), `retry <ID>` puts one
back with a fresh 7 days, and `drop <ID>` deletes it. They work with no server running, like `people`.

**Services apart.** `webcraft-cli serve site.webcraft --service orders --peer mail=https://mail.example.org` runs one service of the site on
its own, possibly on another machine: its request triggers, its message triggers, its database (`--data DIR/services/orders/site.db`),
its outbox and its dispatcher. Pages and files are served only by the front service, and a site with sign-in providers can only run its
front service apart (the people live there). `--peer <service-id>=<address>`, repeated, says where each other service is, and every
service this one sends a message to needs one (start is refused naming it, "mail has no --peer"). An address is `https://…`, or
`http://` on this machine (loopback; the only kind the onion profile allows, since an `.onion` peer needs Tor's SOCKS proxy, which serve can't use yet); any other is refused, and
a refusal never repeats the address. `WEBCRAFT_CLUSTER_KEY` must be set in the environment of every `--service` process, the same in
all of them: at least 32 random bytes in base64 (`openssl rand -base64 32`). It is read from the environment only, is never printed or
logged, and a start without it, or with a short one, is refused. Without `--service`, `serve` runs every service in the one process, as
before, with no key and no peers. A message for a service run elsewhere is POSTed to `<peer>/_webcraft/events` as a
[CloudEvent](https://cloudevents.io) (structured mode, `application/cloudevents+json`, `specversion` 1.0, `type`
`webcraft.message.<name>`, `source` `/services/<sender>`, `id` the outbox id, `data` the fields), with `X-WebCraft-Timestamp` (unix seconds)
and `X-WebCraft-Signature` (`v1=` and the hex of HMAC-SHA256 over `timestamp + "." + body`). A 2xx, or a 409 `{"seen": true}` (the peer ran
it before), is delivered; a 4xx other than 408, 409 or 429 is dead at once; anything else, or no answer, is tried again with the backoff
above. The receiver checks, in this order and refusing in a few words: the body (at most 64 KiB) and its content type (413, 415), the
timestamp (within 300 s of its own clock), the signature (in constant time), and only then reads the JSON: a CloudEvent 1.0 whose `type`
begins `webcraft.message.` and whose message this service takes (400 for a bad event or data, 404 for a message it doesn't take). A bad
signature and a bad timestamp get the same 401, and each counts against the sender's address in the rate limit; a good event doesn't.
Then it runs the flow exactly as in one process: 202, or 409 `{"seen": true}` for an id it has run, or 503 if it is busy and the sender
should try again. Any other system that speaks CloudEvents and holds the key can send to a service. The status gains, for each service,
`peers` (when each peer was last delivered to, how many tries failed and the last reason) and `refused` (events refused, by kind), and
the log gets one line when a peer starts failing and one when it answers again. Neither the key, a signature, a body nor a message's data
is in any log, status or answer. Mutual TLS and the editor come later (WC-26e).

**Inside a private network** (`--private-network`, WC-26d). Services in containers reach each other by name over plain http
(`--peer mail=http://mail:8080`), which the rule above refuses. `--private-network` (with `--service`) also allows `http://` to a host that
is a single DNS label with no dot (a container's or a Compose service's name), or to a private address: RFC 1918 (`10/8`, `172.16/12`,
`192.168/16`), RFC 4193 (`fc00::/7`) or loopback. A public name, a name with a dot and any other address are still refused, `https://` peers
are allowed with or without it, and every message stays signed and timestamped. It is a relaxation: without TLS, anyone who can read that
network can read the messages, so the flag says the operator keeps it private, and one line in the log says so at every start. It is
refused for a site with the onion profile. A site that lists services is exported with a `deploy/` folder for this: a `Containerfile`, a
`compose.yaml` (one service for each service, each with its own volume, `--peer` and `--private-network`; only the front service publishes a
port, on `127.0.0.1:8080`), an `.env.example` with every variable empty, and a `README.md` that says what to do and what is not done (no
TLS, no orchestrator files). A site with the onion profile gets none, and the export says why.

### An agent in your open window

`webcraft-cli mcp` serves [MCP](https://modelcontextprotocol.io) over stdio, so an AI agent can edit
the site you have open in the WebCraft window, the way the other Craft apps work with agents: every
change shows in the window, is said in its status line ("An agent: Added: Box (after Intro)") and is
one undo step like any change of yours. Add it to an MCP client as a command, with no port, token or
folder in its configuration:

```json
{"mcpServers": {"webcraft": {"command": "webcraft-cli", "args": ["mcp"]}}}
```

The tools (each says in its description what it changes; none takes a file path, and none can hand a site over, unlock a part or make anything live):

| Tool | What it does |
|---|---|
| `outline` | The site's pages, the open page, the selection, and a page's element tree with paths, tags, names and text excerpts. Reads only. |
| `get_element` | One element, as the site file holds it. Reads only. |
| `apply` | An array of the commands above, all or nothing; each is one undo step. Changes the site. |
| `undo` | Undoes the last change in the window. Changes the site. |
| `redo` | Redoes it. Changes the site. |
| `select` | Selects an element, opening its page first, so you see what the agent means. Moves the selection and the open page only. |
| `check` | The problems `check` finds, with pages and paths. Reads only. |
| `fits` | What the editor offers for the selection (or an element): where Insert would put each item, which moves work, which tags it can become, and why not. Reads only. |
| `page_html` | A page's HTML and the stylesheet as export writes them, from memory. Reads only; writes no file. |
| `review_notes` | The reader's notes you opened in the window (File, Open Notes…), each with a stable `note_id`, and what accepting it would do. Reads only; it opens no file. |
| `accept_note` | Accepts one proposal from `review_notes` (a blank's words, or a picture saved under `images/` and shown in its slot); one undo step. Changes the site. |
| `dismiss_note` | Puts one note away for the session. Changes nothing in the site. |
| `pages` | Every page's sections and elements, each with its path, name, kind, words and whether it may be changed. Reads only. |
| `find` | Elements whose visible words contain some text, on any page, ignoring case. Reads only. |
| `change_text` | An element's words, or a link's address. One undo step. Changes the site; a locked part refuses with a sentence. |
| `replace_picture` | Asks the person, in their window, to choose a new picture; you never name a file. Changes the picture only once they choose. |
| `add_section_like` | Copies an element right after itself and selects the copy. Changes the site. |
| `make_draft` | Makes a private draft on the host the person connected; the link comes with `publish_status`. Never the live site. |
| `ask_to_publish` | Shows the person "Claude asks: make draft N the live site?" and returns at once. Changes nothing itself; only their confirm button does. |
| `publish_status` | Whether the last question is waiting, approved or declined, what came of it, and the latest draft's link. Reads only. |
| `ask_to_put_back` | The same question for an older version. Changes nothing itself. |
| `versions` | The host's versions and their states. Reads only. |
| `site_guide` | The site guide (`SITE-GUIDE.md`) as text, also served as the resource `webcraft://site-guide`. Reads only. |
| `list_widgets` | The catalogue's widgets, each with its rating (a code like `AS54`: accessibility 0 to 5, security 0 to 4, `X` not rated, letters for facts), what it means in words and the day it was rated; `min: "AS32"` keeps those at or above it on both digits. Every digit is decided by checks a machine ran. Reads only. |
| `insert_widget` | Places a widget as Insert, Widget… does, so the document judges where it goes. Changes the site; a locked part refuses with a sentence, and anything that brings another party in is refused: those are added in the window. |
| `site_rating` | How the site rates: its code, the words, the part that sets each digit and each page's code. Reads only. |

Agents get in only while you allow it. Edit → Preferences… has *Let agents use this window*, off
until you turn it on, and what to do when WebCraft is closed: open it, or say that it is closed.
Where the suite's agents flag is on, the ArtCraft Launcher's *Let AI agents use Craft apps* switch
must name WebCraft as well. Turn either off and the next call is refused. While an agent has used the window lately its title says
*Agents connected*. The window listens on loopback only; the control token is in a file only you can
read, in WebCraft's settings folder, and nowhere else.

Opening, saving, exporting and importing files, and working without a window, wait for the suite's
shared folder lock (RFC-0015, `confine` in craft-libs): `webcraft-cli mcp --headless`, and a call
with no window, answer with one sentence saying so.

Licensed under either of MIT or Apache-2.0, at your option.
## Exporting for a framework

`webcraft-cli export --target <name> [--styles plain|tailwind] site.webcraft out/` (and File → Export…, which asks the format first,
then the folder) writes the site as a project for a template system instead of plain files. `html` is the
default and writes what it always has. Every target is built from the same pages as the plain export: the
elements every page starts and ends with (a header, a footer) become one layout with one partial each, each
page file holds only its own content, and `style.css` is the one stylesheet. Every target is set to build
`about.html`, not `about/`. Text and addresses that hold `{{`, `{%`, `{#`, `{` or `}` are written so the
template engine prints them as they are. WebCraft writes the templates; it does not run the tools, so you
install the one you use.

| `--target` | Writes | Build it |
|---|---|---|
| `eleventy` | `_includes/layouts/base.njk`, `_includes/parts/<part>.njk`, `<page>.html` with front matter, `style.css`, `eleventy.config.mjs` | `npx @11ty/eleventy` → `_site/` |
| `hugo` | `hugo.toml`, `layouts/_default/baseof.html` and `single.html`, `layouts/index.html`, `layouts/partials/<part>.html`, `content/_index.html` and `content/<page>.html`, `static/style.css` | `hugo` → `public/` |
| `jekyll` | `_config.yml`, `_layouts/default.html`, `_includes/<part>.html`, `<page>.html` with front matter, `style.css` | `jekyll build` → `_site/` |
| `astro` | `package.json`, `astro.config.mjs`, `src/layouts/Base.astro`, `src/components/<Part>.astro`, `src/pages/<page>.astro`, `public/style.css` | `npm install && npm run build` → `dist/` |
| `askama` | `templates/base.html`, `templates/parts/<part>.html`, `templates/<page>.html`, `static/style.css`, `README.md` naming the struct each page needs | the site's own Rust program renders the templates |

Part names come from the layer names (`Site header` becomes `site-header`, `SiteHeader` in Astro).

### Into an existing project

`webcraft-cli export --target react --into my-vite-app [--dry-run] site.webcraft` (and File → Export… → Next →
"Into an existing project") writes the files where that framework expects them, inside a project you already
have, and owns only what it writes. It keeps `.webcraft/manifest.json` in the project: each file it wrote and
the SHA-256 of what it wrote. Every export compares the project with that manifest first and shows the plan
(the editor shows it before writing, and asks you to confirm; `--dry-run` prints it and writes nothing):

| The file | What happens |
|---|---|
| doesn't exist | written |
| WebCraft wrote it and nobody has changed it | rewritten |
| WebCraft wrote it and you changed it | left alone; the new version is written beside it as `About.jsx.webcraft-new` |
| WebCraft never wrote it (your `package.json`, say) | left alone; the new version is beside it as `package.json.webcraft-new` |
| already holds exactly the new version | nothing is written (and a file of yours stays yours) |
| in the manifest, and this export no longer writes it | left where it is and reported; remove it yourself if you don't need it |

Nothing is ever deleted, no file whose hash doesn't match the manifest is overwritten, nothing is written outside
the project, and a symbolic link anywhere on a file's path (inside the project or out of it) is refused rather than
followed. A manifest that can't be read is an error that writes nothing, never a fresh start; move it away to start
again. Compare a `.webcraft-new` file with yours, merge what you want, and delete it; it is WebCraft's own, rewritten
by the next export if you leave it. Your changed file keeps being yours: to give it back to WebCraft, delete it.

### Components

Five more targets write the site as components instead of templates: one component for each part shared by
every page, a layout that places them around each page's own content, one component for each page, and the
one stylesheet. People mostly lift the components into their own apps, so the components are the product;
the small project around them shows they work. The four that build with [Vite](https://vite.dev) write a
`package.json` (`private`, with only the framework and the Vite plugin), a `vite.config.js` that builds one
HTML file per page (`about.html`, not `about/`) and an HTML file per page that mounts the page's component.
`npm install && npm run build` → `dist/`. Needs Node 20.19 or newer, as Vite does.

| `--target` | Writes | Notes |
|---|---|---|
| `react` | `src/components/<Part>.jsx`, `src/Layout.jsx` (`{children}`), `src/pages/<Page>.jsx`, `src/style.css`, the project | React 19; `class` is written `className` |
| `solid` | the same files for Solid | Solid 2 (`solid-js`, `@solidjs/web`, `@solidjs/vite-plugin`); `class` stays `class`; the layout reads `props.children` |
| `vue` | `src/components/<Part>.vue`, `src/Layout.vue` (`<slot />`), `src/pages/<Page>.vue`, `src/style.css`, the project | Vue 3.5; each template's top-level elements carry `v-pre`, so nothing in them is read as Vue syntax |
| `svelte` | `src/components/<Part>.svelte`, `src/Layout.svelte` (`{@render children?.()}`), `src/pages/<Page>.svelte`, `src/style.css`, the project | Svelte 5 |
| `web-components` | `components.js` (a custom element for each part and the layout, light DOM), `<page>.html`, `style.css` | no build: open the pages from any web server; a part named `header` becomes `wc-header` |

Text and addresses that hold `{`, `}`, `{{`, `` ` `` or `${` are written so each framework prints them as they
are: character references for braces in JSX and Svelte, `v-pre` in Vue, and escapes inside the template literal of a
Web Component. The files are plain: no state, events, props beyond the layout's children, routing or CSS-in-JS.

The component targets are checked by rendering them for real: `WEBCRAFT_BUILD_TARGETS=1 cargo test -p
webcraft-export --test components -- --ignored` installs each project with `npm`, runs `npm run build` for the
four Vite projects, renders every page's component with the framework's own server renderer (`react-dom/server`,
`@solidjs/web`, `@vue/server-renderer`, `svelte/server`), loads the Web Components in jsdom, and compares each
page's body with the plain export's. It needs `node`, `npm` and the network.


### Utility classes

Any target can be written with [Tailwind](https://tailwindcss.com)'s utility classes instead of WebCraft's
semantic classes and stylesheet: `webcraft-cli export --target html --styles tailwind site.webcraft out/`, or
File → Export… → "Utility classes". The pages are the same, element for element; only each
`class` attribute changes, from `class="site-header"` to `class="flex flex-col gap-3 p-4 wide:flex-row"`.
Where Tailwind has a utility that means the same, that is the class (`flex`, `justify-between`, `grid-cols-2`,
`w-full`, and `gap-4` or `p-4` when the value is a whole number of Tailwind's 4px spacing steps). Where it
has not, the value is arbitrary (`gap-[13px]`, `max-w-[640px]`, `grid-cols-[200px_minmax(0,1fr)]`,
`text-[1.5rem]`). Colours are `bg-brand` and `text-brand` from the theme, or `bg-[#1d2a3a]`. A breakpoint is a
variant named for it (`wide:flex-row`). A declaration with no utility at all is written as an arbitrary
property and listed as a warning; nothing is dropped.

The stylesheet becomes Tailwind's input (`@import "tailwindcss"`, an `@theme` with your colours and
breakpoints, your dark colours in a `prefers-color-scheme: dark` block, and WebCraft's base rules in
`@layer base` after Tailwind's own reset, which also puts back what that reset takes away: heading weights,
list markers, link underlines, inline images, table and button styles). What builds it:

| `--target` | Input | Build it |
|---|---|---|
| `html`, `eleventy`, `hugo`, `jekyll`, `askama`, `web-components` | `tailwind.css`, and a `package.json` with `tailwindcss` and `@tailwindcss/cli` | `npm install && npm run css` writes the `style.css` the pages link (`static/style.css` for Hugo and askama) |
| `astro` | `tailwind.css`, in its own `package.json` | `npm install && npm run build` runs `css` first |
| `react`, `solid`, `vue`, `svelte` | `src/style.css` itself, which the Vite plugin builds | `npm install && npm run build`; `package.json` and `vite.config.js` name `@tailwindcss/vite` |

Tailwind 4 is configured in CSS, so the project has no `tailwind.config.js`. Spacing steps are `rem` in Tailwind
and `px` in the plain export, so they are equal at the browser's default text size and differ if a person sets
another. Open Site Folder reads a folder like this through its `tailwind.css`, and reads pages styled with
Tailwind's classes by hand (with its default breakpoints `sm` to `2xl`); classes it has no setting for are
listed in the import report.

The utility classes are checked in a browser: `PATH=$HOME/.cache/webcraft-tools/bin:$PATH WEBCRAFT_BUILD_TARGETS=1
cargo test -p webcraft-export --test tailwind -- --ignored` builds the test site, a hostile site and a site
with dark colours with Tailwind, opens them and the plain export in Chromium (`/usr/bin/chromium`, through
`puppeteer-core`, installed into the test's own folder) and compares every element's computed layout, size,
colour and font values at the narrowest width and at each breakpoint, in light and dark mode. It needs `node`,
`npm`, Chromium and the network.


Each target is checked by building it with the real tool: `WEBCRAFT_BUILD_TARGETS=1 cargo test -p
webcraft-export --test targets -- --ignored` builds the test site and a site full of template syntax
with `eleventy`, `hugo`, `jekyll`, `npm` (Astro) and `cargo` (askama), whichever are on the `PATH`,
and compares every built page with the plain export. Last run 2026-11-20 with Eleventy 3.1.8,
Hugo 0.170.1, Jekyll 4.2.2, Astro 7 and askama 0.14: all five match.
