# Pages and the canvas

On this page, you learn to add pages, put elements on them, change their words, and change their position and size.

You need a site that is open in WebCraft ([Getting started](getting-started.md)).

## Pages

| To do this | Select |
|---|---|
| Add a page | Site › Add page…, then type a title. The new page goes after the open page |
| Change the title or the name | Site › Rename page… |
| Change the sequence | Site › Move page up, Move page down |
| Remove a page | Site › Remove page |

WebCraft makes the name of the page from its title. The name is the address of the page, and has only a to z, 0 to 9 and dashes. If you
change the name, WebCraft changes each link to the page too. One undo takes all of it back.

WebCraft does not remove a page if another page has a link to it. It tells you which link.

In the Pages area, the arrow keys go from page to page, and each page opens.

Site › Site settings… has the name of the site, its language, its breakpoints and its colors ([Styles](styles.md)).

## Layers

Layers shows the open page as a tree. One element can be in another: a section has a heading and a paragraph in it.

| Keys | What they do |
|---|---|
| Up, Down | Go through the tree |
| Left, Right | Close or open a branch |
| Alt+Up, Alt+Down | Move the selected element before or after the element beside it |
| Alt+Left | Move it out of its parent |
| Alt+Right | Move it into the element before it |
| Ctrl+D | Duplicate |
| Delete | Remove |

The Edit menu has the same actions. You do not have to drag.

## Insert

The Insert menu has five groups, and Parts:

| Group | What it has |
|---|---|
| Structure | Header, Navigation, Main content, Section, Article, Aside, Footer, Box, Disclosure |
| Text | Headings 1 to 6, Paragraph, lists, Link, Button, Quote, Markdown text |
| Media | Image, Figure, Caption, Audio, Video file, Carousel |
| Tables | Table, rows, cells and the other parts |
| Forms | Form, Label, Field, Text area, Choice list, Send button, Sign out button |
| Parts | See below |

These are the Parts:

- **Widget…** is a ready part from the catalogue. Each one shows how accessible it is.
- **Drawn box…** is a box that you put in any place of a drawing. See "Drawings" below.
- **Code island…** is code in a language that you select.
- **Outline from OPML…** makes a list from an outline file. See "Lists from an outline file" below.

If the selected element can have other elements in it, such as a section, the new element goes into it, at the end. If not, it goes after it. If nothing is
selected, it goes to the end of the page. The status line tells you where. Items that cannot go there are gray.

**The fast way:** select Insert › Insert… (Ctrl+I) and type some letters. Select a row with Up and Down, and press Enter. The list shows only
what can go there. Escape closes it.

When you add an image, WebCraft asks for its alt text first. Write what the image shows, or select Decorative.

## One header for each page

Make a header one time, and use it on many pages. You can do the same with a footer or another part.

1. Select it in Layers. In Properties, below **Shared part**, press **Share with other pages**. If other pages have a part that is
   exactly the same, theirs becomes this part too.
2. On a page without it, select **Insert…** (Ctrl+I, or Cmd+I on a Mac), type its name and press Enter.

After that, change it on one page, and it changes on all pages. One undo takes the change back on all pages. Layers writes "(shared)" after
its name, and Properties says in how many places it is.

- To change its name, use **Shared as**. The name has small letters, digits and `-`.
- To make it different on one page, select it there and press **Stop sharing here**. The other pages keep theirs.
- A shared part cannot have another shared part in it.

## Pages that show data

A collection keeps what people send through your forms ([The backend](backend.md)). A page can show it.

1. **Say who can see it.** In the Backend area, select the collection. "Pages may show its rows to" starts with nobody. The page must be
   for the same people, or for fewer. To set this, select nothing, and use "Who may see this page" in Properties.
2. **Make a page for one row,** if each row must have its own page. Add a page. With nothing selected, select the collection below "Shows one row
   of" in Properties. Then Insert… (Ctrl+I) has a "Value:" for each field. The title of the page can use the fields too: `{title}: Second Kettle`.
3. **Make the list.** On another page, select the place. Then select Insert…, "Rows of" and the collection. Select an element in the
   new list, and use Insert… to add more values.
4. **Say which rows you want, and in which sequence.** Select the list, and look in Properties. For example, show only the rows that are
   late, or only the rows of the person who is signed in. You can also set how many rows show before a link to more, and the words for an empty list.

