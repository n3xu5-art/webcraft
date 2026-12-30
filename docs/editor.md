# The editor (WC-07)

**State:** designed 2026-11-18, not built. Briefs WC-07a onwards in `docs/gaps.md`. This is the
first part of WebCraft people see, so it's where the suite's accessibility rules (`AGENTS.md`)
start to bite: every control below is named, reachable from the keyboard, and tested through its
accessibility tree, from the first brief that adds it.

## 1. What the first editor does

Open or start a site, see a page laid out the way a browser would lay it out, at any width; pick
elements in a layer tree or on the canvas; change their tag, text, alt text, link, layout, size
and colours; add and remove elements and pages; see the HTML and CSS it will write; save the
`.webcraft` file and export the folder. Drawing boxes freely and turning them into layout with
reflow (`docs/reflow.md`) comes at the end of this list, because everything before it is needed to
see and fix what reflow proposes.

**Not in the first editor:** the web build (it comes after, §9), images as real files (until
assets exist, an image shows as a box with its alt text), fonts beyond the default, editing the
code view, opening existing HTML (WC-08), design tokens (WC-05).

## 2. Crates, and why the edges are where they are

| Crate | What | Depends on |
|---|---|---|
| `crates/model` | The site (exists) | — |
| `crates/style` (new) | **Resolving** an element's layout, size and style at a width into typed values; the one place that knows what the model means in CSS terms | model |
| `crates/export` | Writes files (exists); its CSS comes from `style` | model, style |
| `crates/reflow` | Drawing to layout (exists) | model |
| `crates/edit` (new) | The document being edited: the site, the open page, the selection, commands, undo. No UI | model, export (check), reflow |
| `crates/preview` (new) | Lays a page out at a width, from `style`, with `taffy`; returns a box per element | model, style, taffy |
| `crates/ui` (new) | The egui panels; reads `edit`, sends it commands | edit, preview, export, craft-libs shell crates |
| `apps/webcraft` (new) | The desktop window: eframe, the shell crates, files | ui |
| `crates/mcp` (new) | The schemas of a command and of a file for agents and scripts; the MCP tools and the CLI's side of the open-window route (WC-11b) | craft-mcp-server, craft-control |
| `apps/webcraft-cli` | The command line (exists): export, check, apply, import, schema, mcp | model, export, edit, import, mcp |

Two rules hold the edges:

- **One meaning for the model.** Today the exporter turns layout and sizes into CSS text inline.
  The preview has to reach the *same* answer, or the canvas lies. So that knowledge moves into
  `crates/style` as typed values (`display`, flex direction, gaps, track list, width rule, and so
  on, for a given width), and both the CSS writer and the preview are thin readers of it. The
  golden files must not change when that happens: they're the proof (WC-07b).
- **Everything that changes the site is a command.** The UI never edits the model directly. It
  sends `edit` a command; `edit` applies it, records undo, and says what changed. So keyboard,
  menus, the canvas, and later the command line, a control channel and the web build all share one
  path, as the other Craft apps do with their command registries. `edit` has no egui in it and is
  tested without a window.

## 3. The canvas: laying a page out like a browser

The canvas is a preview of the exported page, not a drawing of shapes. A box is where the browser
would put the element, at the width you're looking at.

- **Layout engine: `taffy`** (MIT, 0.15). It implements CSS block, flexbox and grid layout to the
  specification, which is what the exporter writes. Nothing in craft-libs lays out CSS; FigCraft's
  layout crate models its own auto layout and is an app crate WebCraft can't depend on; writing
  our own subset would drift from what browsers do. Default features without `parse` (that one
  pulls in an MPL-2.0 CSS parser, which needs a maintainer's approval to vendor and which we don't
  need: we hand `taffy` typed styles from `crates/style`, never CSS text). This is the second way
  of laying out CSS in the suite, so its reason is written here, and the choice is offered upstream
  with the rest of WebCraft (house rule 16 asks for the gap to be documented).
