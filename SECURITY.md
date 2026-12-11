# Security

WebCraft runs servers (`webcraft-cli serve`), signs people in, keeps their accounts, and serves sites over Tor. If you find a way to
break any of that, please tell us privately first, so it can be fixed before anyone else can use it.

## How to report

Use GitHub's **private vulnerability reporting**: [Report a vulnerability](https://github.com/n3xu5-art/webcraft/security/advisories/new).
Only the maintainers see the report. Please don't open a public issue or pull request for it.

Say what you found, how to reproduce it, and what it lets someone do. A small site file or a command line that shows it is the most
useful thing you can send. You'll hear back within a week, and we'll agree on when it's made public, usually once a fix is released.

## What's in scope

- **`webcraft-cli serve`:**
  - reading requests;
  - the flows it runs;
  - the database;
  - the status listener.
- **Sign-in and accounts:**
  - OpenID Connect;
  - sessions and cookies;
  - local accounts, recovery codes and sign-up codes;
  - roles and who may see a page.
- **The onion profile:** Tor's PROXY line, limits per circuit, the headers, and keeping no address.
- **Sealing:** anything that lets what a visitor sent be read without one of the operator's keys once a flow has sealed it, or that seals it to
  a key that isn't the operator's.
- **Messages between services:** signing, replay, and the outbox and inbox.
- **What the export writes** (HTML, CSS, projects for frameworks, containers), when it lets a site file put script or another origin
  where the site's profile or ratings say there is none.
- **Components (WebAssembly nodes):** anything that lets one reach past its grants, once they run (§23).
- **The editor**, when opening a site file or a project lets the file do something beyond being edited.

## What isn't

- Problems in a site someone made with WebCraft that come from what they chose to put in it (a page they made public, a link they
  added), unless WebCraft's checks say it can't happen.
- The alpha's known gaps, which are listed in [`docs/alpha.md`](docs/alpha.md) and
  [`docs/dogfood/quiet-ledger.md`](docs/dogfood/quiet-ledger.md). What a form sends is stored as plain text unless
  its flow seals it, for example, and a server that is controlled by someone else can read what arrives while it is
  ([`docs/design.md`](docs/design.md) §27.2).
- Denial of service by sheer volume, beyond what the limits in [`docs/guide/serving.md`](docs/guide/serving.md) promise.

Thank you for looking.
