# webcraft-htmlread

An element tree from HTML: `parse(html, Limits) -> Tree`, with `Element { name, attrs, children }` and
`Text` nodes. It is built on `craft_html::Lexer` and follows the tag-soup rules of craft-html's `flow`
reader (void elements, the implicit closes of `p`, `li`, `dt`/`dd`, table parts, headings and an
omitted `</head>`), but has no word-processing model behind it. Input is hostile: nothing panics, and
depth and node count are capped. Building and dropping a tree never recurse over its depth.

The `css` module reads a stylesheet and cascades it over a tree. `Sheet::parse(css, CssLimits)` reads
type, class and `:root` selectors, `@media (min-width: Npx)` and `(prefers-color-scheme: dark)` blocks and
`!important`, and lists everything it did not read (ids, attributes, other pseudo-classes, combinators,
other at-rules) with the reason. `Sheet::cascade(&tree, At { width, dark })` gives each element the
declarations it ends up with (importance, then the `style` attribute, then specificity, then source
order) and resolves `var()` from the root element's custom properties; it lists what it could not
resolve. Inheritance, initial values and what a value means (lengths, colours) are the caller's.

This crate is written to move into craft-html as its `tree` and `css` features, unchanged but for its paths. It
waits for the answer to the draft RFC in `docs/upstream/craft-html-tree-and-css.md`, which has not
been posted. It depends on no WebCraft crate, only on `craft-html`, at the revision the workspace pins.
