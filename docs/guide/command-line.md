# The command line

`webcraft-cli` does from a shell what the editor does, so scripts, CI and agents can too:

```sh
webcraft-cli export site.webcraft out/            # HTML and CSS files
webcraft-cli export --target hugo site.webcraft out/   # or eleventy, jekyll, astro, askama, react, solid, vue, svelte, web-components
webcraft-cli check site.webcraft [--json] [--strict]   # problems; --strict exits 1 when there are any
webcraft-cli apply site.webcraft commands.json [--out changed.webcraft] [--page about]
webcraft-cli import ./dist site.webcraft [--json]  # a folder of .html files and a style.css
webcraft-cli schema command                         # or: schema file
webcraft-cli seal check tips.pub.asc [--json]      # can serve seal to these keys? exits 1 when not
webcraft-cli escrow start my-order                 # your side of an order in the marketplace sample, test coins only: see escrow.md
webcraft-cli outline read feeds.opml > add.json    # an OPML outline as commands for apply
webcraft-cli outline write site.webcraft --page index --path 0 [--title T] [--out feeds.opml]
webcraft-cli rows site.webcraft --data DIR export contacts --out contacts.csv   # a collection's rows, for a spreadsheet
webcraft-cli rows site.webcraft --data DIR import contacts contacts.csv [--try] [--partly]
webcraft-cli strings > webcraft.tsv                # every text of the window, to translate: see translating.md
webcraft-cli strings --compare webcraft.tsv [--json]   # what a translation lacks and which rows can't show; those exit 1
webcraft-cli gather site.webcraft pages --data DIR --about https://…   # the pages of the sites it lists, for a search
```

`rows` is in [serving.md](serving.md#rows-out-to-a-spreadsheet-and-in-from-one).

`outline read` prints one `add` command that puts the outline at the top of a page as a nested list. Each outline's words are a
list item. Its page (`htmlUrl`) is a link named "Page link". Its feed (`xmlUrl`) is a link named "Feed link", and is the only link
when the outline has no page. What a list item can't keep, such as a category, is said on stderr. `outline write` writes the list at
`--path` back the same way, so a list read in is written out unchanged. Nothing an outline names is fetched.

`apply` reads an array of edit commands and applies them in order, all or nothing: the first command
the document refuses is printed with its index and nothing is written. Element paths are child
indices from the page body down, on the first page unless `--page` names another by its slug. A
command is JSON tagged by `command`:

```json
[
  {"command": "setText", "path": [1, 0], "text": "A new title", "group": null},
  {"command": "editSite", "name": "My site", "lang": "en-GB"},
  {"command": "addBreakpoint", "breakpoint": {"id": "huge", "minWidth": 1400}},
  {"command": "setWidth", "path": [1, 2], "length": {"type": "max", "value": 640}}
]
```

The formats are published as JSON Schema (draft 2020-12) in `docs/schema/`:
`webcraft-command.schema.json` (one command) and `webcraft-file.schema.json` (a `.webcraft` file).
A schema says what to write; a command or file that matches it can still be refused, by the same
checks the editor makes.

## Limits on this machine

WebCraft keeps some limits so that a hostile or damaged file, or a host that answers badly, can't use up the computer. They are
yours to set, in the `[limits]` section of WebCraft's settings file, `config.toml` in its settings folder (`~/.config/webcraft`,
or the folder `WEBCRAFT_CONFIG_DIR` names). The desktop app, the web build and `webcraft-cli` read them when they start. Each is
a whole number; 0 is no limit, so only the machine bounds that work. A key you leave out keeps today's value, and a section that
can't be understood keeps all of today's values.

```toml
[limits.files]
site_bytes = 67108864      # the largest site file opened (64 MiB)
images = 2000              # pictures listed from a site's images/ folder
image_depth = 6            # folders deep images/ is read
manifest_bytes = 4194304   # the record of an earlier export into a folder (4 MiB)
hashed_bytes = 67108864    # the largest file hashed to see whether it changed (64 MiB)
catalog_bytes = 4194304    # the translation file strings --compare reads (4 MiB)

[limits.agents]
line_bytes = 4194304       # the longest message line between an agent and the window (4 MiB)
path_steps = 256           # steps in the path to one element
text_chars = 20000         # characters of text an agent may set at once
query_chars = 200          # the longest search an agent may make
walk = 5000                # elements one "and what is inside it" walks
elements = 100000          # elements of a page listed for an agent or a check

[limits.import]
folder_pages = 500         # pages read from a folder of HTML
folder_bytes = 67108864    # bytes read from a folder in all (64 MiB)
project_files = 2000       # files of a project (Next.js, Astro, ...) read
project_file_bytes = 1048576  # the largest file of a project read (1 MiB)
project_entries = 20000    # folder entries looked at in a project
jsx_bytes = 131072         # the largest file read as code (128 KiB)
work = 4000000             # steps one file's components may take to be followed
css_work = 16777216        # steps the style cascade may take for one page
css_classes = 32           # classes of one element the cascade looks at
tailwind_classes = 64      # Tailwind classes of one element read
font_faces = 512           # @font-face rules read from one sheet
outline_bytes = 4194304    # the largest OPML outline read (4 MiB)

[limits.publish]
file_bytes = 40000000      # the largest file read back from a host
answer_bytes = 41943040    # the largest answer a host's API gives (40 MiB)
listing_bytes = 16777216   # the largest page of a listing, from S3 or over SFTP (16 MiB)
listing_pages = 200        # pages of a listing read, from S3 or Forgejo
listing_depth = 32         # folders deep a listing goes, over SFTP or WebDAV
netlify_pages = 5          # pages of a Netlify site's deploys read
version_pages = 50         # pages of a site's versions read from n3xu5
note_pages = 100           # pages of a site's notes read from n3xu5
index_entries = 10000      # versions in a folder's index
index_bytes = 4000000      # the largest index of versions read
inlined_bytes = 25165824   # pictures written into one page of notes (24 MiB)
sign_in_answer_bytes = 262144  # the largest answer a sign-in provider gives (256 KiB)

[limits.check]
pages = 500                # pages of a live site checked
refs_per_page = 5000       # links and pictures followed from one page
robots_bytes = 524288      # the largest robots.txt read (512 KiB)
outbox = 10000             # the outbox size a served site's status is judged against

[limits.notes]
file_bytes = 40000000      # the largest file of notes opened
open_bytes = 200000000     # pictures the notes open at once may hold
```

How deep code and markup may nest stays fixed: past the computer's stack WebCraft would stop rather than slow down.

The offline sidecar keeps its own limits fixed for now, because it reads no settings. `webcraft-cli serve` keeps its own, per server, in `limits.toml` (see the serving
guide).

