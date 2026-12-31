# Pages that show data

A page can show the rows of a collection: a list, a month, or one row. `serve` fills the page for each request, on the server, as plain HTML. No script runs, so the page
works without JavaScript and with the onion profile. A static export cannot fill it, and `check` says so.

[Pages and the canvas](pages-and-canvas.md#pages-that-show-data) shows how to make such a page in the window. This page tells you what each part does. A *hole* is a
place in the page that shows a value.

## Who can see it

- You choose who can see the page, as for all pages.
- The collection has its own setting, `shownTo`. The page cannot be open to more people than the collection. WebCraft refuses such a site.
- `serve` checks this again for each request. If the check fails, the answer is a 500, and the log has one line.

## A list

A repeat draws its children one time for each row.

- **Order:** the newest row is first, unless you order the rows by a field. If two rows have the same value, the time when the server stored them decides.
- **`limit`:** the largest number of rows to draw. Without it, the repeat draws all rows. If there are more rows, the repeat ends with a "More" link,
  `?after=<id of the last row>`. A second repeat on the page uses `?after2=…`, and a third one `?after3=…`. A new row never moves the rows after such a link.
- **Filter:** it compares a field with an input of the page. A flow gives the inputs when it answers with the page. If an input has no value, the list has no rows.
- **`empty`:** the words to show when there are no rows.

### Filters with a fixed value

A filter takes a `value` from the page, or `is` with its own value. For example, it can show the deals whose `stage` `is` `Quoted`. `isNot` keeps the rows that have a different value, or no value.
A filter can have an `and` with one more filter.

### Totals

A `total` can be in each place where a hole can be, but not in a repeat. It shows the number of rows. With `sum`, it adds the values of a number field. It takes the same filters as a repeat.
It counts all rows, also when you limit the rows that the page draws.

### What is mine

On a page for signed-in people, the `value` of a filter can be `person.id`. Then the list has only the rows whose person field is the person who looks. For this, a flow stores
`trigger.person.id` in that field. With `and`, you can ask for more, such as "mine, and still open".

**This makes the list shorter, but it is not a lock.** `shownTo` of the collection decides who can read the rows.

### What is late

A filter on a date field can have `beforeDay` or `fromDay`. They are days from today, in the time zone of the site.

- `beforeDay` 0 is all days before today.
- `fromDay` 0, with an `and` of `beforeDay` 8, is today and the next seven days.

### Search

1. Put a form on the page with a text input and a submit button. Give it no action and no flow.
2. Give the repeat a filter that `finds` what a person types:

   ```json
   {"field": "name", "finds": {"input": "find", "also": ["company"]}}
   ```

- Each word that a person types must be at the start of a word in one of these fields. Capitals and accents make no difference. An empty box keeps all rows.
- A total with the same filter says how many rows it found.
- If the repeat has no `order`, the best match comes first. That is a row that has the words many times, and has few other words. A match in `field` counts eight times more than a match in
  the fields of `also`.
- **What a person types is in the address of the page.** So it is in the history of the browser, and in the log of a proxy that keeps one.

## Events by month

A repeat can put its rows in groups by month (`group`). It uses a required field with a date, or with a date and time.

- The earliest row comes first. If the `order` of the repeat gives that field with `desc`, the latest row comes first.
- Each month starts with a heading in the language of the site, such as "December 2026" or "décembre 2026". The group sets the level of the heading (2 if you do not set it).
- A date and time is in the month that it has in the `timeZone` of the site. This is an IANA name, such as `America/New_York`, or UTC if you do not set it. For example, an event at
  03:00 UTC on 1 December is in November in New York. A date has no time zone.
- If the time-zone database does not have the zone, the server does not start.
- If the CLDR data has no month names for a language, the headings are in English. The server says so in one line at the start.
- After a "More" link, the month that continues gets its heading again.

## A month grid

A month grid (`monthGrid`) shows one month of rows as a table. The caption is the month and the year. There is a column for each weekday, and a row for each week. The first day of the week
is as usual for the language of the site. Today has a mark.

- Each day has links to the item pages of all its rows.
- "Previous month" and "Next month" are links to `?month=2026-11`, so the grid needs no script. If `?month=` is not there, or is not a month, the grid shows the current month in
  the time zone of the site.
- The field must be required. It must be a date, or a date and time. A date and time is on the day that it has in the time zone of the site.
- A page can have one month grid at most. It cannot be in a repeat. The site needs an item page for the collection.
- The grid reads all rows of the month.

## One row: an item page

An item page shows one row. Its address is `/<slug>/<id>`.

- The title can have fields of the row in braces, such as `{title}: Second Kettle`. So each row has its own words in the tab of the browser and in bookmarks. A static export leaves the values out.
- An id has 32 characters, from 0 to 9 and a to f. If an id is different, or no row has it, the visitor gets the same "not found" as for all pages that do not exist. `/<slug>.html` of an item
  page is also not found.

### Links between rows

- **A link of the kind `row`** goes to the item page of a row. This is the row that the link is in. With `row`, it is the row that a reference names.
- **A hole can follow one reference:** `contact.name` is the name of the row that `contact` refers to.
- **On an item page,** the filter of a repeat can use `id`, for the rows that refer to this one. A hidden field can take its value `from` a hole. So a form on the page says which row it is about.
- **A flow can answer with an item page,** if you give it the `id` of the row. It sends the visitor to that address (303).

### Change a row

On an item page, the fields of a form can start `from` the values of the row. A field takes a value only if it can hold all of it. So if a person sends the form with no change, nothing changes. The `Update` node
of the flow changes the fields that are connected to it.

- If a person leaves a field empty, the row loses that value. If the row must have the value, the server refuses the form.
- An empty text (`""`) in the site also makes a field empty. So a button can say, for example, that nobody has a request.
- If two people change one row, the last person to save wins. This is for each field that is in their form.

### Remove a row

A `Delete` node removes the row. If other rows refer to it, the server removes nothing, and tells the visitor. You can set the node to remove those rows too, and all that refers to them.

**You cannot undo this.** So first ask the person, on an item page of its own. Say what will go, and have one button.

**Make backups of the data folder.** A backup is the only way back from a mistake. Stop the server first, or use the `.backup` command of SQLite. A backup also keeps what you removed later. So when a person asks
you to forget them, delete the old backups.

If a row in the database of another service refers to a removed row, the server does not find it. What that row shows of the removed row is then empty.

For `Update` and `Delete`:

- If the row does not exist, the answer is "not found", and the server makes nothing.
- Each one is only for the people that the flow is for. `serve` checks this before it reads the form. It also refuses a form that another site sent.
- They cannot be in a flow for a `get`, because a link on any site can ask for one.

## Choose a row in a form

A choice list with `rows` offers all rows of a collection, by one of its fields. It sends the id of the row, so the flow gets a reference.

- If nothing must be chosen at first, give the list a first choice with an empty value ("Choose a contact").
- If a row is gone since the person opened the page, the server refuses the form, and says so in words.

## A field that is unique

If a field is unique, the server refuses a value that another row already has. The answer gives the name of the field, and never the value. In an email address, capitals make no difference. Rows with no value are never
equal.

- **If the site already has rows:** `serve` checks them when it starts. If two are equal, it gives their ids and does not start. Change one of them first.
- **If anyone can send the form:** a refusal tells a stranger that the value exists. So use unique fields only in forms for people that you know, or for values that are not secret.

## An Atom feed

A page that repeats a collection can have a `feed`. You set it with the `setPageFeed` command, because the editor has no control for it yet. The feed names the collection, and these fields:

- a text field: the title of each entry
- a field with a date, or a date and time: the date of the entry
- a text field for the summary, if you want one.

`serve` shows the feed at `/<slug>.atom` (RFC 4287), with the newest entry first. The head of the page has a link to it: `<link rel="alternate" type="application/atom+xml">`. Each entry has a link to the item page
of the row. The author of the feed is the name of the site.

- The page, the collection and its item page must all be for anyone. The page must repeat the collection.
- The feed needs the public address of the site, because the addresses in a feed must be complete. This is the address from the host, or the own address of a mirror. Without it, there is no feed, and no link to it.
- A row with no date is not in the feed. A date counts from the start of its day in the `timeZone` of the site. A date and time keeps the offset that the server stored.

### A podcast

If the feed also names an `audio` text field, it is a podcast: RSS 2.0, at `/<slug>.rss`. Podcast apps read this. You can also name a `transcript` field.

- Each row names its file in the `media/` folder of the site, such as `media/one.mp3` or `media/one.vtt`.
- An episode needs an audio file that exists. If the file does not exist, is not audio, or is not in `media/`, the row is not in the feed. The log says how many rows this was.
- `serve` sends a file from `media/` only while a row of a podcast names it. It sends no other file of that folder. It can send a part of a file, so a listener can go to a different time.

## How values look

- **All values are text.** The server escapes each one. A long text keeps only its line breaks, as `<br>`.
- **A date** is as people write it in the language of the site (`January 8, 2027`). A date and time is on the clock of the `timeZone` of the site, in a `time` element. Its `datetime` is the value that the server
  stored. A field of a form that starts `from` a date still takes the stored value.
- **A link** whose address is a hole gets an `href` only for two kinds of address: an `https://` or `http://` address that is correct, or a path on the site. A path starts with `/` and not with `//`. It has no
  backslash, space or control character, and 2048 bytes at most. For all others, `javascript:` included, the link has no `href`, and the log has one line without the value.
- **An image** whose source is a hole shows only a file that the site serves. That is a file that a page names, in the `--assets` folder. For all others, the image has no `src`.
- **`needed`:** if a hole that is `needed` has no value, the page leaves out the paragraph around it. So "Phone:" does not show with no number after it.
- **The answer of a flow** draws its page with the values that are connected to it. A browser or a cache never keeps it (`no-store`).

## Limits, services and the status

- A page stops at 1 MiB, and says so. The other rows are behind the "More" link.
- A request has 2 seconds to read its rows. After that, the answer is a 503.
- A page can have any number of repeats. `pages.rows` in [`limits.toml`](serving.md#limits) can limit the rows that one repeat or month grid reads for a request. A repeat then shows a "More" link. A month grid says in the log
  that it stopped.
- With `--service`, `serve` does not start if a page shows the data of another service. If all services run in one process, the page can show the data of each one.
- The status has a `pages` entry for each page that shows data (`renders`, `refused`).
