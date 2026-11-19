# Draft RFC: a model-free element tree and stylesheet reader in craft-html

*Draft for storytold/craft-libs. Not posted. Posting it needs the owner's go.*

## Problem

Apps that open web pages need two things craft-html doesn't offer on their own: an element tree
built the way browsers build one from tag soup, and the declarations each element ends up with
from a stylesheet. craft-html's `flow` feature already does both, but writes straight into the
word-processing model, skips `@media`, and has no custom properties, so an app with another model
(a web design app, a site checker, a mail renderer's sanitiser) would copy the code.

## Proposal

Two features of `craft-html`, each with no dependencies beyond the crate's own:

- **`tree`**: `parse(html, Limits) -> Tree` with `Node::Element { name, attrs, children }` and
  `Node::Text`, using the tokenizer and the implicit closes and void elements the `flow` reader
  already handles (`p`, `li`, `tr`, `td`/`th`, headings, the omitted `head`), capped in depth and
  node count, linear, never panicking. Comments and `script` dropped as the tokenizer's `Options`
  say.
- **`css`**: `Sheet::parse(css, Limits)` reading rules with selector lists of type, class and
  compound selectors (`p`, `.note`, `p.note`), `@media (min-width: Npx)` and
  `@media (prefers-color-scheme: dark)` blocks, and custom properties; `Sheet::cascade(&Tree, width,
  scheme)` giving each element its declarations (specificity, then source order, then the `style`
  attribute), with `var()` resolved. Everything not read (other selectors, other at-rules) is
  returned in a list, so callers can say what they didn't keep.

The `flow` import keeps working unchanged; it could move onto these later, if the maintainers want.

## Why here

House rule 16: reusable format code belongs in craft-libs. The tag-soup rules and the cascade are
the same for every app that reads pages; the mapping onto an app's model is the app's.

## Prototype

WebCraft builds it first in a crate shaped to move here unchanged (craft-libs lints, limits and
tests, no app dependency), and offers it as a pull request once the shape is agreed.
