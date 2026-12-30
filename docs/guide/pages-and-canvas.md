# Pages and the canvas

This page shows how to add pages, put elements on them, change their words, and move and size them.

## What you need

A site open in WebCraft ([Getting started](getting-started.md)).

## Pages

1. Choose Site › Add page… and give the page a title. The page name (its address) is made from the title, and uses a to z, 0 to 9 and
   dashes only. It goes after the open page.
2. Site › Rename page… changes the title or the name. Renaming the name rewrites every link to the page, in one undo step.
3. Site › Move page up and Move page down change the order. Site › Remove page removes it. WebCraft refuses while another page links to
   it, and says which link.
4. In the Pages area, the arrow keys move between pages, and each one opens as you reach it.

Site › Site settings… holds the site's name, its language, its breakpoints and its colours ([Styles](styles.md)).

<!-- screenshot: the Pages area with three pages and the Add page dialog -->

## Layers

Layers is the open page as a tree. Elements nest: a section holds a heading and a paragraph.

- Up and Down move through the tree. Left and Right close and open a branch.
- Alt+Up and Alt+Down move the picked element before or after its neighbours. Alt+Left moves it out of its parent. Alt+Right moves it
  into the element before it.
- Ctrl+D duplicates, and Delete removes.

These are also in the Edit menu. Nothing needs dragging.

## Insert

The Insert menu is in five groups, plus Parts:

