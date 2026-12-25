# Working with an agent

`webcraft-cli mcp` serves [MCP](https://modelcontextprotocol.io) over stdio, so an AI agent can edit
the site you have open in the WebCraft window, the way the other Craft apps work with agents: every
change shows in the window, is said in its status line ("An agent: Added: Box (after Intro)") and is
one undo step like any change of yours. Add it to an MCP client as a command, with no port, token or
folder in its configuration:

```json
{"mcpServers": {"webcraft": {"command": "webcraft-cli", "args": ["mcp"]}}}
```

The tools (each says in its description what it changes; none takes a file path, and none can hand a site over, unlock a part or make anything live):

| Tool | What it does |
|---|---|
| `outline` | The site's pages, the open page, the selection, and a page's element tree with paths, tags, names and text excerpts. Reads only. |
| `get_element` | One element, as the site file holds it. Reads only. |
| `apply` | An array of the commands above, all or nothing; each is one undo step. Changes the site. |
| `undo` | Undoes the last change in the window. Changes the site. |
| `redo` | Redoes it. Changes the site. |
| `select` | Selects an element, opening its page first, so you see what the agent means. Moves the selection and the open page only. |
| `check` | The problems `check` finds, with pages and paths. Reads only. |
| `fits` | What the editor offers for the selection (or an element): where Insert would put each item, which moves work, which tags it can become, and why not. Reads only. |
| `page_html` | A page's HTML and the stylesheet as export writes them, from memory. Reads only; writes no file. |
| `review_notes` | The reader's notes you opened in the window (File, Open Notes…), each with a stable `note_id`, and what accepting it would do. Reads only; it opens no file. |
| `accept_note` | Accepts one proposal from `review_notes` (a blank's words, or a picture saved under `images/` and shown in its slot); one undo step. Changes the site. |
| `dismiss_note` | Puts one note away for the session. Changes nothing in the site. |
| `pages` | Every page's sections and elements, each with its path, name, kind, words and whether it may be changed. Reads only. |
| `find` | Elements whose visible words contain some text, on any page, ignoring case. Reads only. |
| `change_text` | An element's words, or a link's address. One undo step. Changes the site; a locked part refuses with a sentence. |
| `replace_picture` | Asks the person, in their window, to choose a new picture; you never name a file. Changes the picture only once they choose. |
| `add_section_like` | Copies an element right after itself and selects the copy. Changes the site. |
| `make_draft` | Makes a private draft on the host the person connected; the link comes with `publish_status`. Never the live site. |
| `ask_to_publish` | Shows the person "Claude asks: make draft N the live site?" and returns at once. Changes nothing itself; only their confirm button does. |
| `publish_status` | Whether the last question is waiting, approved or declined, what came of it, and the latest draft's link. Reads only. |
| `ask_to_put_back` | The same question for an older version. Changes nothing itself. |
| `versions` | The host's versions and their states. Reads only. |
| `site_guide` | The site guide (`SITE-GUIDE.md`) as text, also served as the resource `webcraft://site-guide`. Reads only. |
| `list_widgets` | The catalogue's widgets, each with its rating (a code like `AS54`: accessibility 0 to 5, security 0 to 4, `X` not rated, letters for facts), what it means in words, who gets to see a visitor's data because of it and the day it was rated; `min: "AS32"` keeps those at or above it on both digits. Every digit is decided by checks a machine ran. Reads only. |
| `insert_widget` | Places a widget as Insert, Widget… does, so the document judges where it goes. Changes the site; a locked part refuses with a sentence, and anything that brings another party in is refused: those are added in the window. |
| `site_rating` | How the site rates: its code, the words, the part that sets each digit and each page's code. Reads only. |

Agents get in only while you allow it. Edit → Preferences… has *Let agents use this window*, off
until you turn it on, and what to do when WebCraft is closed: open it, or say that it is closed.
Where the suite's agents flag is on, the ArtCraft Launcher's *Let AI agents use Craft apps* switch
must name WebCraft as well. Turn either off and the next call is refused. While an agent has used the window lately its title says
*Agents connected*. The window listens on loopback only; the control token is in a file only you can
read, in WebCraft's settings folder, and nowhere else.

Opening, saving, exporting and importing files, and working without a window, wait for the suite's
shared folder lock (RFC-0015, `confine` in craft-libs): `webcraft-cli mcp --headless`, and a call
with no window, answer with one sentence saying so.
