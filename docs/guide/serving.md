# Running a site with `serve`

`webcraft-cli serve <site.webcraft> [--listen ADDR] [--data DIR]` serves a site's pages and runs its backend flows. Add
`--status 127.0.0.1:8081` to open a second listener that answers `GET /.well-known/webcraft-status` with counts as JSON (flow runs
and failures, rows per collection, the files Notify wrote (`storage.mail`), posts refused by the rate limit) and nothing else. It is off unless given, has no
password, and an address beyond this machine needs `--status-public`. The shape is `docs/status.schema.json`; `docs/status.md`
says what is in it and what never is.

**Alerts.** Put an `alerts.toml` in `--data` and `serve` tells you when something needs a look (a flow failing, a folder filling, the
canary going stale), through an ntfy topic, the mail folder, or both. `--alerts-test` checks the setup. "Alerts" in `docs/status.md` has
the file, what raises an alert and how often.

**As a Tor onion service.** A site with the onion profile (Site settings, Profile) is served only with `--onion`, and `--onion` is
refused for any other site, so the two always go together. `--listen` and `--status` must be loopback, and `--status-public` and
`--public-url` are refused. Tor must be told `HiddenServiceExportCircuitID haproxy`: it then starts every connection with a PROXY
protocol version 1 line (one text line) whose source address carries the circuit's id, and `serve` closes, sending nothing, a
connection that doesn't begin with exactly that line (at most 107 bytes, read within 5 seconds). Posts are limited per circuit, since
every visitor reaches the server from Tor's own address; the circuit id lives only in the limiter's memory, only while its bucket isn't
full, and is never logged, and no address is kept. Answers carry the onion page policy, `Referrer-Policy: no-referrer`,
`X-Frame-Options: DENY` and `Cross-Origin-Opener-Policy: same-origin`, and no `Server` header. `webcraft-cli serve site.webcraft --onion
--print-torrc /var/lib/tor/my-site` prints the `torrc` lines to add (each with a comment; proof of work needs Tor 0.4.8) and starts
nothing. The signed canary and mirrors list (WC-25c) and local accounts (WC-25d) come later.

A site with sign-in providers needs one more thing: `--public-url https://example.org`, the address people reach it at, where providers
send them back (it can be left out on a loopback `--listen` address, which then stands for itself, and it is `https` unless it is
loopback). Each provider's client id and secret are read from the environment as `WEBCRAFT_AUTH_<ID>_CLIENT_ID` and
`WEBCRAFT_AUTH_<ID>_SECRET`, with the provider's id in capitals, and the site file never holds them.

Who has which role is kept with the people, in the data folder's `site.db`, and is read at every request, so a change is seen by the
next one. `webcraft-cli people <site.webcraft> --data DIR list` prints each person as an opaque id, a name, the provider's id and
their roles (never the `sub` or the issuer's address; `--json` gives the same as JSON). `grant <ID> <ROLE>` and `revoke <ID> <ROLE>` take
one of the site's roles and an id as `list` printed it, or its first 8 or more characters when they name one person. `forget <ID>`
deletes the person and their sessions; rows they wrote keep the id, which then names no one. These work with no server running; if one
is, a command waits up to 5 seconds for the file. To start a new site with someone able to moderate, add `--owner <provider-id>:<sub>`
to `serve`: that person is given every role of the site at start, or at their first sign-in if they haven't signed in yet. A `Store`
node can wire `person.id` into a `person` field to keep who wrote a row.

**When a flow runs.** Every flow's trigger also gives `time.now` (a date and time) and `time.today` (a date, in the site's time zone), from the
server's clock. Wire one into a field to keep when a row was saved. A form can't say it.

