# Changes

Each release says what changed for people who use WebCraft, in plain words. Versions follow [SemVer](https://semver.org). Until 1.0,
a minor version can change the site file or the command line, and when it does, the entry says how.

## Unreleased

**WebCraft on a phone.** When the window is as small as a phone, WebCraft shows one area at a time and gives it the full window. A bar at the bottom opens the others: Pages, Layers, Canvas, Properties, and each area
that you turn on in View. Buttons, fields and rows are large enough for a finger. On the canvas, tap to select, tap two times to edit a text, and drag to scroll. To move the selected element, press it for about one
second and then drag. While you edit a text, **Done** and **Cancel** are above the page, and the line stays in view when the keyboard of the phone opens. Dialogs fill the window, and their buttons stay in view. **Undo** and **Redo** are one tap away. The note above the browser version has a button that closes it. **Zoom** the page with two fingers, or with **Zoom in**, **Zoom out** and **Fit** above it. Two fingers also move the zoomed page. The handles of the selected element accept a finger that is near them. This is for the browser version. Nothing changes in a window of 720 by 480 or larger, except that
a finger on a touch screen now scrolls the page there too, and two fingers zoom it. If you turn
the wheel of a mouse while you drag, the start of the drag now moves with the page.

**The browser version says what it can't do.** The note above the editor lists it: open folders, add picture files, publish, run agents, and work with a screen reader. The page keeps no copy of your site. If you
close it with unsaved changes, the browser asks first. A phone may not ask, so save the file before you leave.

**Sign-in and sign-up on your own pages.** Insert has two new widgets, **Sign in** and **Make an account**. The server draws them on your page, with no script. **Make an account** shows the recovery code one time. If a person makes a
mistake, the form comes back with all the problems and with the text that the person typed. A password never comes back. Properties shows what each part protects and what it does not protect. A person who
controls the server can read a password when a person types it. You need this version or a later version to open a site that has one of these widgets.

**More for a person with an account.** Three more widgets: **Get an account back**, **Change a password** and **A new recovery code**. A person who lost the recovery code, or showed it to another person, can now make a new
one. The form asks for the password, and the old code stops immediately. A site that uses none of these widgets has the same functions on plain pages.

**Where you are signed in.** A new widget lists each place where a person is signed in, with the days, and a button to sign out there or everywhere but here. The site keeps no device, browser or network address, so
the list does not show them.

**A form can say who can read it.** Two new widgets, **This form is sealed** and **This form is sealed, with its keys**, tell your visitors what the lock on a form protects and what it does not protect. They say how many
keys open what a person sends, and until when. If no key can be used, they say that the form is closed. WebCraft does not publish a page that has one of them if a form of the page sends something that is not sealed.
The tipline sample uses the first one.

**The canary, on your own page.** A new widget, **The operator's signed statement**, tells your visitors when you signed your canary and how many days ago. It warns them if the statement is too old, if its signature is
not correct, or if it is gone. It says how to check the file without the site. The status report now also refuses a canary with a date in the future, and one whose signature has ended.

**Safer accounts on a site.** Many password guesses sent at the same time now count as many guesses, so the wait after five wrong guesses cannot be avoided. That wait no longer stops a recovery code. One recovery code
cannot work two times when two requests arrive together. On a site that needs a code to make an account, the form no longer tells a person without a code which names exist. If a person presses the button two
times, the page still shows a recovery code that works.

**Visitors can format what they write.** A Markdown element can show a text of your site's data in place of its own: choose it under Shows, in Properties. People write headings, lists, links, quotes and tables with
the marks they know from elsewhere, with no script. What a stranger writes stays in its place: their headings go under the page's, a link leads only to a web address or your own site, and one to
another site says which. The blog sample uses it for its posts. A site with one needs this version or a later one to open.

**Visitors can send in pictures.** A form can have a Picture field, and a collection a Picture to keep it in. An image on a page shows it: choose it under Shows, in Properties. It works with no script, from a phone's
camera too. What is kept is a new picture made from the pixels alone, so where and when a photo was taken, and anything hidden in the file, is gone. Only those who may see a row can see its picture, and
it is wiped with its row. `limits.toml` has the limits, all yours to change. The marketplace sample uses it for photos of what is for sale. A site with one needs this version or a later one to open.

**Sealed photos.** WebCraft can now seal the pictures that a form sends. The server locks each picture to your keys before it saves the picture. The operator of the server, or a person who copies its disk, cannot
open it. **Seal what this form sends** now includes pictures. People who have a key save the locked file from the page and open it with GnuPG. A person who controls the server when a photo arrives can still see
that photo. The operator can see that a photo arrived. The tipline sample accepts a photo with a tip. You need this version or a later version to open a site that has a sealed picture.

**WebCraft in your language.** Preferences has **Try a translation file…**: it shows the whole window in a translation you are working on, names each
row that can't show by its line, and reads the file again when you have changed it. Nothing is saved. A finished translation goes in the
repository's `locales` folder, and the next nightly offers it in the Language menu. `webcraft-cli strings` now lists the texts in the order they
stand in WebCraft, with the file dialogs' too, and gives a word with two meanings a row for each. No language is in yet: see the guide, "Translating
WebCraft".

**Whoever runs the marketplace can't read what an order's wallet holds.** `webcraft-cli escrow` now seals the one message that gives it away, to the other two of the order. A marketplace that puts a key of
its own in between is found out before anyone pays, by the signature that the buyer checks. If one of you types by hand, start with `--by-hand`. The sample also says before a payment that a
seller is paid when the buyer says nothing for 21 days, and reminds the buyer after 7 days and after 14.

**Your side of an escrow, on your own machine.** `webcraft-cli escrow` does what the marketplace sample had people type into Monero's command-line wallet: it makes an order's wallet with
the other two, says what came in, and shows what a payment does before it signs. It signs only if everything goes to the address you give. It never speaks to the marketplace, so a site
that lies can't ask it for anything. It needs Monero's own programs, and it is for test coins only. See the guide, "Escrow with test coins".

**How text looks, in Properties.** A Text style group sets the weight, line height, letter spacing, capitals and the site's fonts, which only the site file could
do before, and which side the lines stand against: the start, the middle or the end. The canvas shows them, and headings are bold on it. A site that uses
the side needs this version or a later one to open.

**Start from a sample.** File, New from a Sample… has every sample to change and make yours, from a page of links to a marketplace and a CRM. Each opens as
a new site, and what belongs beside it, such as its pictures, is put there when you save.

**Pages that show your data, made in the window.** Until now only the site file and agents could make a page that lists what people sent. Insert… now
has the rows of a collection, a value of one row, a count, and a month. Properties chooses which rows, their order and where each one's link goes, all from
lists. The canvas shows such a page with example rows, so you see how it will look. Nothing is shown to visitors until you say who may see it, on the
collection in the Backend area. Rows for only the people they name, and a part of a page that stands only when a value is so, are choices there too.

**Lists of choices say what they are for.** In Properties and the Backend area, each drop-down has its label above it again. Only screen readers had
been told.

**A truer canvas.** Every button has its face and its room, not only those that send a form, and one with colours of your own is drawn in them. The words
in a field and a list of choices stand where a browser puts them. A value of your site's data stands on the line of the words beside it.

**Roles that one person can't have together.** A site can say that nobody is, say, `mediator` while they are `keeper`: `"rolesApart": [{"role": "mediator", "notWith": ["keeper"]}]`. It holds however they came by
the roles, `serve --owner` included. The marketplace uses it, so whoever runs one can't decide who gets the money in it. They could still make a second account, and the page says so
where it shows the buyer who the mediator is.

**Escrow to try, with test coins.** In `samples/market` a buyer, a seller and a mediator make a wallet together for each order, with Monero's own wallet program on their own
machines. Any two of them can pay out of it and nobody alone, whoever runs the site included. The site passes their messages, keeps the clocks and holds no key. It is for test coins that
are worth nothing: it refuses the address of a real wallet, and says above every payment how money can get stuck. Don't use it for a real shop.

**A field can say what its text must look like.** What it begins with, which characters it may hold, how short it may be and what must not be in it. Whoever pastes a wrong key is told what is
wrong with it. For now it is set in the file or by an agent, and not yet in the editor.

**Forms are rated.** A site with a form was said to fail a security check. It hadn't failed: the check never tried what a reader types, so it couldn't say. Now it sends
hostile text in every field and reads the page that shows it back. The contact form and every kind of field rate `AS54`, so a site with a form can too.

**Who gets to see your visitors' data.** Beside its rating, each widget and element now says it in words, from "nobody gets any" to "others can learn who they are", and
so does the whole site, with the part it is down to. It comes from what the rating run saw in a real browser and from the site's own file: pictures from other addresses,
signing in through someone else, and what a component may send. It is in Insert, Properties, Problems and `webcraft-cli rating`.

**A marketplace to start from.** `samples/market` has shops, orders that go from asked for to arrived, disputes that a mediator settles, reviews that only a finished
order can give, reports, and a public log of what its keepers did. It takes no payment yet, and says so.

**Rows that only the people they name can see.** A collection can be shown to the people that fields of each row name, such as an order's buyer and seller, and to a role.
Every page keeps to it: someone else's order is answered as if it weren't there, and a list that would show them is refused in the file. In the site file it is
`"shownTo": {"type": "named", "fields": ["buyer", "seller"], "role": "mediator"}`.

**Parts of a page that show only when they should.** A hole can have a condition: the value is this, isn't this, or is whoever is signed in. What holds it is left out
otherwise, so a seller sees "It is on its way" on an order they agreed to, and the buyer doesn't. The club's log shows its links to change an entry only to whoever wrote it.

**A VPN service's site to start from.** `samples/tunnel` has accounts with up to five devices each, hands every device an address, shows the settings to copy into
WireGuard, and has a script that gives the devices to your servers. The site carries no traffic and never asks for a private key.

**A search engine to start from.** `samples/finder` searches the sites that its keepers picked. `webcraft-cli gather` reads their pages into it: slowly, as each
site's `robots.txt` says, leaving out what asks to be left out, and removing what is gone. It keeps no searches.

**The best match first.** A list with a search and no order of its own shows the rows where the words stand out most, more so in the field that is searched. With
nothing typed it is newest first, as before.

**Links to `http://` sites from data.** A link whose address comes from a row may lead to one, as an onion site has nothing else. It was drawn without an address.

**No, in a file of rows.** `webcraft-cli rows import` takes "no" for a yes-or-no field that must be filled in. It said the field was missing.

**A forum to start from.** `samples/forum` is a forum for Tor: boards, threads and answers, no script and no email. People can take back what they
wrote, a report names no one, and what a moderator does is written where everyone can read it, with the reason.

**A flow can count what matches.** The Total node takes a value: how many answers this thread has, whether this person said so already, how many devices
they have. Name an input in its filter, `"value": "thread"`, and wire what to count into it. How many rows there are is a whole number, so it can be
stored in a field that takes only those.

**Rows of the same second keep their order.** A list ordered by a field puts two rows with the same value in the order they were stored. It was by id, which is
random, so two quick answers could change places.

**Spaces are not an answer.** A field that must be filled in is refused when only spaces were sent, and one that needn't be is empty. A list anyone can
read can link to a page that asks them to sign in first.

**One header for every page.** An element can be shared: choose it, press "Share with other pages" in Properties, and whatever is the same on the
other pages becomes one part with it. From then on a change on any page is a change on all of them, in one undo step. Insert… adds a shared part to
another page. The file holds it once, so a file with one is version 3, which a build before this one refuses. The CRM sample's menu is one.

**Fields and buttons you can read and tap.** A field, list of choices or button with no size of its own is now big enough for a finger, in the letters
of the text around it, and never wider than the screen. A phone no longer zooms in when one is tapped. Any size you give wins. A site exported or
published again gets this where its fields had no size. A Tailwind export also has the rules for videos, audio, carousels and month grids, which it
left out before.

**Menus without bullets.** A list in a Navigation has no bullets and no indent, and the link of the page you are on is bold. Any weight or padding you
give wins, and other lists are as they were.

**What is late.** A list can keep the rows whose day has passed, or comes within so many days, and the rows that aren't a value. Two new nodes
let a flow say so: Total counts rows or adds up a number, and Text puts values in words, such as "{late} answers are late". The CRM sample
shows late deals, and once a day tells its owner how many there are.

**Dates people can read.** A page that shows data writes a date as your site's language does, such as "January 8, 2027" for `2027-01-08`, and a
time by the clock of the site's time zone. Programs that read the page still find the exact date.

**A title for each row.** The title of a row's own page can have the row's values in it, such as `{title}: Second Kettle`, so browser tabs,
bookmarks and history tell one from another.

**When it was saved.** Every flow has the time it runs, as `time.now` and `time.today`, by the server's clock. The help desk sample says when a
request or a reply was written.

**The link to the page you are on** says so to a screen reader, in plain exports and in `webcraft-cli serve`. Until now, only looks could tell.

**The venue sample** lists the nights still to come. Those that have passed stay in its calendar.

**Finding things.** A page can have a search box: a form with no address, and a list that keeps the rows with every word typed in it. It needs no
script, and it looks in an index that `webcraft-cli serve` keeps, so a long list stays quick. The CRM sample finds contacts and requests with it.

**Rows to a spreadsheet and back.** `webcraft-cli rows` saves a collection as a CSV file, and brings one in: new rows, and changes to the rows it
has. A line it can't take is named with the reason, and then nothing is changed. A cell that a spreadsheet would run as a formula is saved so it can't.

**A help desk to start from.** A new sample, `samples/helpdesk`: people say what is broken, and the ones who fix things take it, give it to
each other, and mark it done.

**Emptying a field.** An Update node with an empty text for a field takes away what it holds, whatever kind it is. So a button can say that
nobody has a request any more. A build before this one refuses a site that does this to anything but text.

**Fixed:** on a phone, a name in the month calendar broke after every letter. It has the whole width of its day now. A site exported or
published before this needs doing again.

## 0.1.0-alpha.2 (2026-12-24)

**Rows that know each other.** On pages that show data, a list can link each row to its own page, and to the page of a row it refers
to. A row's page can list what refers to it, and hold a form that says which row it is about. A value can come from the row a
reference names (`contact.name`). A flow can answer with a row's own page. A build before this one refuses a site that uses these.

**Changing and removing what was saved.** Two new nodes: Update changes a row's fields, and Delete removes a row, with what refers to it if
you say so. A form on a row's page can start with what the row holds. The CRM sample uses them for contacts, deals and requests, and asks
before it removes. A file with such a form is version 3, which a build before this one refuses.

**Choosing a row, and values no two rows share.** A choice list can offer the rows of a collection by name, so a form can say which row it
is about without typing. A list's first choice may have no value, such as "Choose one". A collection's field can be unique, with a box in
the editor: a second row with the same value is refused, and the answer names the field. A site already in use takes this too, unless two
of its rows are alike, and then the server says which. The CRM sample adds a deal for a contact chosen by name, and keeps one contact for
each email. Files with either are version 3.

**Counting, adding up and saying "none".** A page can show how many rows there are, or what a number of theirs comes to. A list can keep the
rows with a value you write in it, such as every deal that is Quoted, and has words of its own for when it is empty. A line such as
"Phone:" can be left out when there is no number. The CRM sample has a board with these: a column for each stage and what it is worth.

**What is mine.** A list on a page for people who sign in can keep the rows of whoever is looking, and a list can be kept by more than one
thing: mine, and still open. In the CRM sample, My deals does this, and a deal can be taken over by someone else.

**Fixed:** renaming a page now renames it in the flows that answer with it, instead of being refused.

**The server's own pages:** signing in, making an account and being refused have margins now, and fields and buttons big enough to press on
a phone. They still take the site's own colours and letters.

**Fixed:** a number field on a page refused `6.5`, and any other number with a part after the point. The browser takes them now, as the
flow behind the form always did. A site exported or published before this needs doing again.

**Nightly builds.** Every night that something changed and every check passed, the newest code is built for every system and published
as a pre-release named "nightly" (`docs/nightly.md`). Help › About WebCraft says which version you have.

**Fixed:** `webcraft-cli serve` lost the look and the links of a page answered deeper than the front page: one row's own page, such as
an event opened from the calendar, and a form's answer when its address has a folder in it, such as `/contacts/add`. Served pages now
write the site's own addresses from the root. What `export` writes is unchanged.

- In a dark window, the menu names and the lists in Properties are drawn for a dark window. They were almost black on almost black.
- On Windows, `webcraft.exe` has WebCraft's icon and says its version in its Properties. The download's name now ends in
  `-portable.zip`, the name ArtCraft Launcher looks for.
- A long word a visitor sent, such as a web address, breaks where it has to. It made the whole page scroll sideways on a phone.

**Sample sites.** `samples/` has whole sites to open and start from: a page of links, an evening's event, a zine, a repair shop with a
contact form, a blog, a venue with a calendar, a members' club, a tipline, and a CRM.

## 0.1.0-alpha.1 (2026-12-24)

**Limits lifted.** WebCraft's only limits should be the machine's, and limits against abuse belong to whoever runs the server:

- A list of rows (a repeat) draws every row unless you set a limit.
- A page may hold any number of lists, and a carousel any number of slides.
- The canary may be called stale after any number of days.
- A month grid shows every event.
- Every limit `webcraft-cli serve` keeps against abuse is a setting, in `limits.toml` in the data folder: posts, requests,
  sign-in, pages, flows, messages and answers from outside, with today's values as the defaults and 0 for no limit.
  `--print-limits` writes the file out with each key explained. `pages.rows` limits the rows one list or calendar reads for a
  request. Alerts take `per_hour` in `alerts.toml`.
- The limits the app and `webcraft-cli` keep against hostile files and hosts are yours too, in `[limits]` of WebCraft's
  `config.toml`: the largest site file, the pictures listed, what an agent may send the window, how much of a folder or
  project is imported, what hosts may answer when you publish, how much of a live site a check reads, and how big
  readers' notes may be.
- Dialogs, reports, the handover guide and the agent tools list everything and quote text whole, instead of stopping at a count.

**Atom feeds.** A page that lists a collection's rows can offer an Atom feed at `/<slug>.atom`, set with `setPageFeed`: a title, a
date and an optional summary for each entry, newest first, each linked to its row's item page. `webcraft-cli serve` answers it, and
the page's head links to it. The page and the collection must be for anyone, and the site needs a public address.

**Podcasts.** A feed that names an audio field is a podcast, written as RSS 2.0 at `/<slug>.rss`. Each episode has one enclosure,
an audio file of the site's `media/` folder, with its real length. A transcript, when the row names one, goes in the Podcasting 2.0
`podcast:transcript` tag. `webcraft-cli serve` sends an episode's files while a row names them, and nothing else in `media/`.

**Fixed:** an optional date-and-time field could never be left empty, because its database check refused an empty value. New
databases allow it.

**A sitemap.** When the site has a public address (Host details), export writes `sitemap.xml`, listing every page anyone may see,
for every format, and `webcraft-cli serve` answers it. A mirror has its own address, and writes its own sitemap at it. Site settings
› Sitemap turns it off. The site file keeps a mirror's `address`, and `"sitemap": false` when it is off.

**OPML outlines.** Insert › Parts › Outline from OPML… adds a podcast app's subscriptions, or any outline, as a nested list of links,
and File › Export List as OPML… writes a list back as one. `webcraft-cli outline read` and `outline write` do the same from a shell.
Nothing an outline names is fetched. `[limits.import] outline_bytes` sets the largest file read (4 MiB).

The first alpha, for people happy to try something early (`docs/alpha.md` says what it still needs). What's in it:

- **The editor:**
  - pages on a canvas, with text you edit in place, elements you move, and size and spacing handles;
  - breakpoints, a light and dark theme, and fonts;
  - Markdown text: write headings, lists, links and tables in Markdown; the canvas shows the result, export makes real elements of
    them, and pasting Markdown onto the page makes one; Jekyll, Eleventy, Hugo and Zola sites' Markdown pages open as Markdown text and
    export back as Markdown;
  - audio and video of your site's own files: Insert › Media › Audio or Video file, played by the browser's own player with captions,
    descriptions and a transcript; never autoplayed, never loaded from another site. `webcraft-cli serve` sends them a part at a time,
    so a reader can skip ahead in a long video. Add a file…, Choose a poster… and Add a track from a file… copy what you choose into the
    site's `media/` folder, and an SRT captions file is turned into WebVTT on the way. Opening a folder of HTML reads its own audio
    and video players as these, without autoplay. The Audio playlist widget puts several in a numbered list, and every player now
    shrinks to fit a narrow screen. Audio, video and the playlist each rate AS54, measured in a real browser;
  - carousels: slides seen one at a time that never move by themselves, after the WAI-ARIA pattern. They scroll sideways with the
    browser's own snapping, and a small script adds Previous and Next buttons. Without script, every slide is still reached by
    scrolling and by Tab. Insert › Media › Carousel adds one with three slides to fill, and Properties gives its label, which screen
    readers say and the page doesn't show. The canvas draws its buttons and its first slide. It rates AS53-J, measured in a real
    browser;
  - a Problems panel and an accessibility rating;
  - Files, Pages and Layers areas;
  - simple mode;
  - everything works by keyboard and is published to screen readers in the desktop app.
- **Export:**
  - plain HTML and CSS;
  - projects for Eleventy, Hugo, Jekyll, Astro, askama, React, Solid, Vue, Svelte and Web Components, written into a new folder or
    into a project you already have, optionally with Tailwind;
  - opening sites and projects back in, keeping what WebCraft can't read as islands. An Astro layout that renames its title prop is
    followed, and when a layout isn't, the report says why.
- **The backend:** collections and flows, built as blocks or as nodes, and run by `webcraft-cli serve` with SQLite, with OpenAPI, JSON
  Schema and SQL migrations written beside the site. Flows run when a form is sent, a request arrives, a message comes or a schedule
  says so (every hour, day or week).
- **Events by month:** a repeat on a page that shows data can group its rows by the month of a date, each month under a heading
  such as "December 2026" in the site's language. Times fall in the month they are in in the site's own time zone, which a site can
  now name (`timeZone`, UTC unless set). A month grid shows a month of events as a table, a link to each on its day, with links to
  the months before and after that need no script. The events calendar rates AS54, measured in a real browser on a page filled as
  `serve` fills it.
- **Sign-in:**
  - n3xu5, Google or any OpenID Connect provider, or accounts kept by the site itself (a name and a password, no email, with a
    recovery code);
  - roles, and pages and flows for signed-in people or a role;
  - `webcraft-cli people` to manage them.
- **The onion profile:**
  - sites with no script and nothing from other origins;
  - `serve --onion` behind Tor, with limits per circuit and no address kept;
  - a signed canary and mirrors list;
  - one design published as an ordinary site and an onion mirror, from the command line; in the editor, the mirrors themselves (Site
    settings, Mirrors), which versions show an element (Properties, Shown on) which version the canvas and the Code area show (Version,
    beside the width) and which version an export writes (Export, Write this version).
- **Sealing:** what a form sends can be encrypted to your own OpenPGP keys before anything is stored, so the server, its backups and whoever
  breaks in later can't read it. `serve` never has the key that opens it. `webcraft-cli seal check` says whether a file of keys can be used before you
  put it in place. In the editor, **Seal what this form sends** on a form or its flow does it in one step, and a sealed value has a padlock
  beside it. A page that shows a sealed message offers it as an `.asc` file.
- **WebCraft Offline** (`webcraft-offline`), a small app for a machine kept off the network: it opens a parcel brought on a stick, makes
  your keys there (a key in use and a spare on a second stick, each with its own passphrase, or keys you exported from GnuPG), checks that
  they still open what is sealed to them, opens the sealed tips a parcel brings and shows them one at a time (`parcel make --need
  open-tips`), and writes back only what may go back: never what a tip said. It has no network code, says when the machine is online,
  and works by keyboard and with a screen reader.
- **Services:**
  - one site as several services that talk by signed CloudEvents and never lose a message, described in AsyncAPI;
  - run in one process or apart;
  - exported with a `Containerfile` and `compose.yaml`.
- **Status:** a status listener for operators, and a Status tab and a client's page for designers.
- **Publishing:** to a folder, SFTP, WebDAV, S3 or git, with drafts, review notes and handing a site over.
- **Agents:** with your permission, an AI agent can edit the site you have open, and every change shows and can be undone.

Known gaps are in `docs/alpha.md`. The biggest: pages that show data can't yet be made in the editor (`serve` fills them), there are no payments, and the
browser version isn't yet usable with a screen reader.
