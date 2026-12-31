# Styles: colors, text and themes

On this page, you learn to set a color one time and use it on all pages. You also give the site a light and a dark look, and change its text.
The window of WebCraft writes "colour".

You need a site that is open in WebCraft. You set the colors in Site › Site settings…, and use them in Properties.

## Colors

A color with a name is a *token*. If you change the token, each element that uses it changes. A new site has two tokens, `page` and `text`.

1. Select Site › Site settings… and find **Colours**.
2. Add a color. Give it a name, an id and a light value. If you want a dark look too, give it a dark value. A value is a hex color such as
   `#1d2a3a`. An id has only a to z, 0 to 9 and dashes.
3. To change a name, an id or a value, type in its field. If you change an id, WebCraft changes it in each place that uses it.
4. Below **Page colours**, select the Page background and the Page text from your colors.

**Remove colour** does not work while something uses the color. WebCraft tells you what uses it.

To use a color on an element, select the element and open the group Style in Properties. **Background** and **Text colour** each have your colors by name, a
**Custom colour** (a hex value) and **None**.

## Light and dark

If a color has a dark value, the site has a dark look. The page uses the setting of the reader's system.

1. Give a dark value to the page color and the text color, or to more colors.
2. Above the canvas, use Light and Dark to see the page in the two looks.
3. Open Problems. It checks the contrast in the two looks. Text needs 4.5 to 1. Large text needs 3 to 1: 24 px or more, or 18.66 px or more
   in bold.

## Text

- **Size:** Properties › Style › Font size sets the size in pixels, for the element and all that is in it. To use the size of the parent again,
  tick Default.
- **Look:** Properties › Text style sets the weight, the height of the lines, the distance between the letters, and capitals. It also sets if
  the lines are at the start, in the middle or at the end. "Same as around it" uses the value of the parent. The elements in this element use the
  same values.
- **Fonts:** Text style has the fonts of the site on its list. You cannot add a font there yet.

## Presets

A preset is a site to start from. `presets/blueprint/blueprint.webcraft` is one. It looks like a workshop, and has colors in light and dark, four fonts, and
a breakpoint. Open it with File › Open…, then change the words and the colors. The README in its folder says what it has.

## What it cannot do yet

- You cannot add a font in the editor. A font comes from a preset, or from a command of the [agent tools](agents.md).
- The Insert menu does not have a button for the reader to change between light and dark. The site file can have one.
- More presets (a portfolio, a small shop, a zine) are on the [roadmap](../../ROADMAP.md).
