# Services

A site can have more than one [service](backend.md#services). This page tells you how `serve` runs them: all in one process, or each one alone, also on different
machines.

## All services in one process

`webcraft-cli serve site.webcraft` runs all services of the site in one process. You need no key, and no more settings.

- Each service has its own database, `--data DIR/services/<id>/site.db`, which `serve` makes from the migration of that service.
- A site with no services is one service with the name `site`. Its database is `site.db`.
- The people and the sessions of sign-in are in the database of the front service. `webcraft-cli people` uses that one.

## How messages travel

1. A `Send` node writes the message into the outbox of its service. It does this in the same transaction as the flow. So a flow that fails sends nothing.
2. A dispatcher gives the message to the flow that takes it. That flow runs in its own transaction, and also writes the id of the message into the inbox of
   its service.
3. If the id is already in the inbox, the flow ran before. Then the message only goes out of the outbox.

So the effect of each message occurs exactly one time. **The messages do not have a fixed order.**

If something goes wrong:

- **A node has a fault, or the database is busy:** the dispatcher tries again after 1 s, 2 s and 4 s. Each wait is two times the last one, up to 5 minutes. After
  7 days, the message is dead.
- **The data does not fit the fields of the trigger, or no flow takes the message:** the message is dead immediately.
- **The outbox is full:** at most 10,000 messages can wait in each service. After that, the flow that sends fails ("the outbox of service X is full"). That
  flow saves nothing and sends nothing. The messages that wait stay in the outbox.

The status has a `services` entry ([Running a site with `serve`](serving.md#see-how-it-runs)). For each outbox, it shows the messages that wait, the age of the oldest one, and the
dead messages. For each inbox, it shows the count.

Dead messages stay in the table. These commands also work with no server running:

| Command | What it does |
|---|---|
| `webcraft-cli messages <site.webcraft> --data DIR list` | Prints the id, the service, the name, the number of tries and the reason of each dead message. It never prints the data, because a visitor can be the source of it |
| `… retry <ID>` | Puts a message back, with 7 new days |
| `… drop <ID>` | Deletes a message |

## Each service alone

```sh
webcraft-cli serve site.webcraft --service orders --peer mail=https://mail.example.org
```

This runs one service of the site. Another service can run on a different machine. The process has the request triggers, the message triggers, the database
(`--data DIR/services/orders/site.db`), the outbox and the dispatcher of that service.

- Only the front service shows pages and files.
- If the site has sign-in providers, only the front service can run alone, because the people are there.

**The addresses of the other services.** Give `--peer <service-id>=<address>` for each service that this one sends a message to. If you do not give one, `serve` does
not start, and says which one: "mail has no --peer". An address must be one of these:

- `https://…`
- `http://` on this machine (loopback). With the onion profile, this is the only possible type. An `.onion` peer needs the SOCKS proxy of Tor, and
  `serve` cannot use that yet.

`serve` refuses all other addresses. The refusal never repeats the address.

**The key.** Set `WEBCRAFT_CLUSTER_KEY` in the environment of each `--service` process. It must be the same in all of them, with at least 32 random bytes in
base64:

```sh
openssl rand -base64 32
```

`serve` reads the key only from the environment, and never prints or logs it. If there is no key, or it is too short, `serve` does not start.

### The format of a message between machines

You need this part only to connect a different system. Any system that uses [CloudEvents](https://cloudevents.io) and has the key can send to a service.

`serve` sends each message with POST to `<peer>/_webcraft/events`. The body is a CloudEvent in structured mode (`application/cloudevents+json`):

| Field | Value |
|---|---|
| `specversion` | 1.0 |
| `type` | `webcraft.message.<name>` |
| `source` | `/services/<sender>` |
| `id` | the id from the outbox |
| `data` | the fields |

It has two headers: `X-WebCraft-Timestamp` (unix seconds), and `X-WebCraft-Signature` (`v1=`, and then the hex of HMAC-SHA256 over
`timestamp + "." + body`).

The receiver makes these checks, in this order:

1. The size of the body, 132 KiB at most (413), and its content type (415).
2. The timestamp, which must be within 300 s of its own clock (401).
3. The signature, in constant time (401). A bad signature and a bad timestamp get the same answer. Each one counts against the address of the sender in the
   rate limit. A good event does not count.
4. The JSON: a CloudEvent 1.0 with a `type` that starts with `webcraft.message.` (400 for a bad event or bad data). The service must take this message (404 if
   it does not).

Then it runs the flow, exactly as in one process. The answer of the receiver tells the sender what to do:

| Answer | What the sender does |
|---|---|
| 2xx (202 when the flow ran) | The message is delivered |
| 409 with `{"seen": true}` | The message is delivered, because the receiver ran it before |
| 408, other 409, 429, 3xx, 5xx (503 when the receiver is busy), or no answer | It tries again, with the times above. It does not follow a redirect |
| All other 4xx | The message is dead immediately |

For each service, the status also has `peers` and `refused`. `peers` shows the last delivery to each peer, the number of tries that failed, and the last
reason. `refused` shows the refused events, by type. The log has one line when a peer starts to fail, and one when it answers again. No log, status or
answer has the key, a signature, a body or the data of a message.

Mutual TLS is not possible yet.

## Inside a private network

Services in containers use plain http, with the names of the containers: `--peer mail=http://mail:8080`. The rule above refuses such an address. To allow it, add
`--private-network` to `--service`. Then `http://` is also possible to:

- a host with one name and no dot, such as the name of a container or of a Compose service
- a private address: `10/8`, `172.16/12`, `192.168/16`, `fc00::/7` or loopback.

`serve` still refuses `http://` to a public name, a name with a dot, and all other addresses. `https://` peers are possible with or without this option. Each message still has a
signature and a timestamp.

**This is less safe.** Without TLS, each person who can read that network can read the messages. Use the option only if you keep the network private. One line in
the log says this at each start. `serve` refuses the option for a site with the onion profile.

## Containers

If a site has services, its export has a `deploy/` folder:

- a `Containerfile`
- a `compose.yaml`, with one container for each service. Each has its own volume, `--peer` and `--private-network`. Only the front service has an open port, on
  `127.0.0.1:8080`
- an `.env.example`, with all variables empty
- a `README.md` that says what to do. It also says what is not there: TLS, and files for an orchestrator.

A site with the onion profile gets no such folder, and the export says why.
