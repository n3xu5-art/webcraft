# Exporting

An export writes your site as files. You can write plain HTML and CSS, or a project for a template system or a framework.

- **In the editor:** choose File → Export…. It asks for the format first, and then for the folder.
- **In a shell:** `webcraft-cli export --target <name> [--styles plain|tailwind] site.webcraft out/`. If you give no target, it uses `html`.

WebCraft writes the files. It does not run the tools that build them. So you install the tool that you use.

All targets start from the same pages as the plain export:

- The elements that each page starts and ends with, such as a header and a footer, become one layout. Each of these elements has its own part.
- The file of each page has only its own content.
- `style.css` is the only stylesheet.
- All targets but one build `about.html`, and not `about/`. Zola builds a folder for each page but the home page (`about/index.html`).
- If your text or an address has `{{`, `{%`, `{#`, `{` or `}`, the template engine prints them as they are.

The names of the parts come from the names of the layers. `Site header` becomes `site-header`, or `SiteHeader` in Astro, React, Solid, Vue and Svelte.

## Templates

| `--target` | Writes | Build it |
|---|---|---|
| `eleventy` | `_includes/layouts/base.njk`, `_includes/parts/<part>.njk`, `<page>.html` with front matter, `style.css`, `eleventy.config.mjs` | `npx @11ty/eleventy` → `_site/` |
| `hugo` | `hugo.toml`, `layouts/_default/baseof.html` and `single.html`, `layouts/index.html`, `layouts/partials/<part>.html`, `content/_index.html` and `content/<page>.html`, `static/style.css` | `hugo` → `public/` |
| `jekyll` | `_config.yml`, `_layouts/default.html`, `_includes/<part>.html`, `<page>.html` with front matter, `style.css` | `jekyll build` → `_site/` |
| `zola` | `config.toml`, `templates/base.html`, `templates/parts/<part>.html`, `templates/index.html` and `templates/pages/<page>.html`, `content/_index.md` and `content/<page>.md`, `static/style.css` | `zola build` → `public/` |
| `astro` | `package.json`, `astro.config.mjs`, `src/layouts/Base.astro`, `src/components/<Part>.astro`, `src/pages/<page>.astro`, `public/style.css` | `npm install && npm run build` → `dist/` |
| `askama` | `templates/base.html`, `templates/parts/<part>.html`, `templates/<page>.html`, `static/style.css`, and a `README.md` that names the struct for each page | the Rust program of the site draws the templates |

## Markdown pages

This is for Eleventy, Jekyll, Hugo and Zola. If the content of a page is one Markdown text element, the export writes the page as Markdown, with your
words as you wrote them. The element can also be inside other elements, such as a `main`, if each of them holds only the next one. Then these
elements go in a small layout around the Markdown.

| `--target` | The page | The layout around it |
|---|---|---|
| `jekyll` | `<page>.md`, with `render_with_liquid: false` | `_layouts/markdown.html` |
| `eleventy` | `<page>.md`, with `templateEngineOverride: md` | `_includes/layouts/markdown.njk` |
| `hugo` | `content/<page>.md` | `layouts/_default/markdown.html`. `hugo.toml` turns off Goldmark's typographer and linkify |
| `zola` | the text of `content/<page>.md`, after its front matter | the page's template draws `{{ page.content \| safe }}` |

Jekyll and Eleventy run their template language on Markdown pages. The front matter in the table turns this off, so a `{{` in your text stays text.

The export writes Markdown only when it means the same to the generator as to WebCraft. So the text must not have:

- raw HTML (`<`)
- `{` or `}`
- `$$`
- footnotes (`[^`)
- an address that runs a script, such as `javascript:`.

For Zola, each link must also be a full address (`https://…`, `mailto:…`) or a `#` fragment, because Zola moves each page into its own folder. If
a page does not obey these rules, the export writes it as HTML, as it does for all other pages.

You can also open one of these folders in WebCraft. It reads the Markdown pages in the same way. The text becomes one Markdown text element, in
the place where the layout or the template puts the content. If the Markdown does not obey the rules above, WebCraft skips it, and the report says why. For
Zola, WebCraft still reads the page from its template.

 In Jekyll and Eleventy, a Markdown file with no front matter, such as a `README.md`, is not a page. In Hugo it is a page, because Hugo
