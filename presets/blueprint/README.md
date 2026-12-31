# Blueprint

This preset looks like a workshop. In light mode it has blue panels, as old technical drawings have, on paper with a blue grid. In dark mode it has the dark gray floor of a
workshop. Both have one strong yellow. The headings are narrow capital letters, the logo looks like a stencil, the labels have a typewriter font, and the cards look like the metal plates
on machines.

- **`blueprint.webcraft`** is the preset: a site to start from. Open it in WebCraft, or run
  `webcraft-cli export presets/blueprint/blueprint.webcraft <folder>`.
- **`demo/`** is what the export writes for it today. To look at it:
  1. Run `just preset-fonts` one time. It gets the fonts into `demo/fonts/`. They are not in the repository.
  2. Open `demo/index.html` with your system in light mode, and then in dark mode.
  3. Try the switch in the top bar.

  A test (`crates/export/tests/presets.rs`) makes sure that the demo is the same as what the export writes. It also checks the contrast in both modes.

## What the preset has now

- the color tokens below, each with a value for light and for dark (`docs/design.md` §9)
- the theme: `ink` on `paper`, in the font for text, with a line height of 1.6
- the four fonts below, and how to use them (§13)
- a switch in the top bar. It saves the choice of the reader with the name `blueprint:theme`
- one breakpoint (`wide`, 900 px). From there, the grids have three columns and the first section has two.

"Not drawn yet" means that the token is in the file, but no page uses it. The export writes only the tokens that a page uses.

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

## The full look

This is the full plan for the look. The preset has the type and the switch already. The components need a change of the model first: edges, patterns and decoration (brief WC-15 in
`docs/gaps.md`).

**Type** (done). Four fonts, all with the SIL Open Font License. `just preset-fonts` gets them from google/fonts, always at the same commit. They are not in craft-fonts yet.

| Role | Family | Fallback | Where |
|---|---|---|---|
| Headline | Barlow Condensed 600/700 | Arial Narrow, sans-serif | Headings, buttons, nav links, all caps, letter-spacing 0.01–0.1 em |
| Body | Barlow 400/500/600 | system-ui, sans-serif | Body text, 17 px, line height 1.6 |
| Label | IBM Plex Mono 500 | ui-monospace, monospace | Eyebrows, plate numbers, captions, all caps, letter-spacing 0.1–0.16 em |
| Logo | Saira Stencil One 400 | the headline family | The logo and feature titles |

**Components.**

- **Panel (`.bp`):** the background `panel` with two grids on it: lines of `panel-grid` each 80 px, and of `panel-grid-fine` each 16 px. The page itself has `paper-grid` each 32 px.
- **Yellow and black stripes (hazard stripe):** a band of 10 px, below the top bar and above the footer. The stripes are at 45°, `stripe-a` and `stripe-b`, 14 px each. They are only decoration, so screen
  readers do not get them. Today the preset draws a simple `accent` bar there.
- **Figure with corner marks:** a frame of 1 px in `panel-line`, with 14 px padding. It has two corner marks of 22 px, 3 px thick, in `accent`: top left and bottom right. The caption has the label font,
  with one part on the left and one on the right. On the left of the frame there is a line with a measurement: 1 px, vertical, with a short mark at each end, and a label at −90° on the color of
  the panel. This line is only decoration, and it is not there below 900 px.
- **Card, like a metal plate (spec plate):** the background `card`, a border of 1 px in `line`, and a top border of 4 px in `mark`. The radius is 2 px, and the padding 28/26/26. It has two rivets: dots of 2.5 px in `line`,
  10 px from each top corner. On a panel it has `panel-2`, a border in `panel-line`, a top border in `accent`, and no rivets.
- **Number of a step (stamp):** "STEP 01", "STEP 02" and the next numbers, from a CSS counter. The heading font 700 at 15 px, letter-spacing 0.14 em, `accent-ink` on `accent`, padding 6/10, turned by −2°.
- **Small label above a heading (eyebrow):** the label font 500 at 13 px, capital letters, letter-spacing 0.12 em. It is `mark` on paper and `accent` on a panel. Before it there is a line of 28 × 2 px in the same color.
- **Buttons:** the heading font 700 at 17 px, capital letters, letter-spacing 0.08 em, padding 13/22, radius 2 px, border 2 px.
  - The main button is `accent` with `accent-ink`. It has a hard shadow of 4 px, black at 35%. When the pointer is on it, the shadow is 5 px and the button goes up by 1 px. With "reduced motion", it does not move.
  - The other button has a border in `panel-line` and text in `panel-ink`. When the pointer is on it, the border is `panel-ink`.
- **Focus:** an outline of 3 px in `accent`, 2 px outside, on each element that can have the focus.
- **Other details:** a line of 4 px in `accent` on the left of qualifications and of the quote. A hard shadow of 8 px in `mark` behind a photo. A "▸" in `mark` in lists. Dashed lines in `line` between the rows of a
  list of data.

**Light and dark** (done: the switch, `Theme.remember`). If the reader chose nothing, the page follows the system. A button in the top bar ("Dark mode" / "Blueprint mode") sets `data-theme="light"` or
`"dark"` on the root element, and saves this in `localStorage`. A small script in `<head>`, `mode.js`, reads it before the browser draws the page. So the page never shows the wrong mode for a moment.

The stylesheet has the dark values two times: in `@media (prefers-color-scheme: dark)` for `:root:not([data-theme="light"])`, and for `:root[data-theme="dark"]`. If the system changes its mode, the label of the
button changes too.
