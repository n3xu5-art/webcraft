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
- **`css`**: `Sheet::parse(css, CssLimits) -> Sheet`, never failing, reading rules (selector lists of
  type, class and `:root` compounds: `p`, `.note`, `p.note`), `@media (min-width: Npx)` and
  `@media (prefers-color-scheme: dark)` blocks (each rule carries a `Media`), declarations with
  `!important`, and custom properties. Everything not read (other selectors, other at-rules and media
  queries) is returned in `Sheet::skipped` with the reason, so callers can say what they didn't keep;
  a cap in `CssLimits` stops the read and sets `Sheet::truncated`. `Sheet::cascade(&Tree, At { width,
  dark }) -> (Vec<Declared>, Vec<Unresolved>)` gives each element, in `Tree::elements()` order, one
  winning declaration per property (importance, then the `style` attribute, then specificity, then
  source order), with `var()` resolved from the root element's custom properties; `Unresolved` lists
  what could not be (a missing property without a fallback, a cycle, too deep or too long). Helpers
  read where sheets come from: `style_text(&Tree)`, `stylesheet_links(&Tree)` and `inline(&Element)`.
  Inheritance, initial values and what a value means stay with the caller.

*Changed from the first sketch (the prototype is the draft's reference):* the sketch had
`Sheet::parse(css, Limits)` and `cascade(&Tree, width, scheme)` returning only the declarations. The
width and mode became one `At` value so a later condition (a height, a `prefers-reduced-motion`) is a
field and not a new parameter; the limits became `CssLimits` because `Limits` already names the tree's
caps; the cascade returns its `Unresolved` list beside the declarations because `var()` can fail per
declaration and a caller that must not drop things silently needs to know which; `Sheet::skipped`,
`Sheet::truncated` and `:root` selectors (the only place custom properties are read from) were added
because the sketch said "everything not read is returned" without saying where. Class names that start
with a digit are skipped as invalid, as browsers do, where `flow` applies them for Word's sake.

The `flow` import keeps working unchanged; it could move onto these later, if the maintainers want.

## Why here

House rule 16: reusable format code belongs in craft-libs. The tag-soup rules and the cascade are
the same for every app that reads pages; the mapping onto an app's model is the app's.

## Prototype

WebCraft builds it first in a crate shaped to move here unchanged (craft-libs lints, limits and
tests, no app dependency), and offers it as a pull request once the shape is agreed.
