# Translating WebCraft

WebCraft can show its window in a language when a person has translated it into that language. A translation is one text file. You need a text editor and WebCraft, and no
code.

## Start your file

1. Get the newest [nightly build](../nightly.md) or release. The command line, `webcraft-cli`, comes with it.
2. In a terminal, print the file that you will fill in. On Windows, use Command Prompt. An old PowerShell writes a type of text that WebCraft
   cannot read.

   ```sh
   webcraft-cli strings > webcraft.tsv
   ```

3. Open the file in a plain text editor that keeps tabs. Do not use a spreadsheet, because it can change quotes and dashes.

Each row has three columns, with a tab between them: a context, the English, and your translation.

```
	Save	Guardar
	The host has {n} files.	El alojamiento tiene {n} archivos.
size	Fill	Rellenar
@id	language.name	Español
```

- **Write in the third column only.** Do not change the English, because WebCraft uses it to find your words.
- **You do not have to do all rows.** An empty row shows in English. So you can stop at any time, and continue later.
- **Keep the `{name}` parts** as they are. Put them where your language needs them.
- **Keep a `…` at the end** if the English has one.
- **The first column** separates two meanings of one word. `size` and `Fill` is the choice that makes a box fill its place. `Fill` alone is a
  button in the flow editor. If a word has two meanings but only one row, [open an issue](https://github.com/n3xu5-art/webcraft/issues)
  with the word. Then we give it a second row.
- **Rows that you see together in the window are together in the file.** The `#` lines give the part of WebCraft that they come from.
- **Write the name of the language** in the `@id` row near the top, as its speakers write it. The Language menu shows this name.

Translate each row from the plain meaning of the English. Do not copy the translation of another product.

## See it in WebCraft

1. Choose Edit, Preferences, **Try a translation file…**. The whole editor immediately shows its texts in your translation. It says how many texts are done. It
   also gives the line of each row that it cannot show, and why.
2. Change the file, and save it.
3. Press **Read it again**. The window shows the change.

WebCraft does not save or send anything. When you close WebCraft, or press **Stop trying it**, you see your old language again.

You can make the same check without the window:

```sh
webcraft-cli strings --compare webcraft.tsv
```

## Send it

Your file goes in this repository, at `locales/<language>/webcraft.tsv`. `<language>` is the code of the language in small letters: `es`,
`fr`, `pt-br`.

1. On GitHub, open the [`locales`](https://github.com/n3xu5-art/webcraft/tree/main/locales) folder.
2. Choose **Add file**, **Create new file**, and type `es/webcraft.tsv` as the name, with the code of your language.
3. Paste your file, and choose **Propose changes**. GitHub makes a pull request from it.
4. In the pull request, say which name we must give as the translator. Also say if you used an AI tool, and if a native speaker read it.

You can also attach the file to an issue. Then we put it in, with your name on it. Translations are MIT OR Apache-2.0, as is the rest of
WebCraft.

The checks read each row, so they find a mistake before we merge anything. After the merge, the language is in the Language menu of the next
nightly, usually on the next day. All later releases have it too. If the system of a person uses that language, the person sees it without
a choice.

For this reason, we merge a language only when a person can work in it. The menus, Properties and the common dialogs come first. Until then,
keep the pull request open as a draft, and try the file in WebCraft while you work.

## Keep it current

The English of WebCraft changes from week to week. New texts show in English until a person translates them, and nothing waits for that. Run
`webcraft-cli strings --compare webcraft.tsv` from time to time. It lists what is new, and the rows whose English is gone.

## Not possible yet

- **Some languages have letters that the font of WebCraft does not have.** Most languages with Latin, Cyrillic and Greek letters work.
  Vietnamese, Arabic, Hebrew, Chinese, Japanese, Korean and the scripts of India wait for fonts. Some also need a mirrored window
  ([design](../design.md), section 31). When you try your file, WebCraft names each letter that it does not have. If you want one of these
  languages, open an issue, so that we know who waits.
- **WebCraft still makes some sentences from pieces.** So their words are in the English order. We correct this, file by file.
- **The ratings of widgets, WebCraft Offline and the command line** are in English only.
