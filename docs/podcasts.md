# Podcasts: a show on your own site (design, 2026-12-30)

**Nova, 2026-12-30:** *"And support podcast publishing thru n3xu5 and in webcraft"*.

**Status:** design. Nothing new is built. The base is built: `serve` writes a podcast feed since 2026-12-24 (#203h, `design.md` §37.5). This page is a file of its own,
because other work changes `design.md` and `editor.md` now. The brief gets the number WC-49.

**The aim:** a person makes a show with WebCraft and publishes it on any host, with no n3xu5 account and no podcast company. n3xu5 has its own design for members who want us to host
(`docs/design/PODCAST-PUBLISHING.md` in the n3xu5-rs repository). That part waits for a lawyer. This part does not, because the person hosts the site.

## 1. What we have, and what is missing

| | Now | Missing |
|---|---|---|
| Feed from data | A data page can name an `audio` and a `transcript` field. `serve` then answers `/<slug>.rss` | A control in the editor. Today only the file and the commands can set it |
| Feed of a static site | nothing. `design.md` §37.6 left it open, because a page has no date | **The largest gap.** Most people publish a folder, not a server |
| What directories want | title, link, language, date, `guid`, `enclosure`, transcript | cover, category, `itunes:explicit`, author, `podcast:guid`, duration. The description is the title again |
| `guid` | the full address of the row | **It changes when the site moves to a new address.** Then each app shows each episode as new |
| Player | the `audio` element: `<audio controls>`, no script, with a transcript link (`design.md` §35) | nothing |
| Parts | `audio`, `audio-playlist` | a show header, an episode, an episode list, links for apps |

## 2. The idea: the page is the feed

A person writes a page with episodes. Each episode on the page has a heading, a player, notes and a transcript. The feed says the same things again. So the feed must come from the page, and
nobody must type a thing two times.

- **A page can be a show.** The page gets `show`: description, author, cover, category, explicit or not, the site's link, and a `guid`.
- **An `article` on that page can be an episode.** The article gets `episode`: date, `guid`, number, season, explicit or not, and a chapters file.
- **The rest comes from the article itself:** the title is its first heading. The sound and the transcript are its `audio` element. The notes are its other text.
- **An episode with its own page** is an `article` with a link in its heading. The link goes in the feed.

Export then writes `/<slug>.rss` beside the page, for **every** target, and the head of the page links to it. No server is necessary.

**The two ways use one writer.** `webcraft_export::podcast` makes the XML for the static page and for `serve`. A data page takes the show's facts from the same `show`, and gets two more
optional fields for its rows: the `guid` and "explicit". So a site can start as a folder and change to `serve` later, with the same `guid`s.

## 3. Rules

The feed obeys the table F-1 to F-14 in n3xu5's `PODCAST-PUBLISHING.md` §6. The two projects use **the same test files**, from `spec/podcast/` in n3xu5-rs. We keep a copy in `crates/export/tests/podcast/`, with a list of
SHA-256 numbers. A test fails if a file and its number are different. The files are CC0.

What is special for WebCraft:

- **The address.** A feed has full addresses. Without a public address of the site, there is no feed, and the problem list says why (as for Atom and the sitemap).
- **`guid`.** The editor makes a random `guid` when an article becomes an episode, and keeps it in the file. A copy of an episode gets a new one. For a data page that has no `guid` field, the address stays the `guid`, so
  a feed that people already use does not change.
- **`podcast:guid`** is made one time, from the feed address at the site's own public address, and kept in the site file. The command that makes a page a show writes it, because an export does not change the file. If the site has no public address yet, the problem list asks for it first.
- **Podcasts that exist today** (#203h) have no cover, category or explicit mark. A data page with no `show` keeps the feed that it has now, letter for letter, and the problem list says what directories miss.
- **Size, type and length** of the sound come from the file at export. The size must be correct in bytes.
- **Planned episodes.** A folder has no clock. An episode with a date in the future is not in the export: not in the feed, not on the page, and its sound file does not go out. The export says which one it left out, and that a new export is necessary after that date.
  With `serve`, an episode shows when its time comes. **Today `serve` shows a row with a future date at once,** in the feed, on the page and on its own page, and it sends the sound. WC-49b2 adds one rule for all four, for pages with a `show`.
- **Cover:** JPEG or PNG, square, 1400 to 3000 points. A cover that does not fit is a problem with a message, and no feed goes out.
- **"Explicit" has no value at the start.** The person must choose, because it is their statement.
- **Mirrors and the onion address.** Each version of a site (`design.md` §26) gets a feed with its own addresses and the same `guid`s. The show's link is also the address of that version, so the feed of an onion address does not name the open site.
- **Private data.** The problem list shows the text tags in the sound file (name, comment). A recorder can put a real name there. WebCraft does not change the file.

## 4. In the editor

- **Insert › Parts › Podcast show** puts a page part with a show header, one episode and links for apps. **Insert › Parts › Episode** adds one. These are ordinary elements, and a person can change each of them.
- **Properties** shows "Podcast show" for the page and "Episode" for the article. The names are words from daily life. Each field says what directories do with it.
- **The problem list** has one line for each rule that the show breaks, and a press goes to the field.
- **File › Open a podcast feed…** reads an RSS file and makes a page with its episodes. It keeps each `guid`. The sound files are not in the feed, so the page lists the addresses that the person must get. WebCraft does not download them by itself.
- All of it is a command, so agents and the command line can do it too: `webcraft-cli podcast check <site>` gives the same lines as the problem list.

The words go through the translation system. All controls work by keyboard and with a screen reader, and at the size of a phone (WC-18b).

## 5. The parts for a page

Four entries for the catalogue, each with a rating (`design.md` §15):

| Entry | What it is |
|---|---|
| `podcast-show` | a header: cover with alternative text, name, author, description |
| `podcast-episode` | an `article`: heading, date in a `time` element, the `audio` player, notes, a link to the transcript |
| `podcast-episodes` | a list of episodes, the newest first |
| `podcast-follow` | the feed address as text to copy, and a plain link for each app that the person adds. There is no logo of a company |

**Without a script:** the browser's own player plays, and a chapter is a link to a time in the sound file (`#t=90`), which browsers can open. The parts have no button that needs a script. So they work under the strict rules of `serve` and on an onion address.

## 6. Where the sound is

| Host | Works? |
|---|---|
| Own server with `serve` | Yes. It sends sound from the disk, and it answers `HEAD` and `Range` (`crates/serve/src/ranges.rs`). Apple wants both |
| A folder on a normal web host | Yes, if the host answers `HEAD` and `Range`. Most do. `webcraft-cli check <address>` gets a line that tests both for each episode |
| Cloudflare provider | Only short episodes. One file is 25 MiB at most (`MAX_FILE_BYTES`), which is 27 minutes at 128 kbit/s. The editor says so before a publish |
| n3xu5 member sites | One file is 25 MiB at most today. This is hosting by n3xu5, so larger sound waits for the lawyer's answer, as in n3xu5's own design. n3xu5 also refuses the file types `rss`, `vtt` and `m4a` today, and its part U-0 adds them |
| Sound at a different address | Not in the first version. The `audio` element permits only files of the site (`design.md` §35), so that a page brings in no other company |

**Moving a show here:** the page explains the redirect at the old host (301) and writes `itunes:new-feed-url` when the person gives the old feed address. **Moving away:** the person gives the new feed address. `serve` then answers 301. A folder cannot do this,
so the feed stays and has the new address in `itunes:new-feed-url`. The guide says to ask the host for a real redirect.

**Submitting to directories** needs an account and terms there. The person does it. WebCraft contacts nobody (`design.md` §37.6).

## 7. The parts of the work

Each is one pull request.

| | Work | Done when |
|---|---|---|
| **WC-49a1** | The model: `show` and `episode`, with their commands and schemas | An old site opens and saves without a change |
| **WC-49a2** | The writer with all rules, and the shared test files | Each test file with one fault gives its message. A data podcast of today gives the same feed as before |
| **WC-49a3** | The reader of sound files: the length in time and the text tags of MP3 and M4A | Broken files give a message. Shared rule 9 wants such a reader in craft-libs, so we examine what is there first. An addition there is a public request, with Nova's yes |
| **WC-49b1** | The static feed in each export target, and planned episodes in a folder | A folder on a plain web server has a feed that an open checker accepts. A golden file in `crates/export/tests/golden/` |
| **WC-49b2** | `serve`: the show's facts on a data page, and planned episodes | An episode before its time is a 404 at each of its addresses |
| **WC-49c** | The check of a live address (`HEAD`, `Range`, size), and the limits of hosts before a publish | A test host with no `Range` gives a clear line |
| **WC-49d** | The four catalogue entries, rated, and a sample show in `samples/podcast` | The sample has sound that is ours or public domain, with its origin written down. It gets a rating as the other samples |
| **WC-49e** | The editor: Insert, Properties, problems, open a feed | All by keyboard. After WC-18b, because it changes the same windows |

**The order in the two projects.** n3xu5 makes the test files first (its part U-0, which needs nothing else). WC-49a and WC-49b can then start at once. They do not wait for the podcast page of n3xu5 or for a lawyer. WC-49e is last.

**What we did not check:** a real directory with a WebCraft feed and how each app shows an episode of a feed whose `guid` was an address.