- **The browser's own defaults.** Browsers give `body` an 8 px margin, headings and paragraphs
  margins in `em`, lists a 40 px indent, and headings larger sizes. Those would fight the gaps and
  padding the designer set, and the preview would have to imitate each one. So the exported
  stylesheet starts with a short reset (margins 0 on `body`, headings, `p`, lists, `figure` and
  `blockquote`; lists indented 24 px; heading sizes in `rem`, so they don't depend on the parent),
  and `crates/style` holds those base rules and the heading sizes as typed values, written by export
  and read by preview. Line height is 1.2 in both; other font sizes inherit, as CSS does.
- **What the preview can't do yet: inline layout.** `taffy` lays out blocks, flex and grid, not
  lines of inline boxes. A link, button or image sitting directly in normal flow is as wide as its
  parent in the preview, where a browser shrinks it to its content. Inside a stack or grid, which
  is where reflow puts things, children are blocks in both and they agree. The difference only
  changes where such an element can be clicked on the canvas. (Found reviewing WC-07c.)
- **Checked against a browser** (2026-11-18, the slice site at 1024 px): every box that doesn't
  depend on text width matched to 0.1 px (header, `h1`, intro, both cards, the list's indent).
  Text widths differ, as expected with the fixed test measure.
- **Text** is measured and drawn with egui's text layout, through a small `MeasureText` trait in
  `preview`, so tests use a fixed-width measure and the app uses egui's. The canvas uses the
  default sans-serif; export adds `font-family: system-ui, sans-serif` on `body` so the two start
  closer. The canvas will never match every browser's fonts exactly, and the status bar says so
  once: "Preview: text widths are approximate."
- **Width.** The canvas shows the page at one width at a time, with a handle on its right edge.
  Dragging the handle resizes live, and the page reflows as you drag (what people liked most in
  this kind of tool). The handle is also a slider for the keyboard (arrows by 1 px, Page Up and
  Down by 16, Home and End to the narrowest and widest), and a field in the toolbar takes a number.
  Breakpoints are marked on the ruler above the canvas; clicking one jumps to it.
- **Where it starts:** 375 px, a phone's width, below every breakpoint. Since edits apply at the
  breakpoint the width is in, starting wide would send a first edit silently into the largest
  breakpoint's overrides; starting narrow keeps it mobile first. (Decided reviewing WC-07g.)
- **Text comes placed.** The preview returns each element's font size (inherited as CSS does)
  and the box its text was laid out in, inside padding and list indent, so the canvas draws text
  where the layout put it and never re-derives either. Text colour is inherited in the canvas,
  the only place that needs it.
- **Which breakpoint edits go to.** Edits to layout and width apply at the breakpoint whose range
  contains the canvas width: below the first breakpoint, the base styles; at or above one, that
  breakpoint's overrides. The properties panel says which, in words ("Changes apply from 768 px
  up"), never by colour alone.
- **Drawing:** boxes and text with egui's painter, from `preview`'s boxes. The selected element has
  an outline and handles; hovered elements a thinner outline. Images draw as a box with their alt
  text (or "Decorative image") until assets exist.

## 4. The window

From left to right, with the code view below the canvas (the Notes area, when shown, is below it too, after Problems):

| Area | Pattern (WAI-ARIA APG) | Holds |
|---|---|---|
| Pages | list box | The site's pages; add, rename (slug checked as you type), remove, reorder |
| Layers | tree view | The open page's element tree: tag and name per row, expand and collapse, move with Alt+Up/Down and Alt+Left/Right (out of / into the previous sibling), delete, add child |
| Canvas | a drawn surface (§5) | The page at the chosen width |
| Properties | form groups | Element (tag, name, text, alt, link), Layout, Size, Style, each a labelled group |
| Code | two read-only text areas, HTML and CSS | The page's output; the selected element's lines highlighted and scrolled into view |
| Problems | list | `check`'s warnings for the site; Enter selects the element |
| Notes | list box, with Accept and Dismiss buttons | A reader's notes a person opened (File → Open Notes…), shown by View → Notes; its heading says how many wait (WC-16c, `docs/design.md` §14.4) |

Menus come from `craft-menu` and shortcuts from `craft-keymap`: File (New, Open, Save, Save As,
Export…), Edit (Undo, Redo, Delete, Duplicate), Insert (each tag, as a child of the selection or
after it), View (Code, Problems, zoom, each breakpoint), Help. F6 moves between areas, as the
house rules ask. Esc in the canvas clears the selection and returns focus to the layer tree.

**Insert places where it fits.** A new element goes after the selection when it fits there;
otherwise at the end of the selection's children (so choosing "List item" with an empty list
selected adds its first item); otherwise nowhere. With nothing selected it goes at the end of the
page. The status line says which ("Added: List item (inside List)"). An Insert item is enabled only
when one of the two places fits, and Delete, Duplicate and the four moves only when the document
would accept them. The Tag box lists every tag but greys those the element can't become, with the
refusal as the option's description and hover text. What fits is never worked out by the editor: it
tries the command on a copy of the document and reads the answer, once per selection and change.

**Changing a tag** to one that needs something the old one didn't (an image needs alt text or
"decorative"; a link needs a target; a header cell needs a scope) opens a small dialog asking for
it, so the model never holds an image without an alt decision (`AGENTS.md`). Changing away keeps
the text and children.

