# The status of a site that runs

`webcraft-cli serve` can tell the operator how a site is: is it healthy, did its flows fail, how full is its storage. It gives only counts, and it is
off unless you ask for it.

```
webcraft-cli serve site.webcraft --status 127.0.0.1:8081
```

This opens a second address. It answers `GET /.well-known/webcraft-status` with JSON, and nothing else: a different path gives a 404, and a
different method gives a 405. The address of the site itself never answers this path.

The format is version 1, in `docs/status.schema.json` (JSON Schema 2020-12). A test compares the real answer with it.

## Who can read it

**There is no password.** Each person who can reach the port can read it. So use an address that only this machine can reach (`127.0.0.1`). `serve`
refuses a different address, unless you also give `--status-public`. The log then says that each person who can reach the address can read
the status. With `--onion`, `serve` always refuses `--status-public`.

To read it from a different computer, use an SSH tunnel. Or put a web server in front that asks for a password. Both are better than `--status-public`.

## What you must watch

| Look at | It means |
|---|---|
| `flows`: `failures` | A flow stopped with an error |
| `schedules`: `failed_tries` above 0, and `due` in the past | A flow with a schedule failed, and the server tries again |
| `services`: `outbox`, `waiting` and `dead` | Messages wait, or the server stopped trying to send them |
| `storage`: `mail`, `waiting` | Your mail program does not send the files that `Notify` writes |
| `sealing`: `ends` and `failed` | A key ends soon, or the server could not seal something and refused it |
| `canary`: `stale` | Sign the canary again. If `verified` is false, `reason` says what is wrong with it |
| `canary`: `present` | If it is false, the canary is not there. **No alert tells you this** |
| `alerts`: `failed` | The alerts do not reach you |

