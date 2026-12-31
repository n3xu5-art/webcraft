# Running a site with `serve`

`webcraft-cli serve` shows the pages of a site, and runs its backend flows. This page tells you how to start it, and how to manage people, alerts
and limits.

More about the server is on these pages:

- [Sealing what visitors send](sealing.md): encrypt what a form sends, so that only you can read it.
- [Services](services.md): messages between services, services on different machines, and containers.

## Start it

```sh
webcraft-cli serve site.webcraft --data ./webcraft-data
```

- The site is at `http://127.0.0.1:8080`. To use a different address, add `--listen ADDR`.
- `--data DIR` is the folder for the database and the mail. If you do not give it, `serve` uses `./webcraft-data`.
- `serve` has no TLS. If people on other machines must reach the site, put a reverse proxy with TLS in front of it. Then set
  a limit for each visitor in the proxy, because all visitors share one limit in `serve` (see [Limits](#limits)).
- To stop it, press Ctrl+C.

**The time in a flow:** the trigger of each flow also gives `time.now` (a date and time) and `time.today` (a date, in the time zone of the site). They
come from the clock of the server. To keep the time when a row was saved, connect one of them to a field. A form cannot set this value.

## See how it runs

**The status.** Add `--status 127.0.0.1:8081`. A second listener then answers `GET /.well-known/webcraft-status` with counts as JSON. It answers nothing else.
The status has, for example:

- the runs and the failures of flows
- the rows of each collection
- the files that Notify wrote (`storage.mail`)
- the posts that the rate limit refused.

The status is off unless you give this option. It has no password. If its address is not on this machine, you must also give `--status-public`.
[`docs/status.md`](../status.md) says what is in the status, and what is never in it. The format is in `docs/status.schema.json`.

**Alerts.** Put the file `alerts.toml` in the `--data` folder. Then `serve` tells you when something needs your attention, for example when a flow fails, a
folder fills, or the canary is too old. It uses an ntfy topic, the mail folder, or both. To test the settings, use `--alerts-test`. "Alerts" in
[`docs/status.md`](../status.md) has the file, what starts an alert, and how frequently.

## Sign-in providers

If a site has sign-in providers, `serve` needs two more things:

1. **The address of the site.** Give `--public-url https://example.org`. The providers send people back to this address. It must be `https`, unless it is
   a loopback address. You can leave it out only if you use the site on this machine alone. `serve` then uses the
   `--listen` address. If there is a reverse proxy, always give `--public-url`.
2. **The client id and the secret of each provider.** Set them in the environment, as `WEBCRAFT_AUTH_<ID>_CLIENT_ID` and `WEBCRAFT_AUTH_<ID>_SECRET`.
   `<ID>` is the id of the provider, in capitals. The site file never holds them. A provider of the `local` type does not need them.

## People and roles

The roles of each person are in `site.db`, in the data folder. `serve` reads them at each request, so a change operates from the next request.

| Command | What it does |
|---|---|
| `webcraft-cli people <site.webcraft> --data DIR list` | Prints each person: an id, a name, the id of the provider, and the roles. It never prints the `sub` or the address of the issuer. `--json` gives the same as JSON |
| `… grant <ID> <ROLE>` | Gives a person one of the roles of the site |
| `… revoke <ID> <ROLE>` | Takes the role away |
| `… forget <ID>` | Deletes the person and their sessions. The rows that they wrote keep the id, but the id then names nobody |

- For `<ID>`, use the id from `list`. Its first 8 or more characters are sufficient, if they fit only one person.
- These commands work when no server runs. If a server runs, a command waits for the file for up to 5 seconds.

**The first person with a role.** A new site needs a person who can moderate. Add `--owner <provider-id>:<sub>` to `serve`. That person gets all roles of
the site at the start, or at their first sign-in.

**Who wrote a row.** A `Store` node can connect `person.id` to a `person` field.

## Accounts on the site itself

If the provider of a site is the `local` type, the site keeps names and passwords in `site.db`, with no email. If a person loses both the password and
the recovery code, the account is lost. A site can have one local provider at most. The onion profile allows it. The pages are under `/_webcraft/auth/local/`.

The `signUp` setting of the provider says who can make an account. You make the codes:

| Command | The code |
|---|---|
| `webcraft-cli people <site.webcraft> --data DIR add <NAME> [--role ROLE]...` | Lets this one name make an account. It works one time, for 7 days. Each `--role` is a role that the person gets at sign-up. On a `closed` site, this is the only way in |
| `webcraft-cli people <site.webcraft> --data DIR invite` | Works one time, for any name. It is only for a site with the `invite` sign-up. A closed site and an open site refuse it. On a closed site, use `add` |

`webcraft-cli` shows a code one time only. The site keeps only its SHA-256.

**The forms on your own pages.** You can also put these forms on the pages of the site ([Sign-in and roles](sign-in.md)). `serve` draws them for each visit. It
sends a mistake, a closed code or the recovery code back to the same page.

If a page has the sign-in part, `/_webcraft/auth/sign-in` goes there. A
page that is only for signed-in people also sends a person there. If no page has the part, `serve` shows its own plain pages. A browser or a cache
never stores a page with one of these parts (`Cache-Control: no-store`).

## As a Tor onion service

You must serve a site that has the [onion profile](onion.md) with `--onion`. `serve` refuses `--onion` for all other sites.

1. Print the lines for `torrc`. Each line has a comment. This command starts nothing:

   ```sh
   webcraft-cli serve site.webcraft --onion --print-torrc /var/lib/tor/my-site
   ```

   If you use `--listen`, give the same address here and in step 3, because the lines have this address.
2. Add the lines to `torrc`, and restart Tor. The line for proof of work needs Tor 0.4.8. An older Tor does not start with that line, so remove the line or
   update Tor.
3. Run `webcraft-cli serve site.webcraft --onion`.

With `--onion`:

- `--listen` and `--status` must be loopback addresses. `serve` refuses `--status-public` and `--public-url`.
- Tor must have the setting `HiddenServiceExportCircuitID haproxy`. The lines from step 1 have it. Tor then starts each connection with one line of text, a
  PROXY protocol version 1 line. The source address in this line has the id of the circuit.
- If a connection does not start with exactly that line, `serve` closes it and sends nothing. The line can have 107 bytes at most, and must arrive in 5
  seconds.
- `serve` limits the posts of each circuit, because all visitors come from the address of Tor itself. The id of a circuit is only in the memory of the
  limiter, and only until the full limit of that circuit is available again. `serve` never logs the id, and keeps no address.
- The answers have the page policy for onion sites, `Referrer-Policy: no-referrer`, `X-Frame-Options: DENY` and
  `Cross-Origin-Opener-Policy: same-origin`. They have no `Server` header.

## The signed canary and the list of mirrors

Each site can have these files, with or without `--onion`. Do this on your own computer, and never put a secret key on the server:

1. Write `canary.txt` and `mirrors.txt`.
2. Sign each file with your own OpenPGP key: `gpg --clearsign canary.txt`, and the same for `mirrors.txt`. Other types of signature do not work.
3. Export your public key to `operator.pub.asc`. This file must have only one key.
4. Put `canary.txt.asc`, `mirrors.txt.asc` and `operator.pub.asc` in the data folder.
5. Look at the status (`--status`). It says if each signature is correct, and how old it is.

`serve` shows the two signed files at `/canary.txt` and `/mirrors.txt`. It also shows a file with a bad signature, and only the status tells you.

## Pages that show data

A page with holes, repeats or an item (WC-28, `docs/design.md` §24) is filled by `serve` for each request, on the server, as plain HTML: no
script runs, so it works without JavaScript and under the onion profile. A static export can't fill it; `check` says so.
[Pages and the canvas](pages-and-canvas.md#pages-that-show-data) says how to make one in the window; this is what each part does.

- **Who sees it.** A page is gated like any page. The model also refuses a site whose page is less strict than the collection it shows (the
  collection's `shown_to`, a designer's choice), and `serve` checks that again on every request: a page that fails is a 500 and one log line.
- **A list.** A repeat draws its children once for each row, newest first unless it is ordered by a field (two rows with one value go by when they were stored). At most its `limit`
  rows are drawn (any number; left out, every row); with more, the repeat ends with a "More" link, `?after=<id of the last row>`. A second repeat on a page uses
  `?after2=…`, and so on. A new row never moves the rows after a cursor. A filter compares a field with a page input; a page asked for with
  no value for it shows no rows.
- **Events by month.** A repeat can group its rows by the month of a required date or date-and-time field (`group`, #206e). The rows
  come earliest first (latest first if the repeat's order names that field with `desc`), and each month starts with a heading of the
  month and year in the site's language, such as "December 2026" or "décembre 2026", at the level the group gives (2 unless set). A
  date and time falls in the month it is in in the site's `timeZone`, an IANA name such as `America/New_York` (UTC unless set): an
  event at 03:00 UTC on 1 December is in November in New York. A date has no zone. A zone the time-zone database doesn't have
  refuses the start. A language with no month names of its own in the CLDR data is written in English, and the start says so in one
  line. After a More link, the month the page left off in gets its heading again.
- **A month grid** (`monthGrid`, #206f) shows one month of a collection's rows as a table: the month and year as its caption, a column
  for each weekday (starting on the day the site's language starts its week), a row for each week, today marked. Each day links to
  the item page of every row on it. "Previous month" and "Next month" are links to `?month=2026-11`,
  so it needs no script. Without `?month=`, or with one that isn't a month, it shows the current month in the site's time zone. Its
  field is a required date or date and time, and a date and time is on the day it is in the site's time zone. A page has at most one,
  outside every repeat, and the site needs an item page for the collection. Every row of the month is read, however many there are.
- **Links between rows** (WC-38b). A link of the kind `row` goes to a row's own item page: the row it stands in, or with `row` the one a
  reference names. A hole may follow one reference: `contact.name` is the name of the row that `contact` refers to. On an item page, a
  repeat's filter may name `id`, for the rows that refer to this one, and a hidden field may take its value `from` a hole, so a form
  there says which row it is about. A flow may answer with an item page, given the row's `id`: the visitor is sent (303) to its address.
- **Changing and removing a row** (WC-38c). On an item page, a form's fields may start `from` the row's values: a field takes only a value it
  can hold whole, so a form sent as it was opened changes nothing. The flow's `Update` node changes the fields that are wired to it; one that
  was left empty is emptied, or the form is refused if the row must have it. An empty text (`""`) written in the site empties a field too, so a
  button can say that nobody has a request. If two people change one row, the last to save wins, field by
  field that their form has. A `Delete` node removes the row. When other rows refer to it, nothing is removed and the visitor is told so,
  unless the node is set to remove those rows too, and what refers to them. A row that isn't there is answered with not found, and nothing
  is made. Each is for whoever the flow is for: `serve` judges that before it reads the form, and refuses a form another site sent.
  Neither node may stand in a flow for a `get`, since a link anywhere can ask for one.
  There is no undo, so ask on an item page of its own first: say what goes, with one button. Then **back up** the data folder, with the
  server stopped or with SQLite's own `.backup`: a copy is the only way back from a mistake, and it keeps what was removed since, so
  delete old copies when someone asks to be forgotten. Rows in another service's database that refer to a removed row aren't found; what
  they show of it is then empty.
- **Rows by a fixed value, and totals** (WC-38e). A repeat's filter takes a page's `value`, or `is` with a value of its own: the deals whose
  `stage` `is` `Quoted`. A `total` stands where a hole may, outside every repeat: how many rows there are, or with `sum` what a number field
  comes to, with the same filters. It counts every row, whatever limit you put on the rows drawn.
- **What is mine** (WC-38g). On a page for people who sign in, a filter's `value` may be `person.id`: the rows whose person field is whoever is
  looking. A flow stores `trigger.person.id` in that field. A filter may have an `and` with another one: mine, and still open. This is a shorter
  list, not a lock: who may read the rows at all is the collection's `shownTo`.
- **What is late** (WC-38g). A filter on a date field may have `beforeDay` or `fromDay`, in days from today in the site's time zone: `beforeDay` 0 is
  before today, and `fromDay` 0 with an `and` of `beforeDay` 8 is the week to come. `isNot` keeps the rows that aren't a value.
- **Searching** (WC-38f). Put a form on the page with a text input and a submit button, and no action and no flow. Then a filter that
  `finds` keeps the rows with what was typed there: `{"field": "name", "finds": {"input": "find", "also": ["company"]}}`. Each word typed must start a
  word in one of those fields; capitals and accents don't count, and an empty box keeps every row. A total with the same filter says how many
  were found. With no `order` on the repeat, the best match comes first: where the words are said most, in the fewest other words, and eight times
  more so in `field` than in the fields of `also`. What is typed is in the page's address, so it is in the browser's history and in the log of anything in front of `serve` that keeps one.
- **When there is nothing** (WC-38e). A repeat's `empty` is a line of words for no rows. A hole that is `needed` leaves out the paragraph it stands
  in when it has no value, so "Phone:" isn't drawn with no number after it.
- **Choosing a row** (WC-38d). A choice list with `rows` offers every row of a collection by one of its fields: it sends the row's id, so the
  flow gets a reference. Give it a first choice with an empty value ("Choose a contact") when nothing should be chosen to begin with. A
  row that has gone since the page was opened is refused in words.
- **A field that is unique** (WC-38d) is refused when another row has the value already; the answer names the field and never the value. An
  email's capitals don't count, and rows with no value are never alike. When you make a field unique in a site that is in use, `serve`
  checks the rows it has as it starts: if two are alike it names them by their ids and doesn't start, so change one of them first.
  On a form anyone can send, a refusal tells a stranger that the value is there, so keep unique fields to forms for people you know, or to
  values that are nobody's secret.
- **An item page** is at `/<slug>/<id>`. Its title may name the row's fields between braces, such as `{title}: Second Kettle`, so each row has its
  own words in the browser's tab and in bookmarks. A static export leaves the values out. An id that isn't 32 lower-case hex digits, or names no row, gets the same not-found as any path
  the site doesn't have. `/<slug>.html` of an item page is not found.
- **An Atom feed** (#203g). A page that repeats a collection can have a `feed`, set with the `setPageFeed` command. It names the
  collection, the text field that is each entry's title, the date or date-and-time field that dates it, and optionally a text field
  for its summary. `serve` answers it at `/<slug>.atom` (RFC 4287), newest first, and the page's head links to it with
  `<link rel="alternate" type="application/atom+xml">`. Each entry links to the row's item page.
  - Both the page and the collection must be for anyone, the page must repeat the collection, and the collection's item page must
    be for anyone too.
  - Addresses in a feed are whole, so the feed needs the site's public address (the host's, or a mirror's own). Without one there
    is no feed and no link to it.
  - A row with no date isn't an entry. A date is dated at the start of its day in the site's `timeZone`, and a date and time keeps
    the offset it was stored with. The feed's author is the site's name.
  - **A podcast** (#203h): a feed that also names an `audio` text field, and optionally a `transcript` one, is RSS 2.0 at
    `/<slug>.rss` instead, which podcast apps read. Each row names its file in the site's `media/` folder, such as
    `media/one.mp3` or `media/one.vtt`. An episode needs an audio file that is really there. A row whose file is missing, isn't
    audio, or is outside `media/` is left out, and the log says how many were. `serve` sends a `media/` file while a row of a
    podcast names it, with ranges for seeking, and no other file of the folder.
  - The editor has no control for it yet.
- **A flow's answer** draws its page with the values wired to it, and is never kept (`no-store`).
- **Values are text.** Every value is escaped; a long text keeps only its line breaks, as `<br>`. A date is written as people write it in the
  site's language (`January 8, 2027`), and a date and time on the clock of the site's `timeZone`, in a `time` element whose `datetime` is the
  stored value. A form's field that starts `from` a date still takes the stored value. A link whose address is a hole is
  drawn with an `href` only if the value is a path on the site (starts with `/`, not `//`, no backslash, space or control character, at most
  2048 bytes) or an `https://` or `http://` address that parses; anything else, `javascript:` included, draws the link without an `href` and
  logs one line (without the value). An image whose source is a hole shows only a path to a file the site serves (a file some page names, in
  the `--assets` folder); anything else draws no `src`.
- **Limits.** A page is cut short at 1 MiB and says so; the rows left are behind the More link. A request has 2 seconds to read its rows
  (a 503 after). A page may have any number of repeats. Whoever runs the site may limit the rows one repeat or month grid reads for a
  request with `pages.rows` in `limits.toml` (below); past it a repeat's other rows are a "More" link away, and a month grid logs that
  it stopped.
- **Services.** With `--service`, a page that shows another service's data is refused at start until WC-28d; in one process every
  service's data is read.
- **Status** has a `pages` entry for each such page (`renders`, `refused`).

## Rows out to a spreadsheet, and in from one

`webcraft-cli rows site.webcraft --data DIR export contacts --out contacts.csv` saves every row of a collection in a file that Excel,
LibreOffice and others open: CSV, in UTF-8. The first line has the names, `id` and then the collection's fields. The file isn't encrypted, so
delete it when you are done with it. The site may be running.

`webcraft-cli rows site.webcraft --data DIR import contacts contacts.csv` brings rows in. Try it first with `--try`, which only says what would
happen, and keep a copy of `site.db`: there is no undo.

- **The first line names the columns.** Capitals and spaces don't count, so "Long note" is `long_note`. A column that isn't a field is refused.
- **A line with the `id` of a row changes that row**, in the columns the file has. A blank cell takes the value away; a column you took out leaves it
  as it was. So you can save a collection, change it in a spreadsheet, and bring it back.
- **Any other line is a new row.** Leave `id` blank, or have no such column.
- **Each value is judged as one a form sends is:** a day is `2027-01-08`, a number is `1200.5` with no sign for money, a yes or no is `yes`, `no`,
  `TRUE` or `FALSE`, and a list has an item on each line of its cell. A field that refers to a row takes that row's `id`, which `export` shows. It may be a row
  further down the file.
- **If a line can't be taken**, it says which and why, and brings nothing in. `--partly` brings in the others.
- **No flow runs**, so nobody is mailed about the rows.

A cell that a spreadsheet would run as a formula, such as one that starts with `=` or `+`, is saved with a `'` before it, and `import` takes it off
again. A spreadsheet can change what it opens: long numbers lose their last digits and phone numbers the zero they start with, unless you
open the file with every column as text.

## Reading other sites into a search

`webcraft-cli gather site.webcraft pages --data DIR --about https://your-search.example.org/about.html` reads the pages of the sites that a collection lists, and
keeps their words as rows, so that a search on your site finds them (WC-44). Run it by hand or from the machine's own timer. `samples/finder` is a site made for it.

- **What it needs.** The collection it fills (`pages` here) has `site`, a reference to the collection of sites; `address`, a `url`, best made `unique`; `title`, a
  `text`; and `words`, a `longText`. It also fills `opening`, a `text` with what the page says it is about or how it begins, and `seen`, a `dateTime`, if they are there. The collection of
  sites has `address`, a `url`, and `listed`, a `bool`.
- **What it reads.** The pages a site's sitemap names, or else the ones its links lead to, on that site and under the folder of its address. What is kept is what
  a person reads in `main`, or in the page without its header, menu and footer. Text past what a field holds is cut.
- **What it leaves out.** What `robots.txt` refuses to `WebCraft` or to everyone; a page that says `noindex`, in a `robots` meta tag or in `X-Robots-Tag`; and where a link or page
  says `nofollow`. If `robots.txt` can't be read, nothing is.
- **How it reads.** One request at a time, two seconds apart (`--wait`) or as far apart as the site's `Crawl-delay` says, up to ten seconds; at most 200 pages of a site (`--most`). It
  says that it is WebCraft, and the address you give with `--about`.
- **What goes.** A page that isn't there any more, once the whole site was read with no fault; and every page of a site that isn't `listed`.
- **Your own network is out of reach.** A name that leads to this machine or a private network is refused, so nobody who gets a site listed can have your router's
  pages read out. `--near` allows it.

## Limits

The server has limits against abuse. You can change all of them, in the file `limits.toml` in the `--data` folder. If there is no file, the server uses its
default values.

1. Write a file with all limits. Each one says what it is for. Do this only one time. If `limits.toml` exists, this command replaces your values with the
   default values:

   ```sh
   webcraft-cli serve site.webcraft --data ./webcraft-data --print-limits > ./webcraft-data/limits.toml
   ```

2. Change the values that you want. Each line is `key = whole number`. 0 means no limit, and then only the machine sets a limit.
3. Start the server again. It reads the file only at the start. If the file changes a value, the log says so.

If you leave out a key, it keeps its value. The server does not start if the file has an unknown key, the same key two times, or a value that is not a
whole number. It gives you the number of the line.

| Key | What it limits |
|---|---|
| `posts.burst`, `posts.per_hour` | The posts in a row from one address (60), and how many it gets back in an hour (3600). If one of them is 0, there is no limit on posts |
| `posts.peers_remembered` | The number of addresses that the server counts |
| `requests.*` | The requests at one time (256), and the largest body (64 KiB). Also the fields that the server reads from a sign-in request (16), and the seconds that a client has to send its body (10) |
| `pictures.*` | See below |
| `sign_in.*` | The largest local sign-in form, the longest `next` or `code`, and the number of names whose failed sign-ins the server remembers. Also the places where one person can be signed in (100) |
| `pages.bytes`, `pages.rows` | The size at which a filled page stops (1 MiB), and the rows that one list or month grid reads (no limit) |
| `flows.*` | For one run: the steps, the times that one For each repeats, how deep loops nest, the seals, and the seconds |
| `outbox.messages`, `messages.waiting` | How much mail and how many messages can wait. `messages.wait_seconds` has no effect yet: a message always waits for up to 7 days |
| `onion.waiting` | With the onion profile: the connections that wait to send their PROXY line |
| `outside.answer_bytes` | The largest answer that the server reads from a sign-in provider or another service |

`pictures.*` is for the pictures that visitors send:

- the largest request with pictures (20 MiB)
- the pixels of one picture (50 million). To open such a picture, the server needs 200 to 600 MB of memory. On a small server, decrease `pictures.pixels` first
- the seconds that a request with pictures has to arrive (60)
- the requests with pictures that can arrive at one time (16). Each one is in memory until it is complete
- the pictures that the server opens at one time (1)
- the bytes of all pictures that the server keeps (10 GiB).

**If there is a reverse proxy,** all visitors have the address of the proxy. So they share one limit on posts, and one visitor can block all others. Set a limit
for each visitor in the proxy.

Alerts have their own limit: `per_hour` in `alerts.toml` (10, and 0 for no limit).

**If you increase or remove a limit, one visitor can cause more work.** Before you do this, think about who can reach the server.