**Agents in the window (WC-11b).** An AI agent reaches the open window through `webcraft-cli mcp`,
on craft-control's loopback channel (`README.md`, "Scripts and agents", has the tools). The window's
side is `App::control(method, params)`: a plain function of the editor that runs a tool on the open
document, called on the window's own thread for each request that arrives. It changes the site only
through `App::apply`, the call the menus make, so `Document::apply` is the one judge; what fits where
is the same trial as Insert's. Each change is said in the status line ("An agent: Added: Box (after
Intro)"), is one undo step per command, and a refused command in an `apply` puts the whole call
back. While the person has a dialog open, the tools that change anything wait. The desktop app
listens only while the person allows it (Edit → Preferences…, off until turned on; and, where the
suite's agents flag is on, the ArtCraft Launcher's switch),
with a fresh token in an owner-only file, and stops and removes its connection file when either is
turned off and when it quits. The window title says *Agents connected* while an agent has used the
window in the last five minutes: the control server counts no connections, so use is what shows.
No tool opens, saves, exports or imports a file; those wait for the suite's shared folder lock
(WC-11c).

## 5. Accessibility of the editor itself

The bar is the suite's (WCAG 2.2 AA as applied to software). What's particular here:

- **The canvas publishes nodes.** Each element's box is an AccessKit node with the role its tag
  implies (heading with level, link, button, image with its alt, list, landmark), its bounds, and
  whether it's selected. A screen-reader user can move through the canvas as through a page, and
  Tab/Shift+Tab move the selection in reading order. Selection changes are announced through a live
  region ("Selected: heading level 1, Title").
- **Nothing is drag-only.** Moving elements: the layer tree's keyboard moves. Resizing the canvas:
  the slider and field. Drawing (§8): a dialog takes x, y, width and height.
- **Every new control comes with an `egui_kittest` test** that drives it by keyboard and asserts
  roles, names, states, focus and announcements, with the accessibility check on. A brief isn't
  done without them.
- Both themes, high contrast and the system text size are followed through egui and `craft-ui`.

## 6. `edit`: the document, commands and undo

- `Document { site, path: Option<PathBuf>, page: usize, selection: Option<ElementPath>, dirty }`,
  where `ElementPath` is the list of child indices from the page body down (`[1, 0, 2]`).
- `Command` is an enum: add an element (tag, where), delete, duplicate, move (to a new parent and
  index), set tag (with what the new tag needs), set name, text, alt, link, layout, width, height,
  style, set an override at a breakpoint or clear it, add/rename/remove/move a page, add/edit/
  remove a breakpoint, apply a reflow proposal (§8). Each carries everything it needs; applying one
  is `fn apply(&mut Document, Command) -> Result<Change, EditError>`.
- **Undo** keeps whole snapshots of the site before each command, up to 200, which is simple and
  correct for sites of this size (a hundred elements a page clones in microseconds). If profiling
  ever says otherwise, the model moves to shared pointers then. Typing in one text field is one
  undo step, not one per letter: the UI gives every command from one focus of one field the same
  `group` number, and a command whose group matches the previous one replaces its result without
  a new snapshot. No clocks in `edit`, so it stays testable.
- **Pages and their links.** Renaming a page's slug rewrites every link to it, across the site, in
  the same command (one undo step), so a rename never breaks a link. Removing a page is refused
  while another page links to it, naming the first link found, as removing a breakpoint is refused
  while an element overrides it. (Found while building WC-07a.)
- Commands are refused, not half-applied: an invalid slug, a move into its own descendant, a
  path that doesn't exist, a breakpoint id in use. The refusal says why in a sentence the UI shows.
- Saving goes through `model::file`; export through `export::write_to`; both report errors as
  sentences. Before saving or exporting, `check` runs and its problems show in Problems; they
  never block.

## 7. The code view

