# Styles: colour, type and themes

This page shows how to choose colours once and use them everywhere, give the site a light and a dark look, and set text size.

## What you need

A site open in WebCraft. Colours are set in Site › Site settings… and used in Properties.

## Colours

A colour you name and reuse is called a token. Change the token and every element that uses it changes. A new site starts with two
tokens, `page` and `text`.

1. Choose Site › Site settings… and find Colours.
2. Add a colour: give it a name and an id, a light value and, if you want one, a dark value. A value is a hex colour such as `#1d2a3a`.
   An id uses a to z, 0 to 9 and dashes.
3. Change a name, id or value by editing its field. Changing an id updates every place that uses it. Remove colour is refused while
   something uses the colour, and says what.
4. Under Page colours, choose the page's Page background and Page text from your colours.

<!-- screenshot: Site settings with the Colours list -->

To use a colour on an element, pick the element and open the Style group in Properties. Background and Text colour each offer your
colours by name, a Custom colour (a hex value) and None.

## Light and dark

A colour with a dark value gives the site a dark mode. The page follows the reader's own setting.

1. Give at least the page and text colours a dark value.
2. On the canvas toolbar, use Light and Dark to see the page in each.
3. Check Problems. It tests contrast in both modes: 4.5 to 1 for text, or 3 to 1 for large text (24 px and up, or 18.66 px and up in
   bold).

## Type

- Properties › Style › Font size sets a size in pixels for the element and what is inside it. Tick Default to go back to the inherited
  size.
- Properties › Text style sets the weight, the line height, the letter spacing, capitals, and whether the lines stand at the start, in the middle
  or at the end. "Same as around it" leaves each to what the element is in. What is inside the element follows it.
- The fonts of the site are on the same list, but making one is still done in the site file. See Not yet.

## Presets

A preset is a site to start from. `presets/blueprint/blueprint.webcraft` is one: a workshop look with colour tokens in light and
dark, four fonts, and a breakpoint. Open it with File › Open…, then change the words and colours. Its folder has a README that says
what it holds.

## Not yet

- Making a font in the editor. Today a font comes from a preset or is set by a command from the
  agent tools; Properties › Text style then has it on its list.
- A button that lets readers switch between light and dark is in the model, but the Insert menu doesn't offer it yet.
- More presets (a portfolio, a small shop, a zine) are on the [roadmap](../../ROADMAP.md).