The canvas shows three rows with examples, with thin lines around them. The examples are never in your site. `webcraft-cli serve` puts the real
rows in ([Serving](serving.md)).

| You want | Do this |
|---|---|
| A number or a sum | "How many … there are" in Insert… |
| A calendar | "A month of …" in Insert…. The collection must have a day in each row, and a page for one row |
| A search field | Make a form with a text field and no action. Then "Which rows" has "It has the words typed in" that field |
| A form that changes a row | Put it on the page of one row. "Starts with" of each field says which value it has first |
| A list of rows to select from, for example all contacts | "Its choices" of the choice list |

## Write in Markdown

Markdown is fast when you write much text. Insert › Text › Markdown text adds a block. Select it, and type in the Markdown field in Properties:

| You type | You get |
|---|---|
| `## A heading` | A heading |
| `*italic*`, `**bold**`, `~~struck~~`, `` `code` `` | These styles |
| `[a link](https://example.com)` | A link |
| Lines that start with `-` or `1.` | A list |
| Lines that start with `>` | A quote |
| Three backticks before and after | Code |
| A table as on GitHub | A table |

WebCraft keeps your text exactly. The exported page has real headings, lists, tables and links.

- **Paste.** Go to the page or to Layers, not to a text field, and press Ctrl+V (Cmd+V on a Mac). If the text looks like Markdown, it becomes Markdown
  text. If not, it becomes a paragraph. To decide this yourself, use Edit › Paste as Text or Edit › Paste as Markdown.
- **HTML does not work in it.** `<b>` shows as the characters that you typed.
- **A link that starts a script** (`javascript:`) shows only its words. Problems tells you.
- **Pictures** show only their alt text now.
- **Problems looks into it too.** For example, it tells you if a `###` comes directly after the main heading of the page.
- **The canvas** shows the result, but it does not draw bold text thicker. The page has it. To change the text, use Properties.
- **The distance** between the blocks is the gap of the element, in Layout, "In a row or column". A new one has 12 px.

### Lists from an outline file

An OPML file is an outline, for example the subscriptions of a podcast app. Insert › Parts › Outline from OPML… opens one and makes a list with
levels. Each line becomes an item. If the line has a page, the item links to it. If it has a feed, a second link, "Feed", goes there.

WebCraft gets nothing from these addresses. The status line tells you what it could not keep.

File › Export List as OPML… does the opposite: it writes the selected list as an outline, for a podcast app or a feed reader.

## Audio and video

Insert › Media › Audio or Video file adds a player for a file of your own site. It never starts by itself, and it gets nothing from other sites.
For a YouTube video, use Insert › Parts › Widget….

1. Save the site first, so that it has a folder.
2. Select the player. In Properties, use **Add a file…**. WebCraft copies the file into the folder `media/` of the site.

You can also type the path of a file that is in the folder. A new player has the path `media/audio.mp3` or `media/video.mp4`. While the file is
not there, Problems tells you.

| In Properties | What it does |
|---|---|
| **Title** | Shows below the player. A screen reader says it |
| **Files it plays** | One path on each line. The browser tries them in this sequence |
| **Poster** (only video) | The picture before the video starts. **Choose a poster…** copies one into the site |
| **Add a captions track** (only video) | Adds a WebVTT file beside the first file: `media/talk.mp4` gets `media/talk.vtt` |
| **Add a track from a file…** | Copies a WebVTT file into the site. It also takes an SRT file, and changes it into WebVTT |
| **Transcript** | A page of your site (`/talk-transcript`) or a file in its folder. The link is below the player |
| **Starts again when it ends** | The player repeats |
| **This has no speech** | For music, or for a video with no sound |

**Which files work:** MP4 works in each browser for video, and MP3 or M4A for audio. WebCraft also takes WebM, Ogg, Opus, FLAC and WAV.

**Each track** has a kind (captions, subtitles, descriptions or chapters), a language, and a label for the menu of the player. You also say if it
is on at the start.

If there is speech, Problems asks for a transcript of an audio file. For a video, it asks for captions, and for descriptions or a transcript. This is a rule of WCAG, and it
counts for the accessibility rating.

The canvas draws the player with its title. The preview in the browser plays it.

**For many files,** Insert › Parts › Widget… › Audio playlist adds a list with three players. Give each player your file. The list is made for music. For speech, remove the tick at "This
has no speech" on each one, and add the transcripts.

