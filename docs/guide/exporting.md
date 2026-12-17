# Exporting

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

**Markdown pages (Eleventy, Jekyll, Hugo and Zola).** A page whose own content is one Markdown text element is written as
Markdown, as you wrote it, instead of HTML. This happens even when the element sits inside elements that each hold only the
next, such as a `main`: those go in a small layout of their own around the Markdown.

| `--target` | The page | The layout around it |
|---|---|---|
| `jekyll` | `<page>.md`, with `render_with_liquid: false` | `_layouts/markdown.html` |
| `eleventy` | `<page>.md`, with `templateEngineOverride: md` | `_includes/layouts/markdown.njk` |
| `hugo` | `content/<page>.md` | `layouts/_default/markdown.html`; `hugo.toml` turns off Goldmark's typographer and linkify |
| `zola` | the text of `content/<page>.md`, after its front matter | the page's template draws `{{ page.content \| safe }}` |

Jekyll and Eleventy run their template language over Markdown pages; the front matter above turns it off, so `{{` in your text
stays text. This only happens when the Markdown means the same to the generator's own Markdown as to WebCraft's. It must have
no raw HTML (`<`), no `{` or `}`, no `$$`, no footnotes (`[^`) and no script address. For Zola, every link must also be a full
address (`https://…`, `mailto:…`) or a `#` fragment, since Zola moves each page into a folder of its own. Otherwise the page is
written as HTML, as every other page is.

Opening one of these folders reads its Markdown pages back the same way: the text becomes one Markdown text element where the
layout or template puts the content. A Jekyll or Eleventy Markdown file with no front matter, such as a `README.md`, isn't a
page; Hugo shows one in its default template, so it is. Markdown that isn't plain, as above, is skipped, and the report says
why.

Part names come from the layer names (`Site header` becomes `site-header`, `SiteHeader` in Astro).

#### Into an existing project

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

#### Components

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


#### Utility classes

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
