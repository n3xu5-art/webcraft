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
