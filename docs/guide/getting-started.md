# Getting started

This page takes you from nothing to an exported site: install WebCraft, find your way around the window, change something, save it
and write it out as files.

## What you need

- WebCraft, installed. The [README](../../README.md#install) says how.
- A site to open. Use one from `docs/examples/`, or start with the empty page WebCraft opens on.

On macOS, use Cmd where this guide says Ctrl.

## The window

WebCraft is one window with a menu bar (File, Edit, Insert, Site, View, Help) and these areas:

| Area | What it holds |
|---|---|
| Pages (left) | The site's pages. Moving through the list opens each one. |
| Layers (left) | The open page as a tree of elements. Pick, move, duplicate and delete here. |
| Canvas (middle) | The page, drawn the way a browser lays it out, at the width you choose. |
| Properties (right) | The picked element's words, link, layout, size and style. With nothing picked, the page's own settings. |
| Code (bottom) | The HTML and CSS that export writes, with the picked element's lines marked. Read only. |
| Problems (bottom) | What to mend before the site is ready, including accessibility. |

Other areas open from the View menu: Notes, Publish, Files and Backend. Each is covered in its own page, listed in the
[guide index](index.md).

<!-- screenshot: the whole window with a site open, areas labelled -->

The text on the canvas is approximate. The status line says so: "Preview: text widths are approximate." Export, not the canvas, is
the truth.

## Open and save

1. Choose File › Open… (Ctrl+O) and pick a `.webcraft` file. File › Open Recent lists the last five.
2. Choose File › Save (Ctrl+S) to keep your work. File › Save As… (Ctrl+Shift+S) saves under a new name. File › New (Ctrl+N) starts an
   empty site, and File › New from a Sample… starts from one of [the samples](../../samples/README.md).

File › Open Site Folder… opens a folder of HTML files, such as a site WebCraft exported earlier. If a file can't be opened, the
message says where the problem is and why.

Every change can be undone: Edit › Undo (Ctrl+Z) and Redo (Ctrl+Shift+Z, or Ctrl+Y). Typing in one field is one undo step.

## Your first edit

1. In Layers, press the arrow keys until a heading is picked. You can also click it on the canvas.
2. Press Tab until you reach Properties, or press F6 to move to the next area. Find Text and type new words.
3. Watch the canvas and the Code area change as you type.
4. Open Problems (View › Problems, Ctrl+Shift+M) and see whether the page has anything to mend.
5. Save with Ctrl+S.

<!-- screenshot: Properties with the Text field, canvas showing the new heading -->

## Export

1. Choose File › Export… (Ctrl+E).
2. Pick how to write the site: plain HTML and CSS, or a project for a framework. Choose Next.
3. Pick a folder and write the files.

[Exporting](exporting.md) explains each format and how to write into a project you already have.

## Keyboard basics

Everything in WebCraft works without a mouse.

| Keys | What they do |
|---|---|
| F6 and Shift+F6 | Move to the next and previous area |
| Ctrl+Shift+K | Show or hide Code |
| Ctrl+Shift+M | Show or hide Problems |
| Ctrl+I | Insert…, a search list of what you can add here |
| Delete, Ctrl+D | Delete or duplicate the picked element (in Layers) |
| Alt+Up, Alt+Down, Alt+Left, Alt+Right | Move the picked element (in Layers) |
| Enter | On the canvas: edit the picked element's text, or go to Properties |

View › Left Area Larger, Smaller and the matching items for the right and bottom areas resize the areas without dragging. Edit ›
Preferences… holds the editor's Language (the system's unless you choose another; only English so far) and the switch that lets an AI
agent use the window ([Working with an agent](agents.md)).

## Not yet

- The browser version is a preview. It can't publish or run agents, and a screen reader can't use it yet
  ([gap 8](../dogfood/quiet-ledger.md)). The desktop app can.
- Tooltips and a first-run tour are planned ([`docs/alpha.md`](../alpha.md), section 3).
