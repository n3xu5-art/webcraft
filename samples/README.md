# Sample sites

Whole sites to open, take apart and start from. Each is one `.webcraft` file, made only of what any site can use. What is planned, from
one page to a platform, is in [`docs/design.md`](../docs/design.md) §39.

| Sample | What it is | What it shows |
|---|---|---|
| [`links/`](links/links.webcraft) | A band's page of links | One page: headings, a list of links, colours and a font by name |
| [`event/`](event/event.webcraft) | An evening of mending at a library | One page in sections: a grid that grows columns, a table, questions that open and close |
| [`zine/`](zine/zine.webcraft) | A zine about waiting for the bus | Three pages, day and night colours, a layout that widens, a carousel, pictures from the site's folder |
| [`cycles/`](cycles/cycles.webcraft) | A bike repair shop | A contact form that is kept, read and removed on the site, a price table, a page for the people who work there |
| [`blog/`](blog/blog.webcraft) | Two people's notes on mending things | A list that opens each post, a feed, drafts nobody else can see, pages to change and remove what is out |
| [`venue/`](venue/venue.webcraft) | A small room with live music | Events by month and on a calendar, a page for each one, a letter to sign up for, a page where the crew add, change and remove nights |
| [`club/`](club/club.webcraft) | A swimming club | Accounts made with an invite code, a page for every member, entries only their writer can change, a page for a few of them |
| [`tipline/`](tipline/tipline.webcraft) | A street paper's tip desk | The onion profile with no script, a form that is locked as it arrives, a page that hands the locked files to the people with the key |
| [`helpdesk/`](helpdesk/helpdesk.webcraft) | A radio station's help desk | A queue in order of how bad it is, a state moved by buttons, who has what and giving it to someone else, notes that only some people read |
| [`forum/`](forum/forum.webcraft) | A forum over Tor | Boards, threads and answers that count themselves, a search, taking back what you wrote, reports that name no one, a desk for moderators, a public log of what they did |
| [`finder/`](finder/finder.webcraft) | A search engine for sites that people picked | A search with the best match first, links to other sites, pages gathered by the operator's own command, asking to be left out |
| [`tunnel/`](tunnel/tunnel.webcraft) | A VPN service's site | Accounts with a few devices each, an address for each from a list the operator brings in, settings to copy, a script that hands the devices to WireGuard |
| [`market/`](market/market.webcraft) | A marketplace | Orders that only their two sides and a mediator can open, buttons that show only to whoever may press them, escrow that any two of three can pay out of (test coins only), disputes, reviews from finished orders, reports, a public log |
| [`crm/`](crm/crm.webcraft) | A print shop's customers and deals, for a few people selling | A public form, pages for one role, rows that link to each other and can be chosen by name, changed and removed, a field no two rows share, a list by month, a calendar, a board with totals, lists of what is mine and what is late, a search |

The people and businesses in them are made up, and every address in them is at `example.org`.
Pictures are drawn by a program that is beside them, or are in the public domain with their source named, and never come from an image model.
Only the zine has any today.

**To start from one:** choose File, New from a Sample… in WebCraft, or copy its folder and open the `.webcraft` file. To see it in a browser, run
`webcraft-cli serve samples/links/links.webcraft --data links-data` and open `http://127.0.0.1:8080`. A sample that needs no server can
also be written out as plain files for any host: `webcraft-cli export samples/links/links.webcraft out/`.

## The page of links

One page and nothing else, so it is the one to read first. Its four colours are tokens, so changing
a token under Colours changes it everywhere. The links are a real list in a `nav`, which a screen reader announces with its length.
Each link fills its row, so the whole bar can be tapped.

## The event

One page about one evening. The three facts (when, where, cost) are a grid with one column on a phone and three from 640 pixels up: the
only breakpoint in the file. The programme is a real table whose times head their rows, and the questions are `details`, which open with
the keyboard and need no script.

## The zine

Three pages that share a masthead. Each colour has a night value, so the site follows the reader's system, and the button in the masthead
changes it and remembers. Issue one is a carousel: it never moves by itself, and it works with its buttons, a finger, or the arrow keys
once it has focus. The drawings are SVG files in `art/`, each with words for people who can't see it. `draw.py`
makes them from plain shapes, with a fixed seed for where the rain, the leaves and the stars fall. The masthead is repeated on every
page of the file, because pages can't share a part yet.

## The repair shop

