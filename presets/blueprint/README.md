# Blueprint

A workshop look: cyanotype blueprint panels on blue-grid paper in light mode, a charcoal shop floor
in dark mode, and one hazard-yellow accent in both. Condensed all-caps headlines, stencil type for
the logo, mono labels, and cards that read like spec plates.

- `blueprint.webcraft` is the preset: a site to start from. Open it in WebCraft, or run
  `webcraft-cli export presets/blueprint/blueprint.webcraft <folder>`.
- `demo/` is what export writes for it today. Run `just preset-fonts` once to fetch its font files
  into `demo/fonts/` (they stay out of the repository), then open `demo/index.html` with the system
  set to light, then to dark, and try the switch in the top bar. A test
  (`crates/export/tests/presets.rs`) keeps the demo equal to what export writes and checks contrast
  in both modes.

## What the preset holds now

Colour tokens with a light and a dark value and the page and text paints (`docs/design.md` §9);
fonts, text properties and the light/dark switch (§13). Blueprint uses: the tokens below, the
theme `paper` behind `ink` in the body font at line height 1.6, the four fonts and their type
below, a switch in the top bar that saves the reader's choice under `blueprint:theme`, and one
breakpoint (`wide`, 900 px) where the three-up grids and the two-column hero open.

| Token | Light | Dark | Used for |
|---|---|---|---|
| `paper` | `#edf2f8` | `#24272b` | The page |
| `ink` | `#0c1a2e` | `#e6e8ea` | Text |
| `card` | `#ffffff` | `#2d3136` | Cards, the quote, the table |
| `muted` | `#475a74` | `#a4abb3` | Secondary text on paper and cards |
| `line` | `#c3d1e2` | `#3b4047` | Borders and rivets (not drawn yet) |
| `mark` | `#0d3f8f` | `#f5b700` | Eyebrows and plate numbers on paper: blue in light, yellow in dark |
| `panel` | `#0d3f8f` | `#17191c` | Blueprint panels: hero, bands, footer |
| `panel-2` | `#0a3274` | `#1f2226` | The top bar, plates on a panel |
| `panel-ink` | `#ffffff` | `#eceef0` | Text on panels |
| `panel-muted` | `#c4d6f2` | `#a2a9b1` | Secondary text on panels |
| `panel-line` | `#ffffff52` | `#ffffff2e` | Lines on panels (not drawn yet) |
| `panel-grid` | `#ffffff21` | `#ffffff0f` | The 80 px panel grid (not drawn yet) |
| `panel-grid-fine` | `#ffffff0e` | `#ffffff06` | The 16 px panel grid (not drawn yet) |
| `paper-grid` | `#0d3f8f13` | `#ffffff09` | The 32 px paper grid (not drawn yet) |
| `accent` | `#f5b700` | same | Hazard yellow: buttons, stamps, eyebrows on panels |
| `accent-ink` | `#111111` | same | Text on hazard yellow |
| `stripe-a` | `#f5b700` | same | Hazard stripe, light band (not drawn yet) |
| `stripe-b` | `#111111` | `#17191c` | Hazard stripe, dark band (not drawn yet) |

Tokens marked "not drawn yet" are in the file so the look is whole; export writes only the tokens a
page uses.

## The whole look

The look is specified here so it isn't lost. The type and the light/dark switch are held; the
components below need a model change first (brief WC-15 in `docs/gaps.md`: edges, patterns,
decoration).

**Type** (held). Four fonts, all under the SIL Open Font License; their files are fetched by
`just preset-fonts` from google/fonts at a pinned commit (they aren't in craft-fonts yet):

| Role | Family | Fallback | Where |
|---|---|---|---|
| Headline | Barlow Condensed 600/700 | Arial Narrow, sans-serif | Headings, buttons, nav links, all caps, letter-spacing 0.01–0.1 em |
| Body | Barlow 400/500/600 | system-ui, sans-serif | Body text, 17 px, line height 1.6 |
| Label | IBM Plex Mono 500 | ui-monospace, monospace | Eyebrows, plate numbers, captions, all caps, letter-spacing 0.1–0.16 em |
| Logo | Saira Stencil One 400 | the headline family | The logo and feature titles |

**Components.**

- **Panel (`.bp`):** the `panel` background with two grids over it, lines of `panel-grid` every
  80 px and of `panel-grid-fine` every 16 px. The page itself has a `paper-grid` every 32 px.
- **Hazard stripe:** a 10 px band of 45° stripes, `stripe-a` and `stripe-b`, 14 px each, under the
  top bar and over the footer. Decorative (hidden from assistive technology). The preset draws it
  as a plain `accent` bar for now.
- **Figure with crop marks:** a 1 px `panel-line` frame with 14 px padding, two 22 px corner marks
  in 3 px `accent` (top left, bottom right), a mono caption split left and right, and a dimension
  line to its left: a 1 px vertical line with end ticks and a label rotated −90° on the panel
  colour. The dimension line is decorative and hides below 900 px.
- **Spec plate (card):** `card` background, 1 px `line` border with a 4 px `mark` top border,
  radius 2 px, padding 28/26/26, and two rivets: 2.5 px `line` dots 10 px in from each top corner.
  On a panel: `panel-2`, `panel-line` border, `accent` top border, no rivets.
- **Step stamp:** "STEP 01", "STEP 02", … numbered by a CSS counter, in the headline family 700 at
  15 px, letter-spacing 0.14 em, `accent-ink` on `accent`, padding 6/10, rotated −2°.
- **Eyebrow:** mono 500 13 px, all caps, letter-spacing 0.12 em, `mark` on paper and `accent` on a
  panel, after a 28 × 2 px rule in the same colour.
- **Buttons:** headline family 700 17 px, all caps, letter-spacing 0.08 em, padding 13/22, radius
  2 px, 2 px border. Primary: `accent` with `accent-ink` and a hard 4 px shadow of black at 35 %
  that grows to 5 px and lifts 1 px on hover (no movement with reduced motion). Ghost: `panel-line`
  border, `panel-ink` text, `panel-ink` border on hover.
- **Focus:** a 3 px `accent` outline, 2 px out, on everything focusable.
- **Other details:** a 4 px `accent` left rule on credential items and the quote; an 8 px hard
  shadow in `mark` behind a photo; bullets as a `mark` "▸"; dashed `line` rules between rows of a
  spec list.

**Light, dark and the override** (held: the switch, `Theme.remember`). With nothing chosen the page follows the system setting. A
button in the top bar ("Dark mode" / "Blueprint mode") sets `data-theme="light"` or `"dark"` on the
root element and saves the choice in `localStorage`; a one-line script in `<head>` reads it back
before the first paint so the page never flashes the other mode. The stylesheet writes the dark
values twice: under `@media (prefers-color-scheme: dark)` for `:root:not([data-theme="light"])`,
and for `:root[data-theme="dark"]`. The button keeps its label in step when the system setting
changes.
