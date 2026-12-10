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
- `site`: `pages`, and `problems`, the number of findings of the site's checks by kind (`no_h1: 1`). The site doesn't change while it is
  served, so this is worked out once at start.
- `flows`: for each flow id, `runs` (requests whose first node began), `failures` (a node fault, a busy database or the time limit),
  `refused` (requests refused before any node ran: too big, the wrong kind, or failing the trigger's fields) and `last_failure` (or
  null). A visitor's request judged wrong by a `Validate` node, or a `Get` for a row that isn't there, is a run but not a failure.
- `storage`: `db_bytes` (the SQLite file and its log), `rows` (a count for each collection) and `outbox` (`waiting` files and the `limit`).
- `auth`, only when the site has sign-in providers: for each provider id, `sign_ins` (people signed in with it), `refused` (sign-ins that
  came back and were refused: an unknown, used or old state, a refused code, an ID token that failed a check) and `sessions` (sessions made
  through it that haven't ended; counted with the rows). Counts only: no person, name or address, and nothing a provider sent.
- `people` and `roles`, only when the site has sign-in providers: how many people have signed in, and for each role the site declares how
  many of them have it (0 when no one does; counted with the rows). Counts only: no id, name or `sub`.
- `rate`: `limited`, the posts refused by the rate limit: per address, or per Tor circuit under `--onion`. Nothing in it says which.

All counts are since the server started. The count of rows is asked of the database at most once a second, however often status is
read; the last answer is kept. If the database can't be read, the answer is a 503 with `{"version": 1, "error": "…"}`.

## What is never in it

A field's value, a row, the text of a message, a path a visitor asked for, an address, a header. Flow ids and collection names come from
the site file, not from visitors. The log lines about status say the same: the address you gave, and nothing a visitor sent.

Every answer has `Cache-Control: no-store` and `X-Content-Type-Options: nosniff`, and no CORS headers, so a web page on another origin
can't read it.

## Not yet

Alerts through ntfy or email, a history, a page for people, and other metrics formats are later slices.
