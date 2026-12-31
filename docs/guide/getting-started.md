# Getting started

On this page, you install WebCraft, learn the parts of its window, change a page, save it, and export it as files.

## What you need

- WebCraft. The [README](../../README.md#install) tells how to install it.
- A site to open. Use one from `docs/examples/`, or start with the empty page that WebCraft opens.

On macOS, use Cmd where this guide says Ctrl.

## The window

WebCraft has one window. At the top is a menu bar: File, Edit, Insert, Site, View, Help. Below it are these areas:

| Area | What it has |
|---|---|
| Pages (left) | The pages of the site. When you move through the list, each page opens. |
| Layers (left) | The elements of the open page, as a tree. Select, move, duplicate and delete them here. |
| Canvas (middle) | The page, drawn as a browser shows it, with the width that you select. |
| Properties (right) | The text, link, layout, size and style of the selected element. If nothing is selected, the settings of the page. |
| Code (bottom) | The HTML and CSS that the export writes. It marks the lines of the selected element. You cannot type here. |
| Problems (bottom) | What to correct before the site is ready. This includes accessibility. |

The View menu opens other areas: Notes, Publish, Files and Backend. Each one has its own page in the [guide](index.md).

The width of the text on the canvas is not exact. The status line says so: "Preview: text widths are approximate." To see the exact page,
export it and open it in a browser.

## Open and save

1. Select File › Open… (Ctrl+O), then a `.webcraft` file. File › Open Recent has the last five.
2. Select File › Save (Ctrl+S) to keep your work.

| Menu item | What it does |
|---|---|
| File › Save As… (Ctrl+Shift+S) | Saves the site with a new name |
| File › New (Ctrl+N) | Starts an empty site |
| File › New from a Sample… | Starts from one of [the samples](../../samples/README.md) |
| File › Open Site Folder… | Opens a folder of HTML files, for example a site that WebCraft exported |

If WebCraft cannot open a file, the message says where the problem is, and why.

You can undo each change: Edit › Undo (Ctrl+Z). To do it again, use Redo (Ctrl+Shift+Z or Ctrl+Y). All that you type in one field is
one step.

## Your first change

1. In Layers, press the arrow keys until a heading is selected. You can also click it on the canvas.
2. Press Tab until you are in Properties, or press F6 to go to the next area. Find Text and type new words.
3. Look at the canvas and the Code area. They change while you type.
4. Open Problems (View › Problems, Ctrl+Shift+M). It shows if you must correct something on the page.
5. Save with Ctrl+S.

## Export

1. Select File › Export… (Ctrl+E).
2. Select the form of the export: plain HTML and CSS, or a project for a framework. Select Next.
3. Select a folder, and write the files.

[Exporting](exporting.md) describes each form. It also tells how to write into a project that you have.

## The keyboard

You can do everything in WebCraft without a mouse.

| Keys | What they do |
|---|---|
| F6 and Shift+F6 | Go to the next or the previous area |
| Ctrl+Shift+K | Show or hide Code |
| Ctrl+Shift+M | Show or hide Problems |
| Ctrl+I | Insert…, a list of what you can add here, with a search |
| Delete, Ctrl+D | Delete or duplicate the selected element (in Layers) |
| Alt+Up, Alt+Down, Alt+Left, Alt+Right | Move the selected element (in Layers) |
| Enter | On the canvas: change the text of the selected element, or go to Properties |

View › Left Area Larger and Left Area Smaller change the size of the left area. There are the same items for the right and the bottom area.

Edit › Preferences… has the language of the editor. WebCraft uses the language of your system, if it has it. Only English is there now.
Preferences also has the switch that permits an AI agent to use the window ([Work with an agent](agents.md)).

## What it cannot do yet

- The browser version is a preview. It cannot publish or run agents, and a person with a screen reader cannot use it
  ([gap 8](../dogfood/quiet-ledger.md)). The desktop app can do all of this.
- Short explanations beside the buttons, and a tour for the first start, are planned ([`docs/alpha.md`](../alpha.md), section 3).