**Accounts on the site itself.** A site whose sign-in provider is the `local` kind keeps names and passwords in `site.db`, with no email
(a person who loses both their password and their recovery code loses the account), under `/_webcraft/auth/local/`. Who may make one is
the provider's `signUp` setting. `webcraft-cli people <site.webcraft> --data DIR add <NAME> [--role ROLE]...` prints a code that lets that one name make
an account (with `--role`, repeated, one of the site's roles it is given at sign-up): it works once, for 7 days, and is the only way in on a `closed` site. `people ... invite` prints a code that works once for
any name, on a site whose sign-up is `invite`; it is refused on a closed site (use `add`) and on an open one (needs none). The codes are
shown once and only their SHA-256 is kept. A site has at most one local provider; the onion profile allows it.

The forms can also stand on the site's own pages (WC-36, the element `served`). `serve` draws them for each visit, and sends a mistake, a
closed code or the recovery code back to the same page. If a page has the sign-in part, `/_webcraft/auth/sign-in` leads there, and so does a
page that is only for signed-in people. With no such page, `serve` shows its own plain pages, as before. A page with a part is never stored
by a browser or a cache (`Cache-Control: no-store`).

**Messages between services.** A site that lists services (WC-26a) runs them all in the one `serve` process, each with its own database:
`--data DIR/services/<id>/site.db`, made from that service's own migration, instead of one `site.db` (a site with no services is one
service, `site`, with its `site.db` as before; the people and sessions of sign-in are in the front service's database, and
`webcraft-cli people` looks there). A `Send` node writes the message into its service's outbox in the same transaction as the flow that
sends it, so a flow that fails sends nothing. Then a dispatcher hands it to the flow that takes it, in that flow's transaction, which also
records the message's id in the receiving service's inbox: an id already there has run, so it is only cleared from the outbox. That is
delivery that is exactly once in effect, and is **not ordered**. A fault (a node fault, a busy database) is tried again after 1 s, 2 s,
4 s and so on up to 5 minutes, and after 7 days the message is dead; data that doesn't fit the receiving trigger's fields, or a message no
flow takes, is dead at once. At most 10,000 messages wait per service; past that the flow that sends fails ("the outbox of service X is
full") and nothing is dropped. `GET /.well-known/webcraft-status` (the status listener) has a `services` entry with each outbox's waiting,
oldest age and dead messages and each inbox's count. The dead stay in the table for you: `webcraft-cli messages <site.webcraft> --data DIR
list` prints each one's id, service, name, tries and reason (never its data, which may hold what a visitor sent), `retry <ID>` puts one
back with a fresh 7 days, and `drop <ID>` deletes it. They work with no server running, like `people`.

**Services apart.** `webcraft-cli serve site.webcraft --service orders --peer mail=https://mail.example.org` runs one service of the site on
its own, possibly on another machine: its request triggers, its message triggers, its database (`--data DIR/services/orders/site.db`),
its outbox and its dispatcher. Pages and files are served only by the front service, and a site with sign-in providers can only run its
front service apart (the people live there). `--peer <service-id>=<address>`, repeated, says where each other service is, and every
service this one sends a message to needs one (start is refused naming it, "mail has no --peer"). An address is `https://…`, or
`http://` on this machine (loopback; the only kind the onion profile allows, since an `.onion` peer needs Tor's SOCKS proxy, which serve can't use yet); any other is refused, and
a refusal never repeats the address. `WEBCRAFT_CLUSTER_KEY` must be set in the environment of every `--service` process, the same in
all of them: at least 32 random bytes in base64 (`openssl rand -base64 32`). It is read from the environment only, is never printed or
logged, and a start without it, or with a short one, is refused. Without `--service`, `serve` runs every service in the one process, as
before, with no key and no peers. A message for a service run elsewhere is POSTed to `<peer>/_webcraft/events` as a
[CloudEvent](https://cloudevents.io) (structured mode, `application/cloudevents+json`, `specversion` 1.0, `type`
`webcraft.message.<name>`, `source` `/services/<sender>`, `id` the outbox id, `data` the fields), with `X-WebCraft-Timestamp` (unix seconds)
and `X-WebCraft-Signature` (`v1=` and the hex of HMAC-SHA256 over `timestamp + "." + body`). A 2xx, or a 409 `{"seen": true}` (the peer ran
it before), is delivered; a 4xx other than 408, 409 or 429 is dead at once; anything else, or no answer, is tried again with the backoff
above. The receiver checks, in this order and refusing in a few words: the body (at most 132 KiB) and its content type (413, 415), the
timestamp (within 300 s of its own clock), the signature (in constant time), and only then reads the JSON: a CloudEvent 1.0 whose `type`
begins `webcraft.message.` and whose message this service takes (400 for a bad event or data, 404 for a message it doesn't take). A bad
signature and a bad timestamp get the same 401, and each counts against the sender's address in the rate limit; a good event doesn't.
Then it runs the flow exactly as in one process: 202, or 409 `{"seen": true}` for an id it has run, or 503 if it is busy and the sender
should try again. Any other system that speaks CloudEvents and holds the key can send to a service. The status gains, for each service,
`peers` (when each peer was last delivered to, how many tries failed and the last reason) and `refused` (events refused, by kind), and
the log gets one line when a peer starts failing and one when it answers again. Neither the key, a signature, a body nor a message's data
is in any log, status or answer. Mutual TLS and the editor come later (WC-26e).

**Inside a private network** (`--private-network`, WC-26d). Services in containers reach each other by name over plain http
(`--peer mail=http://mail:8080`), which the rule above refuses. `--private-network` (with `--service`) also allows `http://` to a host that
is a single DNS label with no dot (a container's or a Compose service's name), or to a private address: RFC 1918 (`10/8`, `172.16/12`,
`192.168/16`), RFC 4193 (`fc00::/7`) or loopback. A public name, a name with a dot and any other address are still refused, `https://` peers
are allowed with or without it, and every message stays signed and timestamped. It is a relaxation: without TLS, anyone who can read that
network can read the messages, so the flag says the operator keeps it private, and one line in the log says so at every start. It is
refused for a site with the onion profile. A site that lists services is exported with a `deploy/` folder for this: a `Containerfile`, a
`compose.yaml` (one service for each service, each with its own volume, `--peer` and `--private-network`; only the front service publishes a
port, on `127.0.0.1:8080`), an `.env.example` with every variable empty, and a `README.md` that says what to do and what is not done (no
TLS, no orchestrator files). A site with the onion profile gets none, and the export says why.

## Sealing what visitors send

A form can take things that should never be readable on the server: a tip, a health question, a job application. A flow with a Seal node
encrypts them to your OpenPGP key before anything is stored. `serve` never has the key that opens them, and WebCraft has no way to.

**What it does for you:** someone who copies the disk or a backup, or breaks in later, can't read what was sent. **What it doesn't:** someone
who controls the server while a message arrives can read that one. And it can't hide that something was sent, or which keys open it.

In the editor, select the form and choose **Seal what this form sends** in Properties, or the same button in the flow's settings. The
flow then seals everything the form sends as soon as it arrives, stores only the sealed text, and its notice carries the sealed text too.
The button names the list of keys `tips`; a Seal node's settings change it. The sentence beside the button says what sealing does and
doesn't promise, and that it is not yet post-quantum.

Tell your visitors too. Insert has **This form is sealed**: put it on the page of the form. It says what the lock protects, how many keys open what a person sends, and until when. If no key can be used, it says that the
form is closed. **This form is sealed, with its keys** also shows the fingerprint of each key. Think before you use that one: with a fingerprint, a person can often find a name and an address on a key server. WebCraft does not
publish a page with one of them if a form of the page sends something that is not sealed.

You need [GnuPG](https://gnupg.org) on a computer that is **not** the server. Best is one that is never online.

1. Make a key. It asks for a passphrase; choose a long one, and don't lose it.

   ```bash
   gpg --quick-generate-key "Tips 2027" default default 2y
   ```

2. Make a spare the same way, with another name, and keep it somewhere else. **If you lose every key, everything sealed is lost.**

   ```bash
   gpg --quick-generate-key "Tips 2027 spare" default default 2y
   ```

3. Write both public keys to one file. This file is safe to copy anywhere. Never copy the secret keys to the server: `serve` refuses to
   start if it finds one.

   ```bash
   gpg --armor --export "Tips 2027" "Tips 2027 spare" > tips.pub.asc
   ```

4. Check the file on the server, or on any computer with WebCraft, before you put it in place. It says, for each key, whether it can be used
   and until when, by the same checks `serve` makes when it starts:

   ```bash
   webcraft-cli seal check tips.pub.asc
   ```

   It exits with 0 only when every key can be used. `--json` prints each key as the status does.
5. Put the file in the site's data folder as `seal/tips.pub.asc`. `tips` is the name the Seal node gives.
6. Start the site. The log says which keys can open what is sent; compare them with what `gpg --fingerprint` prints.
7. **Before you tell anyone about the form, send yourself a message and open it.** Copy the sealed text to the computer with the key:

   ```bash
   gpg --decrypt message.asc
   ```

   A long line goes on in the next one after `  \ `. Anything a sender writes is indented, so a name at the very left, like `message:`, is always the
   form's own. Use a window at least 80 columns wide.

When a key ends, or you revoke it, put a new file in place: `serve` takes it up within a minute. The log says a month ahead that a key is
ending. **With no key that works, the form is refused and says nothing was saved.** It never stores a message unsealed.

**Getting them out.** A page that shows a sealed field, for people with a role, offers each message as a file: the link "Sealed message
(.asc)" saves it as `<field>-<id>.asc`. Copy the files to the computer with the key and open each with `gpg --decrypt`.

**Pictures.** The server also seals the pictures that a form sends. Each picture is a separate file. The link "Sealed picture (.gpg)" saves it as `<field>-<id>.gpg`. To open it on the computer with the key:

```bash
gpg --output photo.jpg --decrypt photo-0123456789abcdef0123456789abcdef.gpg
```

- The file is a JPEG or a PNG. Most programs open it with one of these names.
- The server removes the location, the time and the camera data before it seals a picture.
- The operator of the server can see that a picture arrived, the approximate time and the approximate size. The operator cannot open the picture.
- The server has the picture in memory for a moment when it arrives. A person who controls the server at that moment can see it.
- The seal does not show who sent a picture, or that a picture and a message belong together. A person who controls the server can move a picture to a different message.
- WebCraft Offline does not open pictures yet. If you made your keys with it, use `gpg --import` with the file of the secret key on the offline computer.
- Each person who has your public key can seal a file to it. The file can be dangerous. Open pictures on a computer that has no other use.

**Or read them on the offline machine, with WebCraft Offline.** On the server, put the newest tips in a parcel. `tips` before the colon
is the list of keys the Seal node names; `tips.tip` is the collection and its sealed field:

```bash
webcraft-cli parcel make site.webcraft --data ./webcraft-data --need open-tips=tips:tips.tip tips.parcel
```

Only sealed values go into the parcel, and only those sealed to the keys in `seal/tips.pub.asc`, at most the newest 256 (newest by when the server stored them; tips sent within a moment of each other may be stored in either order). When there are
more, it says how many, and the command that carries the next ones (it ends in `:before=` and the oldest tip's id). Carry `tips.parcel` to the
offline machine on a stick, open it in WebCraft Offline and choose **Start: read the tips of tips**. Unlock the key in use or the spare, and
read the tips one at a time. Anyone with your public keys can seal a message, so a tip is someone's words, not the server's. **Save this tip
as a file** keeps one as plain text in a folder you choose, never in the parcel. When you're done,
you choose whether the parcel carries back which tips you marked read: only their numbers, nothing they said. Back on the server, `webcraft-cli
parcel take tips.parcel --data ./webcraft-data` says so. Wipe the stick before it goes to the offline machine again.

**Not yet post-quantum.** Keys made this way are safe against anyone today. Someone who keeps a copy of what was sealed could open it with a
large quantum computer, if one is ever built. There is no post-quantum key yet that GnuPG and the other OpenPGP programs all open, so WebCraft
accepts today's keys and says so: in the log when it starts, and as `post_quantum: false` in the status. When that changes, this page will say
which key to make. Until then, a key that ends after two years (as above) limits how much one key protects.

**If a reverse proxy is in front of the server.** The proxy gets each message and picture before the server seals it. Many proxies write a large request to a
temporary file on the disk. That file is not sealed, and a person can find it again after the proxy deletes it. nginx does this by default. To stop it, put these lines in the `location` of the site:

```nginx
proxy_http_version 1.1;
proxy_request_buffering off;
```

- For a different proxy, find the setting for request buffering in its manual.
- Do not use a proxy service of another company (a CDN) for this form. That company can read what the visitor sends.
- The onion profile uses no reverse proxy.

**On the server, encrypt the swap space and stop crash dumps.** Each message and picture is in memory, not sealed, for a moment. The system can copy that memory to the disk. A data folder that held messages from before
you sealed them still holds them: start a new one.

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

Every limit the server keeps against abuse is yours to set, in `limits.toml` in the `--data` folder. Without the file, the server
keeps today's values. To see them all, each with what it is for:

```sh
webcraft-cli serve site.webcraft --data ./data --print-limits > ./data/limits.toml
```

Then change what you like. Each line is `key = whole number`, and 0 means no limit, so only the machine bounds that work. A key you
leave out keeps its value. An unknown key, a key given twice or a value that isn't a whole number stops the start, with the line's
number. The server reads the file when it starts, and its log says so when the file changes anything.

- `posts.burst` and `posts.per_hour`: posts in a row from one address, and how many an hour it gets back (60 and 3600). Either at 0
  turns the post limit off. `posts.peers_remembered` is how many addresses it keeps count of.
- `requests.*`: requests handled at once (256), the largest body (64 KiB), the fields read from a sign-in request (16), and the
  seconds a client has to send its body (10).
- `pictures.*`, for pictures that visitors send: the largest request with one (20 MiB), the pixels one is opened with (50 million, which takes 200 to 600 MB of memory while it is opened), the seconds it
  may take to arrive (60), how many may arrive at once (16, each held in memory until it is whole) and be opened at once (1), and the bytes of all that are kept (10 GiB). On a small server, lower `pictures.pixels` first.
- `sign_in.*`: the largest local sign-in form, the longest `next` or `code`, and how many names' failed sign-ins are remembered.
- `pages.bytes` and `pages.rows`: where a filled page is cut short (1 MiB), and the rows one list or month grid reads (no limit).
- `flows.*`: the steps one run takes, the times one For each goes round, how deep loops nest, the seals one run makes, and the
  seconds it has.
- `outbox.messages`, `messages.waiting`, `messages.wait_seconds`: how much mail and how many messages may wait, and how long.
- `onion.waiting`: connections waiting to send their PROXY line, under the onion profile.
- `outside.answer_bytes`: the largest answer read from a sign-in provider or another service.

Alerts have their own: `per_hour` in `alerts.toml` (10; 0 for no limit).

Raising or removing a limit lets one visitor cause more work, so think of who can reach the server before you do.
