# The command line

`webcraft-cli` does from a shell what the editor does, so scripts, CI and agents can too.

`webcraft-cli` does from a shell what the editor does, so scripts, CI and agents can too:

```sh
webcraft-cli export site.webcraft out/            # HTML and CSS files
webcraft-cli export --target hugo site.webcraft out/   # or eleventy, jekyll, astro, askama, react, solid, vue, svelte, web-components
webcraft-cli check site.webcraft [--json] [--strict]   # problems; --strict exits 1 when there are any
webcraft-cli apply site.webcraft commands.json [--out changed.webcraft] [--page about]
webcraft-cli import ./dist site.webcraft [--json]  # a folder of .html files and a style.css
webcraft-cli schema command                         # or: schema file
webcraft-cli seal check tips.pub.asc [--json]      # can serve seal to these keys? exits 1 when not
```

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
```

How deep code and markup may nest stays fixed: past the computer's stack WebCraft would stop rather than slow down.

More of WebCraft's limits will move here. `webcraft-cli serve` keeps its own, per server, in `limits.toml` (see the serving
guide).