| Group | Holds |
|---|---|
| Structure | Header, Navigation, Main content, Section, Article, Aside, Footer, Box, Disclosure |
| Text | Headings 1 to 6, Paragraph, lists, Link, Button, Quote, Markdown text |
| Media | Image, Figure, Caption, Audio, Video file, Carousel |
| Tables | Table, rows, cells and the rest |
| Forms | Form, Label, Field, Text area, Choice list, Send button, Sign out button |
| Parts | Widget… (a ready-made part from the catalogue, each with an accessibility rating), Drawn box…, Code island… (code in a syntax you choose), Outline from OPML… (a podcast app's subscriptions, or any outline, as a nested list of links) |

A new element goes after the picked one when it fits there. Otherwise it goes last inside the picked element. With nothing picked, it
goes at the end of the page. The status line says which. Items that don't fit where you are are greyed out.

For a faster way, choose Insert › Insert… (Ctrl+I), type a few letters, pick a row with Up and Down, and press Enter. Escape closes
the list. It lists only what fits.

An image asks for its alt text first: write what it shows, or choose Decorative.

## One header for every page

Make the header (or a footer, or anything else that is the same on more than one page) once, and share it.

1. Choose it in Layers, and in Properties under **Shared part** press **Share with other pages**. If other pages have one that is the same in
   every detail, theirs become this part too.
2. On a page without it, choose **Insert…** (Ctrl+I, or Cmd+I on a Mac), type its name and press Enter.

From then on, change it on any page and it changes on all of them. One Undo takes the change back everywhere. Layers says "(shared)" after its name,
and Properties says how many places have it.

- To rename it, use **Shared as**. A name has small letters, digits and `-`.
- To make one page's copy different, choose the copy there and press **Stop sharing here**. The other pages keep theirs.
- A shared part can't hold another shared part.

## Pages that show data

What people send through your forms is kept in a collection ([The backend](backend.md)). A page can list it.

1. **Say who may see it.** In the Backend area, choose the collection. "Pages may show its rows to" starts at nobody. The page itself must be
   for the same people or fewer ("Who may see this page" in Properties, with nothing selected).
2. **Make the page of one row,** if each should have its own. Add a page, and with nothing selected, choose the collection under "Shows one row
   of" in Properties. Then Insert… (Ctrl+I) has a "Value:" for each of its fields. Its title can name them too: `{title}: Second Kettle`.
3. **Make the list.** On another page, choose where it goes, then Insert…, "Rows of" and the collection. Select inside it and use Insert… to add more values.
4. **Choose which rows, and in what order,** in Properties with the list selected: only those that are late, that are open, that are whoever is
   signed in's own, and so on. You can also set how many come before a link to more, and the words for when there are none.

The canvas shows three rows with examples in them, in thin dashed edges. The examples are never in your site. `webcraft-cli serve` puts the real rows in
([Serving](serving.md)).

- **A count or a sum** is "How many … there are" in Insert….
- **A calendar** is "A month of …", for a collection with a day in every row and a page for one row.
- **A search box** is a form with a text field and no action. Then "Which rows" has "It has the words typed in" that field.
- **A form that changes a row** stands on the page of one row. Each field's "Starts with" says which value it opens with.
- **A choice list of rows,** such as every contact, is under "Its choices".

## Write in Markdown

Insert › Parts › Outline from OPML… opens an OPML file and adds it as a nested list. Each outline's words are an item, a link to its
page when it names one, and a second link, "Feed", to its feed. Nothing it names is fetched, and the status line says what it couldn't
keep. File › Export List as OPML… writes the selected list back as an outline, for a podcast app or a feed reader.

Insert › Text › Markdown text adds a block you write in Markdown, which is quicker than placing headings, paragraphs and lists one
at a time. Pick it and type in the Markdown field under Properties: `## A heading`, `*italic*`, `**bold**`, `~~struck~~`, `` `code` ``,
`[a link](https://example.com)`, lists starting with `-` or `1.`, `>` for a quote, three backticks around code, and GitHub-style tables.
WebCraft keeps what you write exactly, and the exported page has real headings, lists, tables and links made from it.

- **Paste.** With the page or Layers active (not a text field), Ctrl+V (Cmd+V on a Mac) pastes the clipboard's text where Insert
  would put a new element. Text that reads as Markdown (a heading, a list, `**bold**`, a link) becomes Markdown text. Anything else
  becomes a paragraph with its words as they are. To choose yourself, use Edit › Paste as Text or Edit › Paste as Markdown.
- Raw HTML isn't used: `<b>` shows as the characters you typed.
- A link that would run script (`javascript:`) is shown as its words, and Problems says so.
- Pictures show their alt text for now; a later version will show the site's own pictures.
- The checks look inside it: a `###` straight after the page's main heading is reported as a skipped level.
- The canvas shows the result as the page will: headings, lists, quotes, code and tables, with emphasis in italics and links underlined. Bold isn't drawn bolder on the canvas, though the page has it. Edit the Markdown itself in Properties.
- Blocks are spaced by the element's gap (Layout, In a row or column). A new one starts with 12 px.

## Audio and video

Insert › Media › Audio or Video file adds a player for a file of your site's own, played by the reader's browser with its own controls.
It never starts by itself, and it never loads anything from another site. (A YouTube video is something else: Insert › Parts › Widget….)

A new one plays `media/audio.mp3` or `media/video.mp4`. Use **Add a file…** under Properties to choose yours: WebCraft copies it into
the site's `media/` folder and adds it (save the site first, so it has a folder). You can also type a path to a file already in the
folder. Until the file is there, the Problems panel says it is missing. Under Properties:

- **Title** is shown under the player, and is what a screen reader calls it.
- **Files it plays** takes one path to a line, in the order the browser should try them. MP4 plays everywhere for a video; MP3 or M4A
  does for audio. WebM, Ogg, Opus, FLAC and WAV are taken too.
- **Poster** (video only) is the picture shown before it plays; **Choose a poster…** copies one in.
- **Add a captions track** (video only) adds a WebVTT file beside the first file: `media/talk.mp4` gets `media/talk.vtt`. Each track
  has a kind (captions, subtitles, descriptions or chapters), a language, the label the player's menu shows, and whether it is on at
  the start. **Add a track from a file…** copies in a WebVTT file, or an SRT file, which is turned into WebVTT on the way, since
  browsers read only WebVTT.
- **Transcript** is a page of your site (`/talk-transcript`) or a file in its folder, linked under the player.
- **Starts again when it ends** makes it loop.
- **This has no speech** is for music or a silent clip.

With speech, the Problems panel asks for captions and a transcript (and, for a video, descriptions or a transcript), as WCAG does,
and those count toward the accessibility rating. The canvas draws a player with its title; the browser preview plays it.

For several in a row, Insert › Parts › Widget… › Audio playlist adds a numbered list of three players, each titled, to be given
your files. It is set up for music (no speech); for talks, untick "This has no speech" on each and add their transcripts.

Opening a folder of HTML reads its `<audio>` and `<video>` players as these, when they play the site's own files. A player that
started by itself no longer does, and the report says so. A player of another site's files is kept as HTML code. "This has no
speech" isn't written into the HTML, so tick it again after opening an exported site.


## Carousels

Insert › Media › Carousel adds slides seen one at a time, with Previous slide and Next slide buttons above them. It never moves by
itself. It starts with three slides, each a box with a line of text: put a picture with its caption, or anything else, in each, and
add or remove slides in Layers (two at least, thirty at most).

Under Properties, **Label** names what the slides are, such as "Projects". Screen readers say it; the page doesn't show it.

The canvas draws the buttons, "1 of 3" and the first slide. The others are in Layers; choose one there to edit it. On the page the
slides scroll sideways one at a time. Without script, or on an onion site, there are no buttons, and every slide is still reached by
scrolling, by the arrow keys and by Tab.

## Edit text on the canvas

1. Pick an element that holds text.
2. Press Enter, or double-click it. An editor opens right where the text sits.
3. Type. The page lays out again as you type.
4. Press Enter to keep the change, or Escape to cancel. Shift+Enter starts a new line.

One edit is one undo step.

## Move, size and space

- **Move.** In a drawing (a box you lay out freely), drag a box, or pick it and use the arrow keys. In normal layouts, move elements in
  Layers.
- **Width and spacing handles.** Pick an element. A handle on its right edge sets its width. A handle inside each edge sets its padding.
  Drag one, or press H to go to the first handle, H again for the next (Shift+H goes back). Arrow keys change the value, Shift+Arrow
  changes it by 8 px, Enter keeps it and Escape cancels. The status line says each handle and its value.
- **Properties.** The Layout, Size, Style and Text style groups give the same controls as fields: direction, wrap, alignment, gap, padding, width,
  height, background, text colour, font size, weight and which side the text stands against.

<!-- screenshot: a picked element with its width and padding handles -->

## On a phone, and with a finger

When the window is less than 720 px wide or less than 480 px high, WebCraft shows one area at a time. The bar at the bottom has a tab for each
area. Tap a tab to open its area. If you do not see a tab, move the bar to the side. View in the menu bar turns more areas on. **Undo** and **Redo** are at
the top right, or at the bottom right when you hold the phone on its side.

With a finger on the canvas, at each window size:

- **Tap** to select an element.
- **Tap two times** to edit its text.
- **Drag** to scroll the page.
- **Press the selected element until its name shows above your finger, then drag** to move it. In a drawing, the same action draws a box.
- **Drag a handle** of the selected element to change its width or its padding.
- **Move two fingers apart** to see the page larger, and together to see it smaller. Move them side by side to move the page. **Zoom in**, **Zoom out** and
  **Fit** above the page do the same work. The zoom does not change your site or the width of the page.

While you edit a text in a small window, **Done** and **Cancel** are above the page. Done keeps the new words. Cancel puts the old words back. When the
keyboard of the phone opens, the line that you edit stays in view, and the bar at the bottom goes away until the keyboard closes.

You can do all of this without a press or a drag: Edit has Move Up, Move Down, Move Out and Move In, and Properties has the sizes.

## Breakpoints

A breakpoint is a width at which the layout is allowed to change, such as 768 px.

1. The canvas starts at 375 px, a phone's width, below every breakpoint.
2. Change the width with the field in the canvas toolbar, with the Smallest button, or with one of the breakpoint buttons.
3. You can also drag the handle on the page's right edge. As a slider, it takes the arrow keys (by steps), Page Up and Page Down (bigger
   steps), Home and End.
4. Layout and size changes apply at the breakpoint your width is in. Properties says which: "Changes apply to" the width you are at.
   Below the first breakpoint they apply to all widths.
5. Add, change and remove breakpoints in Site › Site settings…. WebCraft won't remove one that an element still overrides.

## Drawings

A Box you draw (Insert › Parts › Drawn box…) sits inside a drawing, where you place boxes freely. Edit › Lay out drawing… (Ctrl+L)
proposes a real layout (rows, columns or a grid) for what you drew, says what it changed, and lets you accept or cancel.

## Not yet

- On the canvas, a link, button or image in normal flow is as wide as its parent. A browser shrinks it to its content. Layout inside
  stacks and grids matches.
- A page that shows data can't have its inputs, a feed or an image named by a row set in the window. The site file can hold them
  ([Serving](serving.md#pages-that-show-data)).