Two pages anyone could make, and a contact form that does something: it checks what was sent, keeps it, tells the owner that something
came, and says thank you. The people who work in the shop read the messages on the site.

1. Run it: `webcraft-cli serve samples/cycles/cycles.webcraft --data cycles-data`.
2. Send a message from Contact.
3. Make a code for yourself: `webcraft-cli people samples/cycles/cycles.webcraft --data cycles-data add kit --role shop`.
4. Choose "For the shop: read messages" at the foot of a page, and make an account with that name and code.
5. When a message is dealt with, choose "Remove the message from" under it. The page that opens asks first.

What people send is in `cycles-data/site.db`, on the machine that runs it, and in every copy you make of that folder. A message that was
removed stays in older copies, so delete those too when someone asks you to forget them.

## The blog

A front page that lists posts and opens each one, and a desk for the people who write. A post starts as a draft, which only writers can
open. Putting it out copies it to where anyone can read it, and takes the draft away.

1. Run it: `webcraft-cli serve samples/blog/blog.webcraft --data blog-data`.
2. Make a code for yourself: `webcraft-cli people samples/blog/blog.webcraft --data blog-data add kit --role writer`.
3. Choose "For the people who write here", and make an account with that name and code.
4. On the desk, save a draft. Its page shows how it will look. Choose the day, then "Put it out".
5. Change or remove a post from the desk. A removed post is gone for good, so back up `blog-data` first if you may want it back.

**The feed** is at `/index.atom`, and the front page tells feed readers about it. Its addresses start with the site's own, which the file
says is `https://second-kettle.example.org`. Change it to yours: View › Publish, then Host details….

**A post can have headings, lists, links and quotes.** They are typed as marks (Markdown), which "How to add headings, lists and links" explains under the form. The draft's page shows how
it will look.

**What it can't do yet:** pictures inside a post, or comments
([`docs/design.md`](../docs/design.md) §39.9).

## The venue

What's on, from one collection shown three ways: a list by month, a calendar, and a page for each night. The site opens empty, so add a
night first. The list and the calendar both open a night's own page.

1. Run it: `webcraft-cli serve samples/venue/venue.webcraft --data venue-data`.
2. Make a code for yourself: `webcraft-cli people samples/venue/venue.webcraft --data venue-data add kit --role crew`.
3. Choose "For the crew", make an account with that name and code, and add a night. It is on the front page and in the calendar, for anyone.
4. On the front page, sign up for the letter. The crew see the address on their page. Signing up twice keeps it once and gives the same
   answer, so nobody can use the form to find out who is on the list.
5. On the crew's page, change or remove a night, and take someone off the letter when they ask. Each removal asks first and is for good.

The front page lists what is still to come, tonight included, by the venue's own clock: `timeZone` in the file, which the
window can't change yet. Nights that have passed stay in the calendar and on the crew's page.

WebCraft doesn't send the letter: it keeps who asked for it, in `venue-data/site.db` and in every copy you make of that folder.

## The members' club

Three doors: a page for anyone, a page for whoever has signed in, and a page for people with the role `keeper`. Members write in a log, and
the name beside each entry comes from their account, never from the form.

1. Run it: `webcraft-cli serve samples/club/club.webcraft --data club-data`.
2. Make an invite code, which works once for whatever name its holder chooses: `webcraft-cli people samples/club/club.webcraft --data club-data invite`.
3. Choose "For members", make an account with the code, and write in the log.
4. To let someone post notices, find them with `people … list`, then give them the role with `people … grant <id> keeper`.

Members change and remove their own swims and nobody else's: the flow reads who wrote the one that is kept and compares that with who is
asking, so the form can't talk it round. Everyone sees the links, because a page can't hide one from some of its readers yet. Keepers can take
any swim out, and change or remove notices.

A member who leaves is stopped with `people … forget <id>`, not on a page. What they wrote stays until a keeper takes it out.

## The help desk

Anyone with an account says what is broken. People with the role `fixer` have a desk: what nobody has yet, with the worst first, what is
theirs, and what everyone else has.

1. Run it: `webcraft-cli serve samples/helpdesk/helpdesk.webcraft --data helpdesk-data`.
2. Make a code for a fixer: `webcraft-cli people samples/helpdesk/helpdesk.webcraft --data helpdesk-data add kit --role fixer`. For everyone
   else, make invite codes: `webcraft-cli people samples/helpdesk/helpdesk.webcraft --data helpdesk-data invite`.
