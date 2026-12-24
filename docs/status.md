# The operator's status

`webcraft-cli serve` can answer a short status for whoever runs it: is the site healthy, did its flows fail, how full is its storage.
It is counts only, and it is off unless you ask for it.

```
webcraft-cli serve site.webcraft --status 127.0.0.1:8081
```

This opens a second listener. It answers `GET /.well-known/webcraft-status` with JSON and nothing else: any other path is a 404 and any
other method a 405. The site's own address never answers that path; there it is a 404 like any path the site doesn't have.

## Who can read it

There is no password or token. Whoever can reach the port can read it, so the default is a loopback address, which only this machine
can reach. An address that isn't on this machine is refused unless you also give `--status-public`; the server then logs that anyone who
can reach the address can read the status. To read it from elsewhere, an SSH tunnel or a reverse proxy that asks who is calling is
better than `--status-public`.

## What is in it

The shape is in `docs/status.schema.json` (JSON Schema 2020-12) and is version 1. A test checks the live answer against it.

- `webcraft`, `started` (RFC 3339, whole seconds, UTC) and `uptime_s`.
- `site`: `pages`, and `problems`, the number of findings of the site's checks by kind (`no_h1: 1`), and `island_scripts` (#85b):
  `allowed`, the different island scripts the page policy allows by hash, and `blocked`, those that don't run because the site's setting
  is `blocked` plus each script address, event handler or `javascript:` address an island holds that no policy here allows. Counts only.
  The site doesn't change while it is served, so this is worked out once at start.
- `flows`: for each flow id, `runs` (requests, messages from other flows and scheduled times, whose first node began), `failures` (a node fault, a busy database or the time limit),
  `refused` (requests refused before any node ran: too big, the wrong kind, or failing the trigger's fields) and `last_failure` (or
  null). A visitor's request judged wrong by a `Validate` node, or a `Get` for a row that isn't there, is a run but not a failure.
- `pages` (WC-28b): for each page that shows data (a hole, a repeat or an item page), by its slug, `renders` (times it was drawn and sent) and
  `refused` (requests turned away at the gate, or by the run-time check of what the page shows). Empty for a site with none. Slugs and
  counts only: never an id, a row or a path asked for.
