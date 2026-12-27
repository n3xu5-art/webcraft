# Translating WebCraft

WebCraft's own window can be shown in any language somebody has translated it into. A translation is one text file. You need no
code and no Rust: a text editor and WebCraft are enough.

## Start your file

1. Get the newest [nightly build](../nightly.md) or release. The command line, `webcraft-cli`, comes with it.
2. In a terminal, print the file to fill in. On Windows use Command Prompt, because an old PowerShell writes a kind of text that
   WebCraft can't read.

   ```sh
   webcraft-cli strings > webcraft.tsv
   ```

3. Open it in a plain text editor that keeps tabs. A spreadsheet can change quotes and dashes on its own, so it is a poor choice.

Each row is three columns with a tab between them: a context, the English, and your translation.

```
	Save	Guardar
	The host has {n} files.	El alojamiento tiene {n} archivos.
size	Fill	Rellenar
@id	language.name	Español
```

- **Write in the third column only.** The English has to stay exactly as it is, because WebCraft finds your words by it.
- **Leave out what you like.** An empty row shows in English, so you can stop anywhere and go on later.
- **Keep `{name}` parts** as they are. Put them where your language wants them.
- **Keep a `…` at the end** when the English has one.
- **The first column** tells apart two meanings of one word: `size` and `Fill` is the choice that makes a box fill its place, and
  `Fill` alone is a button in the flow editor. If a word has two meanings and only one row, [open an issue](https://github.com/n3xu5-art/webcraft/issues)
  that names the word, and it gets a second row.
- **Rows shown together stand together.** The `#` lines name the part of WebCraft they come from.
- **Fill in the language's name** in the `@id` row near the top, as its speakers write it. It is what the Language menu shows.

Write every row from the plain meaning of the English. Don't copy another product's translation.

## See it in WebCraft

Edit, Preferences, **Try a translation file…** shows the whole editor in your file at once. It says how many texts are done, and names
by line each row that can't show and why. Change the file, save it, press **Read it again**, and the window follows.

Nothing is saved or sent. When you close WebCraft, or press **Stop trying it**, your old language is back.

The same check without the window:

```sh
webcraft-cli strings --compare webcraft.tsv
```

## Send it

Your file goes in this repository at `locales/<language>/webcraft.tsv`, where `<language>` is the code of the language in small letters:
`es`, `fr`, `pt-br`.

1. On GitHub, open the [`locales`](https://github.com/n3xu5-art/webcraft/tree/main/locales) folder, choose **Add file**, **Create new file**, and type
   `es/webcraft.tsv` as the name (with your language's code).
2. Paste your file and choose **Propose changes**. GitHub makes a pull request of it.
3. Say in it how you want to be credited, whether you used an AI tool, and whether a native speaker read it.

If you'd rather not, attach the file to an issue and we'll put it in with your name on it. Translations are MIT OR Apache-2.0, like the rest
of WebCraft.

The checks read every row, so a mistake is found before anything is merged. When it is merged, the language is in the Language menu of the next
nightly, usually the next day, and of every release after it. People whose system is set to that language see it without choosing.

So a language is merged once somebody could work in it: the menus, Properties and the common dialogs first. Until then, keep the pull request open
as a draft, and try the file in WebCraft as you go.

## Keeping it up

WebCraft's English changes from week to week. New texts show in English until someone translates them, and nothing waits for that. Run
`webcraft-cli strings --compare` now and then: it lists what is new, and the rows whose English is gone.

## Not there yet

- **Languages whose letters WebCraft's font lacks.** Most languages in Latin, Cyrillic and Greek letters work. Vietnamese, Arabic, Hebrew,
  Chinese, Japanese, Korean and the scripts of India wait for fonts and, for some, a mirrored window ([design](../design.md), section 31).
  Trying your file names each letter that is missing. Open an issue if you'd like one of these languages, so that we know who is waiting.
- **Some sentences are still made of pieces**, so their words stand in the English order. They are being joined up, file by file.
- **The ratings of widgets, WebCraft Offline and the command line** are in English only.
