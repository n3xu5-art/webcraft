# Running a site with `serve`

`webcraft-cli serve` shows the pages of a site, and runs its backend flows. This page tells you how to start it, and how to manage people, alerts
and limits.

More about the server is on these pages:

- [Sealing what visitors send](sealing.md): encrypt what a form sends, so that only you can read it.
- [Services](services.md): messages between services, services on different machines, and containers.
- [Pages that show data](data-pages.md): lists, months, item pages, search, feeds and podcasts.
- [Rows from and to other places](rows.md): a spreadsheet, and the pages of other sites.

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