3. Choose "Get help", make an account with a code, and ask for something. Its page says who has it and what was said.
4. As the fixer, open it from the desk. "I have it" puts your name on it, and "Put it back" takes any name off.
5. To give requests to each other, each fixer opens "Who is on the desk" and presses "Put me on the list" once.

Everyone with an account can read every request and its replies, so that nobody reports a thing twice. Notes are for fixers alone. Only the
person who asked can say "It works now" or "It is still broken": the flow compares who is asking with who is stored, as the club's does.

Taking a role away with `people … revoke` doesn't take the name off that list, so do both when someone leaves.

**What it can't do yet:** tell someone that theirs has moved ([`docs/design.md`](../docs/design.md) §39.9).

## The tipline

A form for telling a paper something, with a photo if there is one. What is sent is locked to the readers' key before it is saved. A copy of the disk does not show what a tip says,
and the person who runs the server cannot open a tip after it is saved. A person who controls the server when a tip arrives can read that tip. The site has the onion profile: no script, nothing from anywhere else, and it is served to Tor only.

1. On a computer that isn't the server, make a key and a spare, and write the public halves to one file. Steps 1 to 3 of
   [Sealing what visitors send](../docs/guide/serving.md#sealing-what-visitors-send) have the commands.
2. Put that file at `tipline-data/seal/tips.pub.asc`. The site isn't served without it.
3. Ask for the lines Tor needs: `webcraft-cli serve samples/tipline/tipline.webcraft --data tipline-data --onion --print-torrc /var/lib/tor/tipline`.
4. Run it: `webcraft-cli serve samples/tipline/tipline.webcraft --data tipline-data --onion`.
5. Make a code for yourself: `webcraft-cli people samples/tipline/tipline.webcraft --data tipline-data add kit --role reader`.
6. Send a tip with a photo, open the desk and save both files. On the computer with the key, open the tip with `gpg --decrypt` and the photo with
   `gpg --output photo.jpg --decrypt`, each with the file's name after it.
7. When you can read your copy, choose "Remove tip" on the desk. It goes from the server, and from its backups once those are deleted.

It shows how the parts fit. Before a real person's safety hangs on one, read what the [onion profile](../docs/guide/onion.md) and sealing
can't promise, and have someone who runs such services look at yours.

## The forum

A place to talk with people whose names nobody knows. Boards hold threads, threads hold answers, and the one answered last comes first.
It has the onion profile: no script, nothing from anywhere else, and it is served to Tor only. Anyone can read. Writing takes a name and a
password, and never an email.

1. Ask for the lines Tor needs: `webcraft-cli serve samples/forum/forum.webcraft --data forum-data --onion --print-torrc /var/lib/tor/forum`.
2. Run it: `webcraft-cli serve samples/forum/forum.webcraft --data forum-data --onion`.
3. Make a code for yourself: `webcraft-cli people samples/forum/forum.webcraft --data forum-data add kit --role moderator`.
4. Choose Desk, make an account with that name and code, and make the first board.
5. Ask the other people in with a code each: `webcraft-cli people samples/forum/forum.webcraft --data forum-data invite`.
6. Start a thread, answer it, and say it was useful. Each person counts once.
7. Report your own thread, and find the report on the desk. Close the thread, with a reason. Mod log has it for everyone to read.

**What someone writes stays theirs.** They can take it back, which removes the words and the name for good and leaves the answers. A moderator can
remove it too, and the reason stands in its place. The log says what was done and why, and never whose words they were.

**What whoever runs it can still see:** the file `forum-data/site.db` has who wrote what, when, and which threads they found useful, and so has every copy
of that folder. A report doesn't say who sent it, not even there. No address, search or page read is written down. There are no private messages,
because the site could read them: people who need those should use an app made for it.

**Before you open one to strangers,** have people to look after it. The rules on its page are a start and not the law where you are. Some things have to be reported and
not only removed. Know which, and to whom, before the first one comes.

**What it can't do yet:** answers to an answer, pictures, or hiding the links that only a moderator can use
([`docs/design.md`](../docs/design.md) §39.9 and §39.10).

## The search engine

Stoneturner searches a few good places and says which. People pick the sites, a command reads their pages, and the site searches what was read.
It keeps no searches: what someone types is in the page's address, which their own browser remembers and this site doesn't write down.

1. Run it: `webcraft-cli serve samples/finder/finder.webcraft --data finder-data`.
2. Make a code for yourself: `webcraft-cli people samples/finder/finder.webcraft --data finder-data add kit --role keeper`.
3. Choose "For the people who keep the list", and make an account with that name and code.
4. Add a site you run or know well, with "Look in it" ticked.
5. Read its pages: `webcraft-cli gather samples/finder/finder.webcraft pages --data finder-data --about https://your-search.example.org/about.html`.
   The address is your own page about the search. Each site is sent it, so that the people who run it can see who is reading.
6. Search. A word in a title counts for more than one in the text.
7. Run the same command once a day from the machine's own timer (cron, or a systemd timer). It brings pages up to date and removes what is gone.

**It asks before it reads.** `robots.txt` is obeyed, and so are `noindex` and `nofollow`, on a page or in its headers. It asks for one page at a time, two
seconds apart or as far apart as the site says, stays on the site and in the folder it was given, and stops at 200 pages of a site unless you
say more (`--most`). It never reads a site on your own machine or network, unless you say `--near`.

**What you owe the sites you read:** the title, an opening line and the words of each page are kept in `finder-data/site.db`. That is a copy of someone's work, kept
to find it and not to show it. Leave out whoever asks, the day they ask: "Leave it out" removes every page kept from a site at once.

**What it can't do yet:** read an onion site, or a page that only a script draws; or know that two words mean one thing
([`docs/design.md`](../docs/design.md) §39.10).

## The VPN service's site

Culvert is where people add their devices and copy their settings. **The site carries no traffic.** The tunnel is [WireGuard](https://www.wireguard.com) on
servers that you run, and this sample stops at their door: it has no server in it, and you need to know how to run one.

1. Run it: `webcraft-cli serve samples/tunnel/tunnel.webcraft --data tunnel-data`.
2. Bring in the addresses that devices may have, one row each. This makes 253 of them:

   ```sh
   { echo address,taken; seq -f '10.66.0.%g,no' 2 254; } > seats.csv
   webcraft-cli rows samples/tunnel/tunnel.webcraft --data tunnel-data import seats seats.csv
   ```

3. Make a code for yourself: `webcraft-cli people samples/tunnel/tunnel.webcraft --data tunnel-data add kit --role operator`.
4. Choose "For the people who run it", make an account with that name and code, and add a server: its place, its address and port, and its public key.
5. Ask other people in with a code each: `webcraft-cli people samples/tunnel/tunnel.webcraft --data tunnel-data invite`.
6. Under My devices, add a device with the public key that WireGuard made on it. It gets the first free address. Each person can have five.
7. Give the servers their devices, from the machine's own timer, every few minutes:

   ```sh
   webcraft-cli rows samples/tunnel/tunnel.webcraft --data tunnel-data export devices | python3 samples/tunnel/peers.py > peers.conf
   ```

   Put the server's own `[Interface]` part above that, and load it with `wg syncconf`. `peers.py` lets nothing through but a real key and a real address, since what a
   person typed goes into your server's settings.

**The site never sees a private key.** It says so where a person would paste one, and asks for the other.

**What you know about people:** a name they made up, and for each device its name, its public key and its address in the tunnel. Which device an address belongs to is
what a VPN has to know, and it is also what someone may ask you for. The page "What it keeps" is a promise made in your name: change it until it is true for the
servers you run. In many places a VPN service has duties of its own, so ask someone who knows the law where you are.

**What it can't do yet:** take a payment ([`docs/design.md`](../docs/design.md) §41), or hand out the settings
as one file or a code to scan (§39.10). A key is checked while the person is still there: it must be 44 characters of
the kind a WireGuard key is made of. A text of 44 correct characters can still be a key of nobody, and only
WireGuard itself finds that out.

## The marketplace

Lantern Row is a street of small shops: anyone can open one, and anyone can order from it. **Payments are test coins only,** from Monero's public test
network, which are worth nothing. It shows how escrow works and isn't ready for a real shop: [`docs/design.md`](../docs/design.md) §41 says what can go wrong and what is missing.

1. Run it: `webcraft-cli serve samples/market/market.webcraft --data market-data --onion`, behind Tor, or without `--onion` after changing the site's profile.
2. Make a code for someone who watches what is sold: `webcraft-cli people samples/market/market.webcraft --data market-data add kitty --role keeper`.
3. Make one for someone who settles disputes: the same with `add mia --role mediator`. These have to be two people: a keeper is never let in as a mediator. Let neither of them sell here.
4. Ask buyers and sellers in with a code each: `webcraft-cli people samples/market/market.webcraft --data market-data invite`.
5. As a seller, open a shop under My shop and add a thing. As a buyer, find it and choose "Order it".
6. The seller says yes, and a mediator says that they will stand between them. The three then make a wallet for this one order, in four steps, each with Monero's own wallet on their own
   machine. "What to type, and what to keep" on the site has every command, and `webcraft-cli escrow` types them for you ([the guide](../docs/guide/escrow.md)).
7. The buyer pays into it, the seller sees it come in and sends the thing. The buyer says that it came, or asks a mediator. Then two of the three sign the payment out. Every step is written on the order's page, with who and when.
   Before paying, the buyer looks for the mediator's address where the mediator says that they print it. Whoever runs the market can't be its mediator, but they could make a second account, and no site can
   tell.
8. The mediator's page lists what waits for one of them, what is in dispute, and what has waited too long: paid and not sent for 7 days, or sent and not a word for 21, when the seller is to have the money. The buyer is reminded on their own page after 7 days and after 14. Nothing decides by itself.
9. When an order has ended, its buyer can review it, once. The shop's page counts them.

**Who can open an order:** its buyer, its seller and the mediators. It is a rule of the collection (`shownTo`, by the people a row names), so a page made later can't show
orders to anyone else by mistake. A keeper is told that there is no such page. Where an order goes is wiped when it ends.

**What you can still read:** whoever runs the machine can read its database, addresses of orders that haven't ended too. Say so to the people who use it.

**The money:** the site holds no key and can't pay. Whoever runs it knows the price, and can read what an order's wallet holds unless all three use the helper, which seals that. Any two of the three can pay out
against the third. Running an escrow, or deciding disputes for others, can need a licence where you are.

**What can't be sold** is a page of the site. Read it, and add what the law says where you are: whoever runs a market answers for it.

**Photos.** A seller can add a photo to a thing, change it and take it off. The site keeps the picture alone, without where or when it was taken. A keeper who takes a thing down wipes its photo.

**What it can't do yet:** take real money, seal an address so that only the seller can read it, or tell someone that their order moved.

## The CRM

A small team's customers: who asked, who they are, what was said, and what they may buy. It is a sample to start from, and you are
responsible for the people whose details you put in it: read where the details are, below, first.

1. Run it: `webcraft-cli serve samples/crm/crm.webcraft --data crm-data`. The front page is at `http://127.0.0.1:8080`.
2. Make a code for yourself: `webcraft-cli people samples/crm/crm.webcraft --data crm-data add kit --role sales`. Accounts are by code only.
3. On the front page, choose "Sales team: see requests", then make an account with that name and code.
4. Ask for a quote from the front page, as a customer would, and find it in Requests.
5. In Contacts, add Ada Park. Her page opens; log a call there, and add a deal. Adding someone else with the same email is refused.
   Contacts and Requests each have a box to find someone by the start of any word: a name, a company, an email.
6. In Deals, the deal is under the month its answer is expected, and links to Ada. In the Calendar it is on its day. "Add a deal"
   in Deals adds one for any contact, chosen by name.
   Board has a column for each stage, with how many deals it holds and what they are worth.
   My deals has only yours that are still open. A deal is yours when you add it, or press "Make this deal mine" on its page.
   Late, on both Deals and My deals, has the open ones whose day has passed. When there are any, a mail once a day says how many: it is
   written to `crm-data/outbox/`.
7. Bring in the contacts you have in a spreadsheet: save them as CSV with the columns Name, Company, Email and Phone, then
   `webcraft-cli rows samples/crm/crm.webcraft --data crm-data import contacts contacts.csv`. `export contacts --out contacts.csv` saves them again.
8. On Ada's page, choose "Change these details" or, on her deal, move it to Won. "Remove this contact" asks first and lists what goes with
   her. There is no undo.

**Where the details are:** in `crm-data/site.db`, on the machine that runs it, and nowhere else. People with the role `sales` read them on the
site. Anyone who can read that folder, or a backup of it, can read them too: the file isn't encrypted. Keep a backup, since it is the only way back from a
mistaken "Remove for good", and delete old ones when someone asks to be forgotten, since they still hold them.

**What it can't do yet:** hand a deal to someone else, or bring in contacts from its own pages. [`docs/design.md`](../docs/design.md) §39.6 has the whole list and what comes next.