[Alerts](#alerts) tell you about most of these without a question.

## What is in it

Most counts start at zero when the server starts. These show what is there now: `storage`, `schedules`, `people`, `roles`, the `sessions` of `auth`, and `outbox` and
`inbox` in `services`. The server counts
rows, schedules and services one time each second at most, and uses that answer again. If it cannot read the database, the answer is a 503 with
`{"version": 1, "error": "…"}`.

**The server**

- `webcraft` (the version), `started` (UTC) and `uptime_s`.

**`site`,** calculated one time at the start, because the site does not change while it runs:

- `pages`: how many.
- `problems`: what the checks of the site found, as a count for each kind (`no_h1: 1`).
- `island_scripts`: scripts in HTML islands. `allowed` is how many different ones the page policy permits. `blocked` is how many do not run. These are
  all scripts if the site has the setting `blocked`, and also script addresses, event handlers and `javascript:` addresses that no policy permits.

**`flows`,** for the id of each flow:

- `runs`: how many times its first node started. A request, a message from a different flow, or a time in the schedule can start it.
- `failures`: a node failed, the database was busy, or the time limit ended it.
- `refused`: requests that the server refused before a node ran, because they were too large, of the wrong type, or did not fit the fields.
- `last_failure`: the time, or null.

If a `Validate` node says that the request of a visitor is wrong, or if a `Get` finds no row, that is a run and not a failure.

**`pages`,** for each page that shows data:

- `renders`: how many times the server made and sent it.
- `refused`: requests that the server refused, because the person has no right to see the page, or because the check of its data failed.

**`storage`**

- `db_bytes`: the size of the SQLite file and its log. If there are services, this is the sum of all of them.
- `rows`: a count for each collection.
- `mail`: the files that `Notify` writes for your mail program: `waiting`, and the `limit`. They are in the folder `outbox` in the data folder. The `outbox` of a service is
  a different thing.

**`schedules`,** for each flow with a schedule:

- `every`: `hour`, `day` or `week`.
- `due`: when it runs next (UTC).
- `last_run`: when it last ran to its end, or null. The server keeps this after a restart.
- `failed_tries`: above 0 while the server tries a failed run again.

**`services`,** for each service. A site with no services has one, with the name `site`.

- `outbox`: messages of `Send` nodes that wait for their flow. `waiting` can go up to 10,000 (`messages.waiting` in `limits.toml`). After that, a flow that sends fails. `oldest_age_s` is the age of
  the oldest one in seconds. `dead` counts the messages that the server does not try again. It keeps them for you: `webcraft-cli messages list` shows them.
- `inbox`: `count` is how many ids of messages the service keeps, so that one message runs only one time. It forgets an id after 14 days.
- `peers`: for each `--peer`, if a service runs alone (`serve --service`). If all services run together, this is empty. `last_delivered` is the time, or null. `failures` counts the tries that failed.
  `last_failure_reason` is a short text, such as "the peer orders answered 503", or null.
- `refused`: messages that a service refused, if it runs alone. If all services run together, these are 0: `signature` (wrong or missing), `timestamp` (more than 300 seconds from now, or missing), `format`
  (too large, the wrong type, or not a CloudEvent with data that fits) and `unknown` (the service does not take this message).

A service that runs alone reports only itself.

**Only if the site has sign-in providers**

- `auth`, for each provider: `sign_ins`, `sessions` (those that did not end) and `refused`. A sign-in is refused if its state is unknown, used or old, if the provider
  refuses the code, or if the ID token fails a check.
- `people`: how many people signed in.
- `roles`: for each role of the site, how many people have it.

**`rate`**

- `limited`: how many posts the rate limit refused. It counts for each address, or for each Tor circuit with `--onion`. It does not say which.

**`canary`** (see [below](#the-signed-canary-and-the-list-of-mirrors))

- `operator_key`: the fingerprint of `operator.pub.asc`, or null. It is public, so that readers can compare it.
- `canary` and `mirrors`: `present`, `verified`, `signed`, `age_days`, `stale` and `reason`.

**`sealing`,** for each list of keys, by its name:

- `keys`: for each key `fingerprint`, `usable` (does the server seal to it now), `post_quantum`, `ends` (null if it never ends, or if the key is not usable) and `reason` (why it is not usable).
  `post_quantum` is false for each key of today ([guide](guide/sealing.md)).
- `file_fault`: what is wrong with the file of the list, or null. If there is a fault, the server uses the keys that it had before.
- `sealed` and `failed`: `failed` counts what the server refused because it could not seal it.

**`alerts`,** for `ntfy` and `mail`:

- `on`, `sent`, `failed` (also after a second try) and `held_back` (more than the limit for that hour).

## What is never in it

- the value of a field, a row, or the name, text or data of a message
- the name, id or `sub` of a person, or anything that a provider sent
- a name or an address from a key
- a path that a visitor asked for, the address of a visitor or of a peer, or a header
- the topic or the token of the alerts, or the text of an alert.

The ids of flows and the names of collections and pages come from the site file, not from visitors. The log about the status says only the address that you
gave.

Each answer has `Cache-Control: no-store` and `X-Content-Type-Options: nosniff`, and no CORS headers. So a web page at a different address cannot read it.

## Read it in the editor

In the Publish area, open **Status**. Write the address in **Status address**, for example `http://127.0.0.1:8081`, and press **Read status**. If the server is on a
different computer, use a tunnel.

The editor reads the status one time for each press. It shows in words:

- the runs, failures, refused requests and last failure of each flow
- the rows of each collection
- how full the mail folder and the outbox of each service are
- the posts that the rate limit refused.

It knows only version 1. It forgets the address when you close the site.

## The signed canary and the list of mirrors

A canary is a short, signed statement with a date. It says that nothing happened that you are not permitted to tell. You can also publish a signed list of mirrors.

**WebCraft never has your key, and never writes or signs these files.** You do it on your own computer. Never put the
secret key on the server.

1. Write `canary.txt` and `mirrors.txt`.
2. Sign each one with your own OpenPGP key: `gpg --clearsign canary.txt`.
3. Put these files in the data folder (`--data`). You can leave out each of them:
   - `canary.txt.asc` and `mirrors.txt.asc`, the signed files (RFC 9580 §7)
   - `operator.pub.asc`, your public key, with only one key in it: `gpg --armor --export <fingerprint>`.

`serve` reads them at the start. It reads them again when their time or size changes, and it looks one time each minute at most.

**What visitors get.** Each site shows them at `/canary.txt` and `/mirrors.txt`, exactly as you wrote them, as `text/plain; charset=utf-8` with `Cache-Control: no-store`.
If a file is not there, the answer is a 404. `serve` does not send a file that is larger than 64 KiB, or that is a link. No page, form or request of the site
can have the path `canary.txt` or `mirrors.txt`.

**What the status says.** Only the OpenPGP crate of craft-libs checks the signature.

- `verified` is true only if the signature fits `operator.pub.asc`, covers all of the text, and the key was valid at that time. Without `operator.pub.asc`, no file verifies.
- `signed` is the time of the signature, and `age_days` the full days since then.
- **A file that does not verify still goes out as you wrote it,** so that a reader can check it. The status then says `"verified": false`, and `reason` says why. For
  example: "the text was changed after it was signed". It never says what is in the file.
- `stale` is true if the signature is older than `canaryDays`. This is "Canary is stale after (days)" in Site settings: 14 unless you change it, and 1 at least. A file that
  does not verify is stale too. A file that is not there is not stale: `present` is false.

While a verified canary is stale, the log says "the canary is N days old" one time each day. The log has the fingerprint of your key at the start, and when the key file
changes. It never has the text of a file.

## Alerts

The status answers when you ask. Alerts tell you when you do not ask. `serve` looks at the same counts each minute, and writes to you when there is a problem. Nothing goes to a
company that you did not choose. An alert has the name of the site, and apart from that no more than the
status. The ntfy server can read this name.

### Turn them on

Put a file with the name `alerts.toml` in the data folder (`--data`). Without it, there are no alerts.

```toml
# Where alerts go: an ntfy topic, the mail folder, or both.
ntfy = "https://ntfy.example.org/my-site-alerts"
ntfy_token_file = "ntfy.token"   # optional: a file in --data with the access token of the topic
mail = true                      # also write each alert into the mail folder
db_alert_mb = 500                # optional: say when the database is larger than 500 MB
```

- **`ntfy`** is a topic on an [ntfy](https://ntfy.sh) server. Use your own server, or one that you trust. The address starts with `https://`. It can start with `http://` only
  for a server on this machine. It cannot have a user name, a password, `?` or `#`. With `--onion`, the server must be on this machine or have an `.onion` address, because
  an onion site makes no connection outside Tor.
- **`ntfy_token_file`** is a file in the data folder with the token on one line. Only you can have the right to read it: `chmod 600 ntfy.token`. If other people can read it, `serve` does not
  start, and says which rights it found. You can change the token without a restart. The token goes only to the topic (`Authorization: Bearer …`). It is never in a log, in
  the status or in an error.
- **`mail = true`** writes each alert as a file into the mail folder (`storage.mail`), where `Notify` writes too. The program that sends that mail also sends the alerts. They count for the
  limit of 10,000 (`outbox.messages` in `limits.toml`).
- **`db_alert_mb`** turns on the alert about the size of the database.
- **`per_hour`** is the largest number of alerts in an hour for each place: 10 if you do not set it, and 0 for no limit.

If the file has a different key, a key two times, or a value of the wrong type, `serve` does not start, and names the line.

Test it without the site:

```sh
webcraft-cli serve site.webcraft --data ./webcraft-data --alerts-test
```

This sends "test alert from <site name>" to each place, and prints a line for each, such as "ntfy: sent to ntfy.example.org". If one fails, the command ends with 1. When `serve`
starts with alerts, one line in the log says where they go.

### What starts an alert

| Alert | When |
|---|---|
| A flow fails | the `failures` of one flow go up by 5 or more in 10 minutes |
| A schedule is late | a flow with a schedule failed 3 times in a row |
| A folder fills | the mail folder or the outbox of a service has more than 80% of its limit, and again at 95% |
| Messages stopped | the `dead` of a service went up in the last 10 minutes |
| A peer does not answer | with `serve --service`: 5 failed tries in 10 minutes, and no message arrived |
| The rate limit is busy | it refused 100 or more requests in 10 minutes |
| The database is large | `db_bytes` is above `db_alert_mb` |
| The canary | it is stale, or it does not verify. If the file is gone, there is no alert. The alerts do not look at `mirrors` |
| Sealing | a key ends in less than 14 days, or the server could not seal something |

An alert is a short sentence, for example:

```text
contact-site: flow `contact` failed 7 times in the last 10 minutes (last at 14:02 UTC).
still: contact-site: the canary is 20 days old.
cleared: contact-site: flow `contact` is no longer failing.
```

### How frequently

- You get an alert when a problem **starts**. While it continues, you get "still: …" each 6 hours, or one time each day for the canary.
- When it ends, you get one "cleared: …".
- Each place gets 10 alerts in an hour at most (`per_hour`). The next one says "alerts are paused until HH:MM UTC". The status counts the others in `held_back`.
- If an alert fails, `serve` tries it one more time after a minute. Then it counts it as `failed`, with a line in the log.

An alert never says the reason that a peer or a key gave, or the name of a sealing list. The alerts of an onion site do not say that it is an onion site, and do not
have its address.

## What it cannot do yet

It keeps no history, and there is no page for people. You cannot change when an alert starts, apart from the size of the database, and there is no other format for the counts.
