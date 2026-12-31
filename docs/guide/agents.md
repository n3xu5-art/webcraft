# Working with an agent

With `webcraft-cli mcp`, an AI agent can edit the site that is open in your WebCraft window. It uses
[MCP](https://modelcontextprotocol.io) over stdio, as the other Craft apps do.

You see each change in the window. The status line tells you about it, for example "An agent: Added: Box (after Intro)". Each change is one
undo step, the same as a change of yours. The other Craft apps work with agents in the same way.

## Connect an agent

Add WebCraft to an MCP client as a command. The configuration has no port, no token and no folder:

```json
{"mcpServers": {"webcraft": {"command": "webcraft-cli", "args": ["mcp"]}}}
```

## Allow it

Agents can use the window only while you allow it.

1. Choose Edit → Preferences…, and turn on *Let agents use this window*. It is off at first.
2. Choose what occurs if WebCraft is closed when an agent calls: WebCraft opens, or the agent gets the answer that it is closed.
3. Do this only if the agents flag of the Craft suite is on. In the ArtCraft Launcher, *Let AI agents use Craft apps* must name WebCraft too.

If you turn off the setting in step 1 or the switch in step 3, WebCraft refuses the next call. If an agent used the window a short time ago, the title of the window says
*Agents connected*.

The window listens on loopback only. The control token is in a file in the settings folder of WebCraft, and nowhere else. Only you can read
that file.

## The tools

Each tool says in its description what it changes. No tool takes the path of a file. No tool can give a site to another person, unlock a
part, or make a version live.

| Tool | What it does |
|---|---|
| `outline` | Shows the pages of the site, the open page and the selection. Shows the element tree of a page, with paths, tags, names and some of the text. Reads only. |
| `get_element` | Shows one element, as the site file has it. Reads only. |
| `apply` | Applies an array of [commands](command-line.md), all of them or none. Each command is one undo step. Changes the site. |
| `undo` | Undoes the last change in the window. Changes the site. |
| `redo` | Does it again. Changes the site. |
| `select` | Selects an element, and opens its page first. So you see what the agent means. Changes only the selection and the open page. |
| `check` | Shows the problems that `check` finds, with pages and paths. Reads only. |
| `fits` | Shows what the editor offers for the selection or for an element. This is where Insert puts each item, which moves work, and which tags it can become. If something is not possible, it says why. Reads only. |
| `page_html` | Shows the HTML of a page and the stylesheet, as an export writes them, from the site in memory. Reads only, and writes no file. |
| `review_notes` | Shows the notes of a reader that you opened in the window (File, Open Notes…). Each has a `note_id` that does not change, and says what occurs if you accept it. Reads only, and opens no file. |
| `accept_note` | Accepts one proposal from `review_notes`: the words for a blank, or a picture. WebCraft saves the picture in `images/` and shows it in its place. One undo step. Changes the site. |
| `dismiss_note` | Hides one note for this session. Changes nothing in the site. |
| `pages` | Shows the sections and elements of each page, with path, name, kind and words. Says if it is possible to change each one. Reads only. |
| `find` | Finds elements on all pages by the words that people see. Capital letters make no difference. Reads only. |
| `change_text` | Changes the words of an element, or the address of a link. One undo step. Changes the site. If the part is locked, it refuses and says so. |
| `replace_picture` | Asks the person to choose a new picture in their window. The agent never gives the name of a file. The picture changes only after the person chooses. |
| `add_section_like` | Copies an element, puts the copy immediately after it, and selects the copy. Changes the site. |
| `make_draft` | Makes a private draft on the host that the person connected. `publish_status` gives the link. Never makes the live site. |
| `ask_to_publish` | Shows the person the question "Claude asks: make draft N the live site?" and returns immediately. Changes nothing itself. Only the person's confirm button does. |
| `publish_status` | Shows if the last question waits, or if the person approved or declined it. Shows the result, and the link of the latest draft. Reads only. |
| `ask_to_put_back` | Asks the same question for an older version. Changes nothing itself. |
| `versions` | Shows the versions on the host, and the state of each. Reads only. |
| `site_guide` | Shows the site guide (`SITE-GUIDE.md`) as text. It is also the resource `webcraft://site-guide`. Reads only. |
| `list_widgets` | Shows the widgets of the catalogue with their ratings (see below). `min: "AS32"` shows only those that have at least this rating on both digits. Reads only. |
| `insert_widget` | Puts a widget in the page, as Insert, Widget… does. The document decides where it can go. Changes the site. If the part is locked, it refuses and says so. It also refuses a widget that brings in another party: add those in the window. |
| `site_rating` | Shows the rating of the site: its code, the words, the part that sets each digit, and the code of each page. Reads only. |

A rating is a code such as `AS54`. The first digit is accessibility, from 0 to 5. The second digit is security, from 0 to 4. `X` is "not
rated", and letters give facts. `list_widgets` also says what the code means, who can see the data of a visitor because of the widget, and
the day of the rating. Checks that a machine ran decide each digit.

## Not possible yet

An agent cannot open, save, export or import files, and cannot work without a window. These wait for the shared folder lock of the Craft
suite (RFC-0015, `confine` in craft-libs). Until then, `webcraft-cli mcp --headless` and a call with no window answer with one sentence that
says so.