The HTML and CSS come from `export`, regenerated after each command (a page is small; if this ever
shows up in a profile, regenerate when the code view is visible only). To highlight the selected
element, `export` gains `export_page_with_map`, which also returns, for each `ElementPath`, the
line range of its HTML and the line ranges of its CSS rules. It's a second return value of the
same writer, not a second writer. Read-only for now; editing the code and reading it back needs
the HTML reader (WC-08).

## 8. Drawing, and reflow in the editor

- **Model:** `Layout` gains `Free`: "drawn, not laid out yet". Children of a `Free` element carry
  `drawn: Option<Rect>` (a new `Element` field, `None` everywhere else). Export refuses a site with
  any `Free` element, naming it (`ExportError::NotLaidOut`), and `check` warns about it. The
  canvas draws `Free` children at their drawn positions, with a dashed outline and the label "Not
  laid out yet".
- **Drawing:** a Draw tool (and Insert → Box at…) adds a `div` with a drawn rectangle inside the
  selected `Free` element; making an element `Free` keeps its children's current boxes as their
  drawn rectangles, so you can rearrange and lay out again.
- **Lay out:** a button on a `Free` element runs `reflow::propose` on its children's drawn
  rectangles and shows the proposal as an overlay: the new layout's lines and gaps, new groups
  outlined and named, notes listed in words ("The gaps were uneven: 20, 20 and 36 px. They'll all
  be 20 px."). Accept applies it as one command (layout, order, new groups as `div`s, sizes, and
  `drawn` cleared); Cancel leaves everything as it was. "Can't tell" shows its reason and which
  elements, and selects them.