shows it in its default template.

## Into an existing project

You can write the files into a project that you already have. WebCraft puts them where that framework looks for them.

- **In a shell:** `webcraft-cli export --target react --into my-vite-app [--dry-run] site.webcraft`
- **In the editor:** File → Export… → Next → "Into an existing project".

WebCraft changes only the files that it wrote itself. For this, it keeps the file `.webcraft/manifest.json` in the project. The file lists each file that
WebCraft wrote, with its SHA-256. Each export first compares the project with this list, and shows you the plan. The editor asks you to confirm the
plan before it writes. `--dry-run` prints the plan and writes nothing.

| The file | What the export does |
|---|---|
| is not there | writes it |
| is from WebCraft, and nobody changed it | writes it again |
| is from WebCraft, and you changed it | does not change it. The new version goes next to it, as `About.jsx.webcraft-new` |
| is not from WebCraft, for example your `package.json` | does not change it. The new version goes next to it, as `package.json.webcraft-new` |
| already has exactly the new version | writes nothing. If the file is yours, it stays yours |
| is in the list, but this export does not write it now | does not change it, and tells you. If you do not need it, delete it yourself |

WebCraft obeys these rules:

- It never deletes a file.
- It never writes over a file whose SHA-256 is not the one in the list.
- It never writes outside the project.
- It refuses a symbolic link at any place in the path of a file. It does not follow the link.
- If it cannot read the list, it stops with an error, and writes nothing. To start again, move `.webcraft/manifest.json` to a different place.

When you get a `.webcraft-new` file:

1. Compare it with your file.
2. Copy the parts that you want into your file.
3. Delete the `.webcraft-new` file. It belongs to WebCraft. If you leave it, the next export writes over it.

A file that you changed stays yours. To give it back to WebCraft, delete it.

## Components

These five targets write the site as components, and not as templates. There is one component for each part that all pages share, and one for each
page. A layout puts the parts around the content of the page. There is one stylesheet.

Most people copy the components into their own apps. So the components are the product, and the small project around them shows that they work.