**When you open a folder of HTML,** its `<audio>` and `<video>` players become these players, if they play files of the site. A player that started by
itself does not do that any more, and the report tells you. A player for a file of another site stays as HTML code. The export does not write "This has no speech"
into the HTML, so set it again after you open an exported site.

## Carousels

A carousel shows one slide at a time. Insert › Media › Carousel adds one with three slides. Above them are the buttons Previous slide and Next slide. It never
moves by itself.

- Each slide is a box with a line of text. Put a picture and its caption in it, or something else.
- Add or remove slides in Layers. A carousel has 2 to 30 slides.
- In Properties, **Label** says what the slides are, for example "Projects". Screen readers say it, but the page does not show it.

The canvas draws the buttons, "1 of 3" and the first slide. To change a different slide, select it in Layers.

If the page has no script, or on an onion site, there are no buttons. A person can still go to each slide: they scroll, or use the arrow
keys or Tab.

## Change text on the canvas

1. Select an element that has text.
2. Press Enter, or click it two times. You can now type in the text.
3. Type. The page changes while you type.
4. Press Enter to keep the change, or Escape to go back to the old text. Shift+Enter starts a new line.

One change is one undo step.

## Position, size and distance

- **Position.** In a drawing, drag the box, or select it and use the arrow keys. In all other layouts, move the element in Layers.
- **Handles.** Select an element. The handle on its right edge sets the width. The handle in each edge sets the padding. Drag a handle, or
  use the keyboard:

  | Keys | What they do |
  |---|---|
  | H, Shift+H | Go to the next or the previous handle |
  | Arrow keys | Change the value |
  | Shift+Arrow | Change it by 8 px |
  | Enter, Escape | Keep the change, or cancel it |

  The status line says the name and the value of the handle.
- **Properties.** The groups Layout, Size, Style and Text style have the same values as fields. They also have direction, wrap, alignment, gap,
  height, background, text color, font size, weight, and the position of the lines (start, middle or end).

## On a phone, and with a finger

When the window is less than 720 px wide or less than 480 px high, WebCraft shows one area at a time. The bar at the bottom has a tab for each
area. Tap a tab to open its area. If you do not see a tab, move the bar to the side. View in the menu bar turns more areas on.

**Undo** and **Redo** are at the top right. When you hold the phone on its side, they are at the bottom right.

With a finger on the canvas, at each window size:

- **Tap** to select an element.
- **Tap two times** to edit its text.
- **Drag** to scroll the page.
- **Press the selected element until its name shows above your finger, then drag** to move it. In a drawing, the same action draws a box.
- **Drag a handle** of the selected element to change its width or its padding.
- **Move two fingers apart** to see the page larger, and together to see it smaller. Move them side by side to move the page.
- **Zoom in**, **Zoom out** and **Fit** above the page do the same work. The zoom does not change your site or the width of the page.

While you edit a text in a small window, **Done** and **Cancel** are above the page. Done keeps the new words. Cancel puts the old words back. When the
keyboard of the phone opens, the line that you edit stays in view. The bar at the bottom goes away until the keyboard closes.

You can do all of this without a press or a drag: Edit has Move Up, Move Down, Move Out and Move In, and Properties has the sizes.

## Breakpoints

A breakpoint is a width where the layout can change, for example 768 px.

1. The canvas starts at 375 px, the width of a phone. This is below each breakpoint.
2. Change the width with the field above the canvas, with the Smallest button, or with a button of a breakpoint.
3. You can also drag the handle on the right edge of the page. With the keyboard, use the arrow keys, Page Up and Page Down for larger steps, Home and End.
4. Change the layout or the size. The change is for the breakpoint of your width. Properties says which one: "Changes apply to". Below the first
   breakpoint, a change is for all widths.
5. Add, change and remove breakpoints in Site › Site settings…. WebCraft does not remove a breakpoint while an element uses it.

## Drawings

In a drawing, you put boxes in any place. Select a drawing, or a box in one. Insert › Parts › Drawn box… then adds a box.

After that, select Edit › Lay out drawing… (Ctrl+L). WebCraft
proposes a real layout from your drawing: rows, columns or a grid. It tells you what it changed. You accept it or cancel.

## What it cannot do yet

- On the canvas, a link, a button or an image in a usual layout is as wide as its parent. In a browser, it is only as wide as its content.
  In stacks and grids, the canvas is correct.
- In the window, you cannot set the inputs of a page that shows data, or its feed. The site file can have them
  ([Serving](serving.md#pages-that-show-data)).
