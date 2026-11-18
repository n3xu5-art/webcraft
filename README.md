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
```

Licensed under either of MIT or Apache-2.0, at your option.