React, Solid, Vue and Svelte build with [Vite](https://vite.dev), and need Node 20.19 or newer. The export writes:

- a `package.json` that is `private`, with only the framework and the Vite plugin
- a `vite.config.js` that builds one HTML file for each page (`about.html`, and not `about/`)
- an HTML file for each page, which loads the component of the page.

To build it, run `npm install && npm run build`. The result is in `dist/`.

| `--target` | Writes | Notes |
|---|---|---|
| `react` | `src/components/<Part>.jsx`, `src/Layout.jsx` (`{children}`), `src/pages/<Page>.jsx`, `src/style.css`, the project | React 19. `class` becomes `className` |
| `solid` | the same files for Solid | Solid 2 (`solid-js`, `@solidjs/web`, `@solidjs/vite-plugin`). `class` stays `class`. The layout reads `props.children` |
| `vue` | `src/components/<Part>.vue`, `src/Layout.vue` (`<slot />`), `src/pages/<Page>.vue`, `src/style.css`, the project | Vue 3.5. The top elements of each template have `v-pre`, so Vue does not read anything in them as its own syntax |
| `svelte` | `src/components/<Part>.svelte`, `src/Layout.svelte` (`{@render children?.()}`), `src/pages/<Page>.svelte`, `src/style.css`, the project | Svelte 5 |
| `web-components` | `components.js` (a custom element for each part and for the layout, in the light DOM), `<page>.html`, `style.css` | No build. Open the pages from any web server. A part with the name `header` becomes `wc-header` |

If your text or an address has `{`, `}`, `{{`, `` ` `` or `${`, each framework prints them as they are. JSX and Svelte get character references for the
braces, Vue gets `v-pre`, and a Web Component gets escapes in its template literal.

The files are plain. They have no state, no events, no routing and no CSS-in-JS. The only props are the children of the layout.

## Utility classes

You can write each target with the utility classes of [Tailwind](https://tailwindcss.com). They replace the classes and the stylesheet of WebCraft.

- **In a shell:** `webcraft-cli export --target html --styles tailwind site.webcraft out/`
- **In the editor:** File → Export… → "Utility classes".

The elements of the pages are the same. Only the `class` attributes change, for example from `class="site-header"` to
`class="flex flex-col gap-3 p-4 wide:flex-row"`.

| Your style | The class |
|---|---|
| Tailwind has a utility with the same meaning | that utility: `flex`, `justify-between`, `grid-cols-2`, `w-full`. Also `gap-4` or `p-4`, if the value is a whole number of the 4px steps of Tailwind |
| Tailwind has the utility, but not the value | an arbitrary value: `gap-[13px]`, `max-w-[640px]`, `grid-cols-[200px_minmax(0,1fr)]`, `text-[1.5rem]` |
| A colour | `bg-brand` and `text-brand` from the theme, or `bg-[#1d2a3a]` |
| A breakpoint | a variant with the same name: `wide:flex-row` |
| Tailwind has no utility for it | an arbitrary property, with a warning. If the value cannot go in a class, the export does not write it, and the warning says so |

The stylesheet becomes the input of Tailwind. It has:

- `@import "tailwindcss"`
- an `@theme` with your colours and breakpoints
- your dark colours, in a `prefers-color-scheme: dark` block
- the base rules of WebCraft, in `@layer base` after the reset of Tailwind. They also put back what the reset
  removes. That is the weight of headings, the markers of lists, the lines under links, inline images, and the styles of tables and buttons.

| `--target` | Input | Build it |
|---|---|---|
| `html`, `eleventy`, `hugo`, `jekyll`, `zola`, `askama`, `web-components` | `tailwind.css`, and a `package.json` with `tailwindcss` and `@tailwindcss/cli` | `npm install && npm run css` writes the `style.css` of the pages (`static/style.css` for Hugo, Zola and askama) |
| `astro` | `tailwind.css`, in its own `package.json` | `npm install && npm run build` runs `css` first |
| `react`, `solid`, `vue`, `svelte` | `src/style.css` itself. The Vite plugin builds it | `npm install && npm run build`. `package.json` and `vite.config.js` name `@tailwindcss/vite` |

Tailwind 4 has its settings in CSS, so the project has no `tailwind.config.js`.

The spacing steps are `rem` in Tailwind and `px` in the plain export. They are equal at the usual text size of the browser. They are different if a
person sets another text size.

Open Site Folder can read such a folder through its `tailwind.css`. It can also read pages that a person wrote with Tailwind classes, with the default
breakpoints `sm` to `2xl`. If WebCraft has no setting for a class, the import report lists that class.

## For developers: check the exports

These tests build each export with the real tools, and compare each page with the plain export. They do not run with the usual checks, because they need
more tools, and most of them need the network.

| What | Command | Needs |
|---|---|---|
| Templates | `WEBCRAFT_BUILD_TARGETS=1 cargo test -p webcraft-export --test targets -- --ignored` | `eleventy`, `hugo`, `jekyll`, `npm` (for Astro) and `cargo` (for askama). The test uses those that are on the `PATH`. Astro and askama also need the network |
| Zola | `WEBCRAFT_BUILD_TARGETS=1 cargo test -p webcraft-export --test zola -- --ignored` | `zola` on the `PATH` |
| Components | `WEBCRAFT_BUILD_TARGETS=1 cargo test -p webcraft-export --test components -- --ignored` | `node`, `npm` and the network |
| Utility classes | `PATH=$HOME/.cache/webcraft-tools/bin:$PATH WEBCRAFT_BUILD_TARGETS=1 cargo test -p webcraft-export --test tailwind -- --ignored` | `node`, `npm`, Chromium (`/usr/bin/chromium`) and the network |

- **Templates:** the test builds the test site, and a site that is full of template syntax. The last run was on 2026-11-20, with Eleventy 3.1.8, Hugo
  0.170.1, Jekyll 4.2.2, Astro 7 and askama 0.14. All five were correct.
- **Components:** the test installs each project with `npm`, and runs `npm run build` for the four Vite projects. It draws the component of each page with
  the server renderer of the framework (`react-dom/server`, `@solidjs/web`, `@vue/server-renderer`, `svelte/server`), and loads the Web Components in jsdom.
  It compares the body of each page with the plain export.
- **Utility classes:** the test builds the test site, a hostile site, and a site with dark colours. It opens them and the plain export in Chromium, with
  `puppeteer-core` in its own folder. It compares the computed layout, size, colour and font values of each element. It does this at the smallest width and at each
  breakpoint, in light and dark mode.
