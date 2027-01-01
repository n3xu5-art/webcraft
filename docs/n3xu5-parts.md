# The parts of n3xu5, in WebCraft (design, 2026-12-31)

**Nova, 2026-12-31:** *"And I guess everything n3xu5 should also be components/buildable from Webcraft"*.

**Status:** a map and a design. Nothing is built. The work is brief WC-50. It starts after the n3xu5 update of 2027-01-06, a few jobs at a time.

n3xu5 is a website with accounts: mail, files, a calendar, boards, games, podcasts and more. Its code is [n3xu5-rs](https://github.com/n3xu5-art/n3xu5-rs).
This page tells, for each part of it, how a person gets the same thing on a site of their own. We read the code of the two projects on 2026-12-31. We did not build a part to test the table.

## 1. The answer in short

1. **About half of n3xu5 is near a sample that we have.** Boards, support, news, accounts, a canary and a public ledger need no new function, or a small one.
2. **Mail, Drive, private boards and the office apps cannot be built with WebCraft.** They encrypt in the browser of the member. WebCraft has no part that does this, and §5 says why it must not have one yet.
   A site can still give a link to them, or receive sealed messages.
3. **A part speaks a standard, and never "n3xu5" only.** A calendar part reads iCalendar. So it works with n3xu5, and with each other calendar too.
4. **The browser of a visitor does not contact n3xu5.** The server of the site gets the data, or the visitor follows a link. So a part adds no other company and no other server to a page (`design.md` §15).
5. **No code moves between the two repositories.** Four other things can: a standard with its test files, a `.webcraft` file, a WebAssembly file, and a crate in craft-libs (§6).
6. **The first trial is the calendar** (§8).

## 2. Five ways to offer a part

| Way | What a person gets | Where it is | Use it when |
|---|---|---|---|
| **Sample** | A complete site, with its pages, data and flows. The person changes it and runs it with `serve` | `samples/` | The part is a small service of its own: a forum, a help desk |
| **Page part** | One item from Insert, with a rating. The designer puts it on a page | `catalogue/` | The part is one piece of a page: a canary, an episode |
| **Bridge** | A page part or a list, and a standard that fills it. A command of the operator gets the data, as `gather` does for a search | `catalogue/`, and `webcraft-cli` | The data is on n3xu5 or a different server, and is public |
| **Node** | A step in a flow, as a WebAssembly file in the sandbox of `design.md` §23 | `components/` in the folder of the site | The part is a calculation: the rules of a game, the count of a vote |
| **Link** | A usual link or a card. The work is done on n3xu5 | nothing new | The part holds keys, or is a large app |

**A sample comes first, if one can do the work.** It shows all pages of the part, and a person can read how it works. When two samples need the same piece, that piece becomes a page part.

**The names are words from daily life.** A part is "Calendar", not "n3xu5 calendar". Its text can say that it also reads the calendar of an n3xu5 project, because that is a fact about a format.

## 3. Each part of n3xu5

"Today" means: with `webcraft-cli serve`, and with no change to WebCraft.

- **Yes:** the functions are there.
- **Partly:** the near sample does the main work, and the table says what it still needs.
- **No:** WebCraft does not have the main function.

### Public pages

| Part of n3xu5 | Today | Near it | Missing | Offer it as |
|---|---|---|---|---|
| News and its feed (`/news`) | Yes | `blog` | Nothing | Sample (it is there) |
| Courses (`/learn`) | Partly | `zine`, `blog` | A question with an answer that the page checks. Today: a question that opens, or a code island | Sample `course`, and a page part "Check yourself" that needs no script |
| Terms, privacy, credits | Yes | each sample with text pages | Nothing. The words must be those of the person who runs the site | Pages in the sample `co-op` |
| Public ledger (`/finances`) | Partly | `crm` (sums, lists by month) | The balance of a coin address, which comes from a different server | Sample `co-op`. The balance is a number that a person types, until a node can get it |
| Canary (`/canary`) | Partly | page part `canary`, `tipline` | The archive of older canaries, and what changed in the words | Page part (it is there). The archive is an addition to it |
| The page about Sneakernet | Yes | pages with text | Nothing | Link |

### Community

| Part of n3xu5 | Today | Near it | Missing | Offer it as |
|---|---|---|---|---|
| Forum, and the old board (`/board`) | Partly | `forum` | An answer to an answer, and pictures in the sample | Sample (it is there) |
| Private boards (`/boards`) | No | `club` has pages for members only, but the server can read them | Encryption in the browser, with a key for the group | Link. A sample with "members only" must say that the operator can read it |
| Calendar (`/cal`) | Partly | `venue`, page part `events-calendar` | iCalendar, in and out. Events that repeat. An answer "I come" is possible with a flow | **Bridge, and the first trial** (§8). Sample `venue` gets "I come" |
| Sealed calendar (`/cal/sealed`) | No | nothing | Encryption in the browser | Link |
| Projects (`/project`) | Partly | `helpdesk`, `crm` | A person on the site cannot give a role to a different person. Only the command line can | Sample `co-op`, after gap G-3 |
| Games (`/games`) | No | nothing | Nodes do not run yet (G-5) | Node for the rules, and a sample `games` with the pages |
| Votes (a design in n3xu5, not built) | Partly | `forum` counts one vote for each person | The count for ranked choices | Node for the count, and a sample `vote`. Not for a secret ballot |
| Chat (`/chat`) | Yes | `links` | Nothing. n3xu5 itself has only addresses of Matrix and IRC rooms | Page part "Where we talk": the room, the network and its address |
| Watch, from a Jellyfin server of a member (`/watch`) | No | page part `video-file` shows the files of the site | The proxy, the accounts of Jellyfin, profiles for children | Link |
| Find and follow podcasts (`/podcasts`) | No | `finder` has the same idea | A reader for podcast feeds, and sealed lists for each person | Link |
| Publish a podcast | Partly | `serve` writes the feed | [`podcasts.md`](podcasts.md) has the list (WC-49) | Page parts and a sample, as WC-49 says |

### Help and safety

| Part of n3xu5 | Today | Near it | Missing | Offer it as |
|---|---|---|---|---|
| Support tickets (`/support`) | Partly | `helpdesk`, `tipline` | A private link for a person with no account (G-2), and a letter when there is an answer (G-1) | Sample `helpdesk`, with a page for guests |
| Report a page (`/report`) | Partly | `forum`, `market` | A form that also hides the page immediately, for the kinds of report that need this | A group of pages in the samples. Its text says that the law can ask for more, and that a form is not legal advice |
| Notices to members | Partly | a list for one person (`design.md` §24.3) | A letter to one person (G-1) | Page part "News for you", after G-1 |

### The account

| Part of n3xu5 | Today | Near it | Missing | Offer it as |
|---|---|---|---|---|
| Sign in with n3xu5 | Yes | the page part `sign-in`, with OpenID Connect | The operator of n3xu5 must register each site by hand | Page part (it is there). n3xu5 is one provider of many, and the site keeps a second way in |
| Accounts of the site itself, recovery code, sessions | Yes | page parts `sign-up`, `recover`, `password`, `recovery-code`, `sessions` | A passkey, a one-time code | Page parts (WC-36) |
| Invitations | Partly | codes from the command line | A page that makes a code (G-3) | Page part, drawn by `serve` |
| Settings, such as time zone and look | Partly | `mode-switch` | A time zone for each person | Nothing now |
| Take your data with you (`/account/export`) | No | `rows export`, for the operator only | A file with all rows of one person (G-4) | Page part "Get my data", drawn by `serve` |
| The share sheet (`/share`) | No | `shownTo` and roles | A link that opens one row for a person with no account (G-2) | Nothing now. G-2 gives the useful piece |
| Pages and sites of members (`/sites`) | Yes | View › Publish | Nothing. WebCraft is the tool that makes them | Publishing to n3xu5 (it is there) |

### Mail, files and large apps

| Part of n3xu5 | Today | Near it | Missing | Offer it as |
|---|---|---|---|---|
| Mail (`/mail`) | No | nothing | All of it | Never as a mail app. **Bridge:** a sealed form that arrives in the inbox of a member (§5) |
| Drive and shared folders (`/drive`) | No | pictures in forms (`design.md` §47) | A field for a file of any type, and encryption in the browser | Link to a shared file. A list of downloads is a usual page with links |
| Documents, sheets, slides, photos (`/apps`) | No | nothing | They are apps of ArtCraft, and not parts of a site | Link |
| The desktop app and its downloads | Yes | pages with links | Nothing | Nothing now |
| The connector for Claude (`/mcp`), and JMAP | No | flows that answer with JSON, and `openapi.json` | MCP for a running site | A design of its own, later |

### For the operator

| Part of n3xu5 | Today | Near it | Missing | Offer it as |
|---|---|---|---|---|
| Members, invitations, log (`/admin`) | Partly | `webcraft-cli people`, the desks in `forum` and `helpdesk` | A page for it (G-3) | Parts that `serve` draws. Never a copy of the admin pages of n3xu5 |
| The spare key, the inbox of the reserved names, holds for child-abuse reports | No | nothing | | **Not offered** (§5) |

## 4. What a site on n3xu5 can use

A site that a member publishes to n3xu5 is a folder of files. n3xu5 does not run `serve` for a member. So these parts work there: pages, page parts with no data, a podcast of WC-49 when its limits permit it, and links.
Samples with data need a computer that runs `serve`.

**Recommendation: n3xu5 does not run the flows of members now.** It is a large step: programs of strangers, their data and their visitors on our one server. The swarm node is the better place to think about it later. Until then, each sample says
on its first page which of the two it needs.

## 5. What we do not offer as a part, and what we offer

**The rule:** a designer, an agent, or a file from a stranger must never get between a person and their key or password. A design is a file that people send to each other.

| Not a part | Why | In its place |
|---|---|---|
| A form for the **n3xu5 password**, or for a one-time code of n3xu5 | Each site could then collect passwords. n3xu5 permits this only on `sso.n3xu5.art` | A link to sign in with OpenID Connect. The page part `sign-in` has it |
| A part that **opens the keys of a member**: mail, Drive, private boards, the sealed calendar | The code of the site could read the passphrase and all that the key opens | A link. The person opens it on n3xu5 or in the desktop app |
| **Encryption in the browser** as a page part, for now | The server sends the code each time. So the server that the person does not trust can change it. On an onion site there is no script | Seal on the server with `Seal` (`design.md` §27), and say what it does not protect. The desktop apps are the better place |
| The **secret key** of a canary, a tip line or a wallet | It must not be on a server | WebCraft Offline (§28) |
| A **spare key**, an inbox of reserved names, the tools of an admin of n3xu5 | They belong to one server and to the people who look after it | Nothing |
| A ready answer to **child-abuse reports** | The law gives duties to the operator, and they are different in each country. A wrong tool can destroy evidence, or show it to a person | Text that says: get advice before you open a site to strangers |
| A **secret ballot** | The operator of the server can see who voted how | The sample `vote` says that the handles are visible |
| **Payments** with money of a state | Nova's rule in the [roadmap](../ROADMAP.md) | A link to the page of a company. Escrow stays on test coins |

**The bridge for mail.** n3xu5 has a design for it: `docs/design/IDENTITY-SERVICES.md`, §4 and §5. A member can publish their public key. `serve` seals a form to that key, and sends the sealed message to the address of the member. So the site
keeps nothing to steal. Nova must first answer the questions in §8 of that document. WebCraft then needs the letter of gap G-1.

## 6. What goes from one project to the other

The rule stays: **no code moves from one repository to the other.** It fits this goal for these reasons:

- WebCraft wants to be a Craft app. Craft apps take shared code only from craft-libs (shared rules 9 and 10).
- WebCraft is a clean-room project. Code with a clear history is easier to defend.
- A part that needs the code of n3xu5 would not work with a different server.

One reason is old. Since 2026-12-14, the two projects have the same license for code (MIT OR Apache-2.0). So the license does not forbid it now.

What the rule did not say is how the two share their work. These four ways are open:

| Way | Example | Rule |
|---|---|---|
| **A standard and its test files** | iCalendar, Atom, OpenID Connect, the podcast files of `spec/podcast/` | The files are CC0. Each project has a copy, with a list of SHA-256 numbers, as `podcasts.md` §3 says |
| **A `.webcraft` file** | A sample that looks like a part of n3xu5 | It is a design, and not code. It uses only what each site can use (`design.md` §39.3) |
| **A WebAssembly file** | The rules of checkers, from the crate `n3xu5-board` | n3xu5 builds it for `wit/webcraft-node.wit`, and gives it out as a file. A site pins its SHA-256. WebCraft does not build it, and does not depend on its crate |
| **A crate in craft-libs** | `craft-ical` | The normal way for each parser. An addition there is a public request, with Nova's yes |

## 7. The gaps in WebCraft, in order

The order is by the number of parts that wait for a gap, and then by risk.

| | Gap | Who waits for it | Size |
|---|---|---|---|
| **G-0** | iCalendar, in and out | calendar | small. §8 |
| **G-1** | A letter to one person, not only to the owner. `serve` writes a file for a mail program, as `Notify` does. The address comes from the account or from a field. There is a limit for each address, and a way to stop the letters | support, notices, the sealed form, "I come" | middle. It can send spam, so a second reader examines it |
| **G-2** | A private link to one row: a long random value in the address, kept only as a hash, with an end date | support for guests, sharing | middle. It changes who can see a row, so a second reader examines it |
| **G-3** | Give a role, make an invitation code, and stop an account, on a page. `serve` draws the part. Only a role that the designer names can use it, and nobody can give a role that they do not have | projects, invitations, each sample with a desk | middle. It is sign-in, so the strongest model writes it |
| **G-4** | All rows of one person as a file, for that person | each sample with accounts | small, after G-3 |
| **G-5** | Nodes run: WC-27b, with no grants | games, votes | large. It brings `wasmtime`, and the strongest model reads each line |
| **G-6** | Nodes with grants: WC-27c | the balance of a coin address | large. Later |

G-5 is not first, although it is the largest gap. Only two parts of n3xu5 need it, and it adds the most code.

## 8. The first trial: a calendar from n3xu5 on a site from WebCraft

**What a person sees:** a group has a project on n3xu5 and a site of its own. They put an event in the public calendar of the project. The next hour, it is on the site, on the correct day and at the correct time.

**Why this one:** n3xu5 already gives each project a public address, `/cal/<project>.ics`. The page part `events-calendar` and the sample `venue` are there. craft-libs has a tested reader, `craft-ical`. There are no accounts, no keys and no new
server. But it uses each layer: a standard, a command, a collection, a page part and a sample.

**We found a fault in n3xu5 first.** Its `.ics` files write the time of an event in UTC, but do not say that it is UTC (`ics_parts` in `crates/web/src/apps/calendar.rs`). So a calendar program shows a different hour to each person who is not in
that time zone. An event that repeats is in the file one time only. This is also wrong for the phones of members today, so the repair comes first.

| | Work | Where | Done when |
|---|---|---|---|
| **WC-50a** | The `.ics` files say `Z` for an event that occurs one time. An event that repeats has an `RRULE`, and the time zone of the person who made it (`TZID` and `VTIMEZONE`). So it keeps its hour in summer and in winter. Some repeats do not fit an `RRULE`: day 31 of each month, and the two moon rules. For these, the file lists the days of one year | n3xu5-rs | A test reads the file again in a zone that is not UTC, before and after the change to summer time. The hour is correct. Nova decides when it is live |
| **WC-50b** | `webcraft-cli calendar <site> <collection> --data DIR --from <address or file>`. It makes one row for each event, finds an old row by its `UID`, changes it, and removes a row that is gone. It writes the days of a repeat for the next 12 months | `crates/check` reads the address, with the same guards as `gather`. `crates/serve` writes the rows | Two runs give the same rows. A bad or very large file changes nothing and gives a message. A file with no events removes nothing without `--empty-is-right` |
| **WC-50c** | The sample `venue` gets a collection "Events from other calendars", and the page shows the two | `samples/venue` | A test server of n3xu5 and the sample run together one time, by hand. An event goes all the way |
| **WC-50d** | `/<slug>.ics` for a calendar page, as `design.md` §36.4 decided | `crates/serve` | A phone or a desktop calendar follows the address and shows the correct hour |

**What the trial must tell us:** is a command with a timer simple enough for a person who is not a programmer? If not, a schedule in `serve` must get one named address. `design.md` §39.10 says that this needs the grants of §23, and we decide it then.

## 9. The order of the work

Each line is one to three pull requests. One line at a time.

1. **WC-50a to WC-50d:** the trial, after 2027-01-06.
2. **WC-50e:** the sample `co-op`: news, a public ledger, terms, privacy, canary and "Where we talk". It needs no new function.
3. **WC-49:** podcasts, as its own design says.
4. **WC-50f:** G-1, then G-2, then the page for guests in `helpdesk`.
5. **WC-50g:** G-3 and G-4, then projects in the sample `co-op`.
6. **WC-27b and WC-50h:** nodes run. Then checkers as the first node, and the sample `games`.
7. **WC-50i:** the count of ranked choices, when n3xu5 built its votes. The two use the same test files.
8. **WC-50j:** the sample `course`, with "Check yourself".
9. **The sealed form into an inbox:** after Nova's answers in `IDENTITY-SERVICES.md` §8.

**A new part of n3xu5 gets a line in §3.** The person who builds it writes here how a site can have the same thing. So the map stays true.

## 10. For Nova

**Do we also make the pages of n3xu5 itself with WebCraft?** The sentence can mean that too. WebCraft can write `askama` templates, and n3xu5 uses these.

**Recommendation: yes, but later, and only the public pages.** Start with the news page, after the sample `co-op` is there. It is the best test of our own tool. The pages with mail, files, keys and sign-in stay as code that a person writes and
a second one reads.

## What we did not check

- We did not build a sample for a line with "Yes" or "Partly". The functions are in the guide and in the samples.
- We did not open n3xu5 in a browser for this page. The list of its parts comes from its home page for members (`hub.rs`) and from `docs/ROUTES-RS.md`.
- We did not try the `.ics` address of n3xu5 in a real calendar program. The fault is in the code, and n3xu5's `docs/design/TIME.md` also names it.