- `storage`: `db_bytes` (the SQLite file and its log; with services, every service's together), `rows` (a count for each collection) and
  `mail` (`waiting` files and the `limit`: the files `Notify` writes for the operator's mail program; a service's `outbox` below is its
  messages, a different thing). Before this name was `storage.outbox`; there is no alias.
- `schedules` (WC-32): for each flow that runs on a schedule, `every` (`hour`, `day` or `week`), `due` (when it runs next, UTC), `last_run` (when
  it last ran to its end, kept over a restart, or null) and `failed_tries`. While a run that failed is being tried again, `due` is in the past
  and `failed_tries` is above 0: that is what to watch for. Empty for a site with none.
- `services` (WC-26b): one entry for each service of the site, by its id (a site with none has one, `site`), each `{ outbox: { waiting,
  oldest_age_s, dead }, inbox: { count } }`. The outbox is where the service's `Send` nodes put messages until the flow that takes them has
  run: `waiting` is those not yet delivered and not given up (at most 10,000: past it a flow that sends fails), `oldest_age_s` the age of
  the oldest of them in seconds (0 when none waits) and `dead` those that gave up and are kept for the operator (`webcraft-cli messages
  list`). The inbox holds the ids of messages the service has taken, so one message runs once; `count` is how many (an id is dropped after 14
  days). Counted with the rows. Counts and an age only: never a message's name or data. A service run apart (`serve --service`, WC-26c) reports
  only itself, and each entry also has `peers` and `refused`. `peers` has one entry for each `--peer`, by the service's id: `last_delivered`
  (RFC 3339, or null when none has been delivered since the start), `failures` (tries that failed, since the start) and
  `last_failure_reason` (a few words, like "the peer orders answered 503", or null). `refused` counts the events the service refused since
  the start, by kind: `signature` (didn't verify, or none), `timestamp` (more than 300 s from now, missing or not a number), `format` (too
  big, the wrong content type, or not a CloudEvent of a message with data that fits) and `unknown` (a message the service doesn't take).
  A process that runs every service has `peers` empty and `refused` all 0.
- `auth`, only when the site has sign-in providers: for each provider id, `sign_ins` (people signed in with it), `refused` (sign-ins that
  came back and were refused: an unknown, used or old state, a refused code, an ID token that failed a check) and `sessions` (sessions made
  through it that haven't ended; counted with the rows). Counts only: no person, name or address, and nothing a provider sent.
- `people` and `roles`, only when the site has sign-in providers: how many people have signed in, and for each role the site declares how
  many of them have it (0 when no one does; counted with the rows). Counts only: no id, name or `sub`.
- `rate`: `limited`, the posts refused by the rate limit: per address, or per Tor circuit under `--onion`. Nothing in it says which.
- `canary` (WC-25c): the operator's signed canary and mirrors list, described below. `operator_key` is the fingerprint of
  `operator.pub.asc` (public, and for readers to compare) or null; `canary` and `mirrors` are each `{ present, verified, signed,
  age_days, stale, reason }`.
- `sealing` (WC-35a): for each list of keys the site seals to, by its name (`tips`), its `keys`, each `{ fingerprint, usable, post_quantum, ends, reason }`: whether
  what is sent now is sealed to it, when that ends (null for never), and why not when it isn't.
  `post_quantum` is false for every key today (see the guide). `file_fault` says what is wrong with the list's
  file when the keys in use are those it held before, else null. `sealed` and `failed` count since the start; `failed` is how many were refused
  because nothing could be sealed. **Watch `ends` and `failed`.** Empty for a site that seals nothing. Never a name or an address from a key.
- `alerts` (WC-22e2): for each channel, `ntfy` and `mail`, `{ on, sent, failed, held_back }`: whether `--data/alerts.toml` sets it up, the
  alerts sent, those that couldn't be sent after a second try, and those held back because more than 10 went that hour. Counts only:
  never the topic, the token or what an alert said.

All counts are since the server started, except `schedules`, and `outbox` and `inbox` in `services`, which are what the databases hold now. The count of rows (and of `schedules` and `services`) is asked of the database at most once a second, however often status is
read; the last answer is kept. If the database can't be read, the answer is a 503 with `{"version": 1, "error": "…"}`.

## Reading it in the editor

The Publish area's Status tab has a **Status address** field and a **Read status** button. Given the address of this listener (for example
`http://127.0.0.1:8081`, through a tunnel if the server is elsewhere), it reads the answer once each time you choose Read status and shows,
in words, each flow's runs, failures, refused requests and last failure, the rows of each collection, the mail waiting against its limit,
each service's outbox waiting against 10,000, and the posts the rate limit refused. It reads version 1 only: any other answer is said to be
one it doesn't read. The address is kept only while the document is open.

## What is never in it

A field's value, a row, the text or data of a message, a name or an address from a key, a path a visitor asked for, an address, a header. Flow ids and collection names come from
the site file, not from visitors. The log lines about status say the same: the address you gave, and nothing a visitor sent.

Every answer has `Cache-Control: no-store` and `X-Content-Type-Options: nosniff`, and no CORS headers, so a web page on another origin
can't read it.

## The signed canary and mirrors list

An operator can publish a canary (a short statement, dated and signed, that nothing has happened that they could not say) and a list of
mirrors. WebCraft never holds the key and never writes or signs these files: the operator writes `canary.txt` and `mirrors.txt`,
clearsigns each with their own OpenPGP key (`gpg --clearsign canary.txt`), and puts three files in the data folder, `--data`:

- `canary.txt.asc` and `mirrors.txt.asc`: the cleartext-signed files (RFC 9580 §7);
- `operator.pub.asc`: the operator's public key (one key; `gpg --armor --export <fingerprint>`).

All three are optional. They are read at start and again when a file's modification time or size changes, looked at no more than once a
minute. `serve` serves them on any site, onion or not, at `/canary.txt` and `/mirrors.txt`, byte for byte as written, as
`text/plain; charset=utf-8` with `Cache-Control: no-store`; a missing file is a 404 like any path the site doesn't have. A file over
64 KiB, or one that is a link, isn't served. A page, form or request path of the site can't be `canary.txt` or `mirrors.txt`.

Verifying is done by craft-libs' OpenPGP crate and nothing else. A file is `verified` only when its signature checks against
`operator.pub.asc`, covers all of the text (nothing outside the signed block but white space), and the key was valid when it was
signed. `signed` is then the signature's creation time, and `age_days` the whole days since. **A file that doesn't verify is still
served exactly as written**, so a reader can check it themselves; status says `"verified": false` and `reason` says why in a few words
(for example "signed by another key than the operator's", "the text was changed after it was signed", "no operator.pub.asc to check it
against"). It never says what the file holds.

`stale` is true when the file was signed more than `canaryDays` ago (the site's setting, 14 unless set, at least 1; the editor's Site
settings has it as "Canary is stale after (days)"). A file that is there but isn't verified is also stale, because it assures nothing (its `reason` says why); a missing file isn't (`present` is false). While a verified canary is stale `serve` logs "the canary is N days old", once a day. The key's fingerprint is logged at
start and whenever the key file changes. No log line has the text of a file.

## Alerts

Status answers when it is asked. Alerts are for when nobody is asking: `serve` looks at the same counts once a minute and, when a line is
crossed, tells you where you already look. Nothing goes to a third party you didn't choose, and an alert says no more than status would.

### Setting it up

Put a file called `alerts.toml` in the data folder (`--data`). Without one there are no alerts and nothing is said about them.

```toml
# Where alerts go: an ntfy topic, the mail folder, or both.
ntfy = "https://ntfy.example.org/my-site-alerts"
ntfy_token_file = "ntfy.token"   # optional: a file inside --data holding the topic's access token
mail = true                      # also write each alert into the mail folder
db_alert_mb = 500                # optional: say when the database passes 500 MB
```

- **`ntfy`** is a topic on an [ntfy](https://ntfy.sh) server: your own, or one you trust. It must be `https://`, or `http://` to a server
  on this machine. It holds no user name, password, `?` or `#`; a token goes in its own file. Under `--onion` the server must be an
  `.onion` address or on this machine, because an onion site keeps no clearnet connection of its own.
- **`ntfy_token_file`** names a file inside the data folder that holds the token, on one line. Make it yours alone (`chmod 600
  ntfy.token`): `serve` won't start if anyone else can read it, and says which mode it found. It is read again when it changes, so you can
  replace the token without a restart. The token is sent only to the topic, as `Authorization: Bearer …`, and is never logged, printed or
  put in status or an error.
- **`mail = true`** writes each alert as a file in the mail folder, the one `Notify` writes for your mail program (`storage.mail`). Whatever
  already sends that folder's mail sends alerts too. They count against its limit of 10,000.
- **`db_alert_mb`** turns on the database-size alert. It is off unless set.

Any other key, a key set twice, or a value of the wrong kind stops `serve` at start, naming the line.

To check the setup without starting the site:

```sh
webcraft-cli serve site.webcraft --data ./webcraft-data --alerts-test
```

It sends "test alert from <site name>" through each channel, prints a line for each ("ntfy: sent to ntfy.example.org", "mail: written to
outbox/…") and exits with 1 if any failed. When `serve` starts with alerts on, one line says where they go: "alerts go to the ntfy server
at ntfy.example.org and the mail folder".

### What raises an alert

Each is a line crossed in the counts above:

| Alert | When |
|---|---|
| A flow is failing | one flow's `failures` went up by 5 or more in 10 minutes |
| A schedule is behind | a scheduled flow has failed 3 tries in a row |
| A folder is filling | the mail folder or a service's outbox is past 80% of its limit, and again past 95% |
| Messages gave up | a service's `dead` went up in the last 10 minutes |
| A peer is unreachable | `serve --service`: 5 failed tries to a peer in 10 minutes with none delivered |
| The rate limit is busy | 100 or more requests refused in 10 minutes |
| The database is large | `db_bytes` past `db_alert_mb` |
| The canary | it is stale or doesn't verify |
| Sealing | a key stops being usable within 14 days, or a send couldn't be sealed |

An alert is a short fixed sentence, for example:

```text
contact-site: flow `contact` failed 7 times in the last 10 minutes (last at 14:02 UTC).
still: contact-site: the canary is 20 days old.
cleared: contact-site: flow `contact` is no longer failing.
```

### How often

- An alert is sent when a condition **starts**. While it lasts you hear again only every 6 hours ("still: …"), or once a day for the
  canary.
- When it ends you get one "cleared: …", so you know you can stop looking.
- Each channel sends at most 10 alerts an hour. The 11th is "alerts are paused until HH:MM UTC", and the rest of that hour is held back
  and counted in status.
- A send that fails is tried once more a minute later, then dropped and counted as failed, with a line in the log.

### In status

`alerts` has `ntfy` and `mail`, each `{ on, sent, failed, held_back }`. **Watch `failed`**: it means alerts aren't reaching you.

### What an alert never says

The same as status: no value, row, message, address, header, name of a person, reason a peer or key gave, or a sealing list's name. An
onion site's alerts don't say it is an onion site or give its address.

## Not yet

A history, a page for people, settable lines for the alerts other than the database size, and other metrics formats are later slices.
