# webcraft-htmlread

An element tree from HTML: `parse(html, Limits) -> Tree`, with `Element { name, attrs, children }` and
`Text` nodes. It is built on `craft_html::Lexer` and follows the tag-soup rules of craft-html's `flow`
reader (void elements, the implicit closes of `p`, `li`, `dt`/`dd`, table parts, headings and an
omitted `</head>`), but has no word-processing model behind it. Input is hostile: nothing panics, and
depth and node count are capped. Building and dropping a tree never recurse over its depth.

This crate is written to move into craft-html as its `tree` feature, unchanged but for its paths. It
waits for the answer to the draft RFC in `docs/upstream/craft-html-tree-and-css.md`, which has not
been posted. It depends on no WebCraft crate, only on `craft-html`, at the revision the workspace pins.