- **Images** get `Max(drawn width)` on accept, and **empty elements** keep their drawn size
  (`Max(drawn width)`, `Px(drawn height)`), because reflow sees neither tags nor content
  (`docs/reflow.md` §4; found in WC-07k's review, WC-07l).

## 9. The web build

Like the other Craft apps, WebCraft should run in the browser from the same Rust (a
`apps/webcraft-web` with eframe's web runner and the suite's host bridge, `craft-web-host`, which
n3xu5's Drive already uses). The first editor keeps that possible: `ui` and `edit` don't touch the
file system or threads directly (files go through a small trait the desktop app implements with
`craft-dialogs` and the web app with the host bridge). The live-site editing asked for on
artcraft#2220 builds on the web build plus WC-08.

## 10. Dependencies and pins

- All craft-libs crates on **one revision** (the one `craft-html` is pinned to, moved forward
  together), and the workspace copies that revision's `[patch.crates-io]` block for egui and its
  family (craft-libs pins egui 0.37 to ArtCraft's fork), as FigCraft does. A second egui would not
  link with `craft-ui`.
- New third-party crates, each checked against the licence allowlist in the brief that adds it:
  `taffy` (without `parse`), `eframe`/`egui`/`egui_kittest` (through the patch), and whatever the
  shell crates bring.
- **Disk:** an egui and wgpu build is several gigabytes of `target/`. The laptop had 23 GB free on
  2026-11-18; run `bin/devops-clean.sh` (dry run first) before the first app brief.

## 11. The order of work

1. **WC-07a `edit`** (no UI): document, commands, undo, with tests. Takes any reviewer.
2. **WC-07b `style`**: move the exporter's layout knowledge into typed resolution; golden files
   unchanged. The strongest model reviews it (it changes the exporter's core).
3. **WC-07c `preview`**: `taffy` from `style`, a box per element, at a width; tests with a fixed
   text measure.
4. **WC-07d the window**: eframe, the shell crates, menus, open/save/export, empty panels, F6, with
   kittest tests. Needs its own brief written once 07a–07c are in, against the craft-libs revision
   chosen then.
5. **WC-07e** the layer tree, **WC-07f** properties, **WC-07g** the canvas, **WC-07h** the code
   view and its map, **WC-07i** pages, problems and site settings, **WC-07j** drawn elements in the
   core crates and **WC-07k** drawing and Lay out in the editor (one step until 11-19; the core half
   changes six crates and the file, so it is reviewed apart from the interface).
   Each gets its brief when the one before it lands, because each depends on what the window turned
   out to be. (Layers and properties were one step until 11-18; they're two different patterns, so
   they're two briefs.)

## 12. Names users see

Area and command names here are ordinary words other tools also use for their own features
(Pages, Layers, Properties, Code, Problems, Draw, Lay out, Insert), which `standards/naming.md`
treats as fine. Any name that might belong to someone (a distinctive feature name) is checked and
recorded in `docs/feature-names.md` in the brief that first shows it.

## 13. A phone, and a finger (WC-18b)

**State:** designed 2026-12-30; WC-18b1 to WC-18b4 are built. The web build (WC-18a1, WC-18a2) is complete. The parts are WC-18b1 to WC-18b5 in
`docs/gaps.md`. Nova is not available for each choice, so this section gives the default for each one. §13.9 lists the choices that Nova
may want to change.

**The problem.** At 1280 px the window shows three columns and an area below them. At 800 px the column of the canvas becomes about 30 px wide
(`docs/dogfood/quiet-ledger.md`, gap 4). At 375 px there is no canvas. A finger on the page moves an element, so a person cannot scroll the
page with a finger.

**The goal.** A person with a phone can open a site, look at it, select an element, change its words, layout and colours, add and remove
elements, and save. The person does not need a keyboard, a mouse or a second hand. The desktop layout does not change.

### 13.1 When the narrow layout starts

The window uses the **narrow layout** when it is less than 720 points wide or less than 480 points high. The first limit is for a phone that a person holds
upright. The second limit is for a phone on its side, which is wide but only about 390 points high.

- The desktop window cannot be smaller than 720 by 480. Thus a person sees the narrow layout on a desktop only if they make the window larger with
  zoom (Ctrl and +) or if a window manager ignores the minimum size. In the two cases the narrow layout is the better one, because all of the
  contents stay in reach at a large zoom (WCAG 2.2, 1.4.10 Reflow).
- The layout comes from the size only. It does not come from the type of device, the name of the browser or the first touch. A layout that
  changes at the first touch would move the control from below the finger.
- The document, the selection, the undo steps and the open areas do not change when the layout changes. A person can turn the phone during an edit.
  If a field has the keyboard when the layout changes, its text goes into the site first.

### 13.2 One area at a time

```text
 Desktop, 720 points or more           Phone, less than 720 points

+----------------------------------+   +----------------------+
| File Edit Insert Site View Help  |   | File Edit Insert ... |  the same menus
+--------+----------------+--------+   +----------------------+
| Pages  |                | Prop-  |   |                      |
|        |     Canvas     | erties |   |     the one area     |
+--------+                |        |   |     that is open     |
| Layers |                |        |   |                      |
|        |                |        |   |     (the canvas      |
+--------+----------------+--------+   |     at the start)    |
| Code            | Problems       |   |                      |
+-----------------+----------------+   +----------------------+
| Selected: heading level 1, Title |   | Selected: heading ...|  the status line
+----------------------------------+   +----------------------+
                                       |Pages|Layers|Canvas|Pr|  the area bar
                                       +----------------------+
```

- **The area that shows is the area that has the keyboard.** The window already keeps that value for F6 (§4). The narrow layout draws
  only that area. Thus each command that moves the keyboard to an area also shows the area: F6, Enter on the canvas (Properties), a problem
  that opens the Backend area, and View › Notes.
- **Words are not lost.** When another area opens, the area before it draws one more time without the keyboard. A field, or a text that is open on the
  canvas, then puts its words into the site, as it does on the desktop when the keyboard leaves it.
- **The area bar** is at the bottom, where a thumb can reach it. It has one tab for each area that the View menu shows, in the F6 sequence. If the
  tabs are wider than the screen, the bar scrolls to the side, and the tab of the open area scrolls into view.
- **What collapses:** the left column, the right column and the bottom area. No area is removed. Each one gets the full width.
- **What stays:** the menus (the menu bar of craft-ui puts the titles that do not fit into "…"), the status line and the dialogs.
- The sizes of the three desktop areas are kept while the narrow layout shows, and they come back with the desktop layout.
- **The tour** (§4) puts its panel at the right. In the narrow layout it shows above the area, with the full width.

- **Undo and Redo** are beside the heading of the area. On a phone on its side they are at the end of the area bar, because the page needs the height.
- **The Code area** shows its two files one above the other, if the window is less than 720 points wide.
- **Dialogs** (`crates/ui/src/dialog.rs`) are as wide as the window and start at its top. What a dialog holds scrolls, and its last row, with the buttons that
  answer it, stays in view. A long list in a dialog has no scroll area of its own there. The rows of a list show two lines of text. A tablet gets
  the same dialogs while its keyboard is open. The field that has the keyboard keeps it when the box changes.
- **The note above the web build** has a button that closes it for that visit. It comes back at the next visit, because the next person can use a screen
  reader.

Rejected: *panels that slide over the canvas*. A panel that covers the page needs a second way to close, and a screen reader must
then know which of the two is active. *Two areas, one above the other* gives 150 points to each one when the phone keyboard is open.

### 13.3 A finger on the canvas

A finger and a mouse are different. A mouse has a wheel to scroll, and a finger does not. Thus a drag with a finger scrolls first.

| What the person does | What occurs | Without a finger |
|---|---|---|
| Tap | Selects the element | Tab, Shift+Tab, or the layer tree |
| Tap two times | Edits the text of the element | Enter |
| Drag | Scrolls the page, with its movement after the finger lifts | The wheel or the scroll bar |
| Press until the element shows its name, then drag | Moves the selected element, or draws a box in a drawing | Alt and the arrow keys; Edit › Move Up, Move Down, Move Out and Move In |
| Drag a handle of the selected element | Changes its width or its padding | H and the arrow keys; Properties |
| Drag the handle at the right of the page | Changes the width of the page | The slider and the Width field |
| Pinch with two fingers | Zooms the page in and out | Zoom buttons in the toolbar of the canvas |
| Drag two fingers | Moves the zoomed page in each direction | The scroll bars |

- **Press, then drag** starts after the time that egui uses for a long touch (0.8 seconds). A finger that moves before that time scrolls. A
  finger that lifts before that time taps. These rules are the same at each window size, so a finger on a laptop screen does the same as a
  finger on a phone. A mouse and a pen that acts as a mouse do not change.
- If the phone takes the touch away (a message that slides in, or the back gesture), the action stops. An element stays in its old place, and a
  drawn box stays where the finger left it.
- **Each gesture has another way** (the last column). A person who cannot hold, drag or pinch can do all of the work (WCAG 2.2, 2.5.1 Pointer Gestures and
  2.5.7 Dragging Movements).
- Zoom is a property of the view. It is not in the file, and it does not change the width of the page (§3), so it does not change
  which breakpoint an edit goes to.
- The scale goes from 25 to 400 percent (`crates/ui/src/canvas/zoom.rs`). The point of the page that is between the two fingers stays between them.
  **Zoom in**, **Zoom out** and **Fit** are in the toolbar of the canvas, with the scale in percent. Fit is the scale of a page that is not zoomed. In a
  wide window the three buttons show when the screen has been touched, so a window that has only a mouse does not change. They do not become grey at the
  limits, because a button that becomes grey loses the keyboard.
- Two fingers that only move the page do not zoom it. If the scale is less than 3 percent away from Fit, it is Fit.
- A second finger does nothing while the first one moves or draws an element, or drags a handle. When one of two fingers lifts, the other one does
  nothing until it lifts too, so the end of a zoom does not select or scroll. In a browser, eframe tells egui of a press and a release for each finger. The web
  build takes out those of the second finger (`apps/webcraft-web/src/touches.rs`).
- When a finger moved an element or a box near the edge of the canvas, the page scrolls below it, as far as the page goes.
- A tap on the page does not scroll it. If it did, the second tap of two could be on another element.

### 13.4 Text and the phone keyboard

- The text editor on the canvas (WC-23a) is a text field of egui, so the browser opens the phone keyboard for it. Enter on that keyboard completes
  the edit.
- A phone keyboard has no Escape key. Thus the narrow layout shows **Done** and **Cancel** above the page while a text is open. They are in the
  place of the toolbar of the canvas, so the page does not move.
- The phone keyboard covers about half of the screen. The browser tells only its `visualViewport`, on Android and on an iPhone. The page of the web
  build (`apps/webcraft-web/src/keyboard.rs`) gives the canvas the part that stays visible. The editor then has a lower window, and it scrolls the
  line with the caret into view, on the canvas and in Properties. `interactive-widget` is not necessary, because the default of Android is the same
  as the iPhone.
- The line must be in view before the frame shows. If not, egui tells the browser that no text is edited, and the browser closes the keyboard.
  Thus the page scrolls without an animation while something covers the window.
- A tablet that becomes less than 480 points high because of its keyboard keeps its layout: the limits of §13.1 use the size without the
  keyboard (`App::set_whole_size`). The area at the bottom (Code, Problems) does not show while the keyboard is open, unless the person types in
  it, because the page would get no room. The sizes of the areas come back when the keyboard closes.
- While the keyboard is open on a phone, the area bar does not show, because there is little room. It comes back when the keyboard closes.
  If less than 240 points stay above the keyboard (a phone on its side), the menus and the status line do not show too. The note above the
  editor goes out of view while a keyboard is open.
- Autocorrect of the phone must work in the field, and the editor must keep the text that is in composition.

### 13.5 Size of the touch targets

- In the narrow layout each control is **44 points** high or more: tabs, buttons, fields, rows of a list and rows of the layer tree. The minimum of WCAG 2.2 AA is
  24 by 24 CSS px (2.5.8). 44 is the AAA value (2.5.5), and phone makers recommend 44 to 48.
- The values come from the spacing of the style, in one place, not from each control (`crates/ui/src/narrow.rs`).
- A drop-down and a row of a menu come from craft-ui, which has two densities. The narrow layout uses the larger one, and the app's own sizes
  (`crates/ui/src/sizes.json`) make a control of that density 44 points high.
- A size handle on the canvas is drawn 8 points thick, as now. For a finger, the area that accepts the touch is 44 points. Where two of
  these areas are on the same place, the nearer handle takes the touch. A tap in the area (the finger moves 6 points or less) is a tap on the page.
- A finger does not point before it touches. Thus the handles of the padding show immediately when the element is 132 points or more in the two
  directions. In a smaller element they would cover the element. Inside the element, the area of the width handle and of the corner of a drawn box is not more
  than a third of the element, so that a finger can also press the element.
- A mouse gets the usual handles, also on a computer that has a touch screen.
- The handle at the right of the page is an exception. It is as high as the page, so an area on the page would take the drags that scroll. Its area becomes
  larger only to the outside. The slider and the Width field do the same work in 44 points.
- The size comes from the narrow layout and not from the touch, for the reason in §13.1. In a wide window with a touch screen the controls
  keep the desktop size (24 points or more).

### 13.6 Keyboard and screen reader

- The area bar is a tab list, with one tab for each area and the state "selected". Left and Right move between tabs and open the area. Home
  and End go to the first and the last tab. Tab goes from the bar to the next control.
- When a person opens an area from the bar with a finger or with Enter, the heading of the area gets the keyboard, as with F6. Then a screen
  reader says the name of the new area. With Left and Right the keyboard stays on the bar, as the pattern for tabs asks.
- An area that does not show is not in the accessibility tree.
- F6 and Shift+F6 continue to work with a keyboard that is connected to the phone or the tablet.
- **A limit that stays:** the web build publishes no accessibility tree (`docs/dogfood/quiet-ledger.md`, gap 8), so TalkBack and VoiceOver cannot
  read the editor in a browser. The page says so before the editor starts. This design does not remove that limit. The tests read the same tree
  that the desktop app publishes, so the narrow layout is ready when the web build gets its tree.

### 13.7 What stays for the desktop

The narrow layout does not remove a command. These areas open on a phone, but no work is planned to make them good there:

- the node view and the block view of a flow, and the three columns of the Backend area;
- the Code area with long lines (it scrolls to the side);
- a drawing with many boxes, and Lay out.

These need the desktop app at each size, because a browser cannot do them: publishing, the site folder, agents, Edit in browser, and the offline app
(§9).

### 13.8 The parts

| Part | What a person gets | Size |
|---|---|---|
| **WC-18b1** | One area at a time, the area bar, 44-point controls, and a finger that scrolls the page | first |
| **WC-18b2** | Text edits with the phone keyboard: Done, Cancel, and the line stays visible | second |
| **WC-18b3** | Dialogs and menus that fit a phone | third |
| **WC-18b4** | Zoom with two fingers and with buttons, and larger touch areas for the handles | fourth |
| **WC-18b5** | A run on real phones, with the problems that it finds | last, needs a person |

WC-18b1 is first because no other part can be used without it. Each part is complete alone, so a nightly build can include it.

### 13.9 The choices

These are defaults. Each one is easy to change.

1. The limits of 720 points and 480 points.
2. The area bar at the bottom, not at the top.
3. The canvas is the first area on a phone, not Pages.
4. A drag with a finger scrolls, and a press moves. The other possibility is that a drag on the selected element moves it immediately. That is
   faster, but the selected element is frequently a container that fills the screen, and then the page cannot scroll.
5. Controls of 44 points.
6. No separate phone app. The web build is the phone version. An app for the stores needs a signature and an account (Nova's rule about names
   applies there).
