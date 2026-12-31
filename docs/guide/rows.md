# Rows from and to other places

This page shows how to save the rows of a collection for a spreadsheet, and how to bring rows in. It also shows how to read the pages of other sites, so that your site can search them.

## Rows out to a spreadsheet

```sh
webcraft-cli rows site.webcraft --data DIR export contacts --out contacts.csv
```

This saves all rows of a collection in a CSV file, in UTF-8. Excel, LibreOffice and other programs open it. The first line has the names: `id`, and then the fields of the collection. The site can run at the same time.

**The file is not encrypted.** Delete it when you do not need it.

## Rows in from a spreadsheet

1. Make a copy of `site.db`, because you cannot undo an import.
2. Try the import. This only says what will occur:

   ```sh
   webcraft-cli rows site.webcraft --data DIR import contacts contacts.csv --try
   ```

3. Run the same command without `--try`.

The rules:

- **The first line names the columns.** Capitals and spaces make no difference, so "Long note" is `long_note`. If a column is not a field, the command refuses the file.
- **A line with the `id` of a row changes that row,** in the columns that the file has. An empty cell removes the value. If you remove a column, those values do not change. So you can save a collection, change it in a spreadsheet, and bring it back.
- **All other lines are new rows.** Leave `id` empty, or have no such column.
- **The command checks each value as if a form sent it.** A day is `2027-01-08`. A number is `1200.5`, with no sign for money. A yes or no is `yes`, `no`, `TRUE` or `FALSE`. A list has one item on each line of its cell. A field that refers to a row takes
  the `id` of that row, which `export` shows. That row can be later in the file.
- **If the command cannot take a line,** it says which line and why, and brings nothing in. With `--partly`, it brings in the other lines.
- **No flow runs.** So nobody gets mail about the rows.

**Formulas:** a spreadsheet can run some cells as a formula, such as a cell that starts with `=`, `+`, `-` or `@`. So `export` puts a `'` before such a cell, and `import` removes it again.

**Long numbers:** a spreadsheet can change what it opens. Long numbers lose their last digits, and phone numbers lose the zero at the start. To prevent this, open the file with all columns as text.

## Reading other sites into a search

```sh
webcraft-cli gather site.webcraft pages --data DIR --about https://your-search.example.org/about.html
```

This reads the pages of the sites that a collection lists, and keeps their words as rows. Then a search on your site finds them. Run it yourself, or from the timer of the machine. `samples/finder` is a site for this.

**What it needs:**

| Collection | Fields |
|---|---|
| The one that it fills (`pages` here) | `site`, a reference to the collection of sites. `address`, a `url`, and it is best to make it `unique`. `title`, a `text`. `words`, a `longText` |
| The same one, if you want these fields | `opening`, a `text` with what the page says it is about, or how it begins. `seen`, a `dateTime` |
| The sites | `address`, a `url`. `listed`, a `bool` |

**What it reads:** the pages in the sitemap of a site. If a sitemap gives no pages, it follows the links of the site. It stays on that site, and in the folder of its address. It keeps what a person reads in `main`. If there is no `main`, it keeps the page without its header, menu and
footer. If the text is longer than the field, it cuts the text.

**What it does not read:**

- the pages that `robots.txt` refuses to `WebCraft` or to everyone. If it cannot read `robots.txt`, it reads nothing
- a page that says `noindex`, in a `robots` meta tag or in `X-Robots-Tag`
- the links that say `nofollow`, and all links of a page that says it.

**How it reads:** it makes one request at a time, with two seconds between them. You can change this with `--wait`. If the `Crawl-delay` of the site is longer, it uses that, up to ten seconds. It reads 200 pages of a site at most (`--most`). It tells the site that it is WebCraft, and gives the
address from `--about`.

**What it removes:** a page that does not exist now, if it read the whole site with no fault. It also removes all pages of a site that is not `listed`.

**Your own network is safe from it.** It refuses a name that leads to this machine or to a private network. So a person who puts a site on the list cannot make it read the pages of your router. `--near` permits such names.
