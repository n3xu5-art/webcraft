# webcraft-htmlread

This crate reads HTML into a tree of elements: `parse(html, Limits) -> Tree`, with `Element { name, attrs, children }` and `Text` nodes.

It uses `craft_html::Lexer`. For incorrect HTML it follows the same rules as the `flow` reader of craft-html. It knows void elements. It
adds the missing end tags of `p`, `li`, `dt`, `dd`, headings and the parts of a table, and a missing `</head>`. But it needs no model of a
text document.

The input can be hostile. Nothing panics, and the depth and the number of nodes have a limit. The code that makes and drops a tree does not
call itself for each level.

## The `css` module

It reads a stylesheet and applies it to a tree.

- `Sheet::parse(css, CssLimits)` reads selectors for types, classes and `:root`, blocks with `@media (min-width: Npx)` and
  `(prefers-color-scheme: dark)`, and `!important`. It makes a list of all that it did not read, with the reason: ids, attributes, other
  pseudo-classes, combinators and other at-rules.
- `Sheet::cascade(&tree, At { width, dark })` gives each element its final declarations. The order is: importance, then the `style`
  attribute, then specificity, then the order in the source. It puts in the value of each `var()` from the custom properties of the root
  element, and lists what it could not find.

The caller does the rest: inheritance, initial values, and the meaning of a value (lengths, colors).

## Its future

We wrote this crate to move into craft-html, as its Cargo features `tree` and `css`. Only the paths must change. It waits for the answer to
the draft of an RFC in `docs/upstream/craft-html-tree-and-css.md`, which nobody posted yet. It depends on no WebCraft crate, only on `craft-html`,
at the revision that the workspace names.
