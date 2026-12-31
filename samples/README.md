# Sample sites

These are complete sites. Open them, look how they work, and start your own site from one. Each is one `.webcraft` file, and uses only functions that any
site can use. [`docs/design.md`](../docs/design.md) §39 has the plan for more of them.

| Sample | What it is | What it shows |
|---|---|---|
| [`links/`](links/links.webcraft) | The links of a band | One page: headings, a list of links, colors and a font with names |
| [`event/`](event/event.webcraft) | An evening of repairs at a library | One page in sections: a grid that gets more columns, a table, questions that open and close |
| [`zine/`](zine/zine.webcraft) | A zine about waiting for the bus | Three pages, colors for day and night, a layout that becomes wider, a carousel, pictures from the folder of the site |
| [`cycles/`](cycles/cycles.webcraft) | A bike repair shop | A contact form with messages that you read and remove on the site, a price table, a page for the staff |
| [`blog/`](blog/blog.webcraft) | The notes of two people about repairs | A list that opens each post, a feed, drafts that nobody else can see, pages to change and remove a post |
| [`venue/`](venue/venue.webcraft) | A small room with live music | Events by month and on a calendar, a page for each one, a sign-up for a letter, a page where the crew add, change and remove events |
| [`club/`](club/club.webcraft) | A swimming club | Accounts with an invite code, a page for each member, entries that only their writer can change, a page for a few members |
| [`tipline/`](tipline/tipline.webcraft) | The tip desk of a street paper | The onion profile with no script, a form that is locked when it arrives, a page that gives the locked files to the people with the key |
| [`helpdesk/`](helpdesk/helpdesk.webcraft) | The help desk of a radio station | A list with the worst problem first, buttons that change the state, who has what, notes that only some people read |
| [`forum/`](forum/forum.webcraft) | A forum over Tor | Boards, threads and answers with counts, a search, taking back what you wrote, reports with no name, a desk for moderators, a public log of what they did |
| [`finder/`](finder/finder.webcraft) | A search engine for sites that people chose | A search with the best result first, links to other sites, pages that a command of the operator collects, a way to be left out |
| [`tunnel/`](tunnel/tunnel.webcraft) | The site of a VPN service | Accounts with a few devices each, an address for each from a list of the operator, settings to copy, a script that gives the devices to WireGuard |
| [`market/`](market/market.webcraft) | A marketplace | Orders that only their two sides and a mediator can open, buttons that only the correct person sees, escrow where two of three must agree (test coins only), disputes, reviews of finished orders, reports, a public log |
| [`crm/`](crm/crm.webcraft) | The customers and deals of a print shop | A public form, pages for one role, rows with links to each other that you choose by name, change and remove, a field that no two rows share, a list by month, a calendar, a board with sums, lists of what is mine and what is late, a search |

The people and businesses are invented, and all addresses are at `example.org`. A program beside the pictures draws them, or they are in the public domain
and their source is written down. They never come from an image model. Today only the zine has pictures.

**To start from a sample,** choose File, New from a Sample… in WebCraft. Or copy its folder and open the `.webcraft` file.

**To see one in a browser,** run `webcraft-cli serve samples/links/links.webcraft --data links-data` and open `http://127.0.0.1:8080`. If a sample needs no
server, you can also write it as normal files for any host: `webcraft-cli export samples/links/links.webcraft out/`.

**Codes for accounts.** Many samples have accounts. You make a code on the command line, and a person makes an account with it on the site. `add <name> --role <role>`
makes a code for one name with a role. `invite` makes a code for one account with any name. The repair shop, the blog, the venue, the tipline and the CRM refuse `invite`: use `add`
there. A code works one time, for 7 days. The command line shows it one time only.

## The page of links

This is one page and nothing else, so read it first. Its four colors are tokens: change a token under Colours, and the color changes on the full page. The links are
a real list in a `nav`, and a screen reader says how many there are. Each link fills its row, so a person can touch any part of it.

## The event

This is one page about one evening. The three facts (when, where, cost) are a grid. It has one column on a phone, and three columns from 640 pixels. This is the only
breakpoint in the file. The program is a real table, and the times are the heads of its rows. The questions are `details` elements: they open with the keyboard and need no
script.

## The zine

Three pages have the same header. Each color has a second value for the night, so the site follows the system of the reader. The button in the header changes this, and
the site remembers it. Issue one is a carousel. It never moves by itself. It works with its buttons, a finger, or the arrow keys when it has the focus.

The drawings are SVG files in `art/`. Each has words for people who cannot see it. `draw.py` makes them from simple shapes. The rain, the leaves and the stars always fall
in the same places. The file has the header three times, because pages cannot share a part yet.

## The repair shop

Two pages that anyone can make, and a contact form that does something. It checks the message, keeps it, tells the owner that something came, and says thank you. The people in
the shop read the messages on the site.

1. Run it: `webcraft-cli serve samples/cycles/cycles.webcraft --data cycles-data`.
2. Send a message from Contact.
3. Make a code for yourself: `webcraft-cli people samples/cycles/cycles.webcraft --data cycles-data add kit --role shop`.
4. Choose "For the shop: read messages" at the end of a page. Make an account with that name and code.
5. When you do not need a message any more, choose "Remove the message from" below it. The next page asks first.

**Where the messages are:** in `cycles-data/site.db` on the machine that runs the site, and in each copy of that folder. A message that you removed is still in older copies. If a
person asks you to forget them, delete those copies too.

## The blog

The front page lists the posts and opens each one. The people who write have a desk. A post starts as a draft, and only writers can open it. When you put it out, the site copies it
to a place where anyone can read it, and removes the draft.

1. Run it: `webcraft-cli serve samples/blog/blog.webcraft --data blog-data`.
2. Make a code for yourself: `webcraft-cli people samples/blog/blog.webcraft --data blog-data add kit --role writer`.
3. Choose "For the people who write here", and make an account with that name and code.
4. On the desk, save a draft. Its page shows how it will look. Choose the day, then "Put it out".
5. Change or remove a post from the desk. **You cannot get a removed post back.** If you think that you will want it again, make a copy of `blog-data` first.

**The feed** is at `/index.atom`, and the front page tells feed readers about it. The addresses in the feed start with the address of the site. In the file this is
`https://second-kettle.example.org`. Change it to yours: View › Publish, then Host details….

**A post can have headings, lists, links and quotes.** You type them as marks (Markdown). "How to add headings, lists and links" below the form explains them.

**What it cannot do yet:** pictures in a post, and comments ([`docs/design.md`](../docs/design.md) §39.9).

## The venue

One collection has all events, and the site shows it in three ways: a list by month, a calendar, and a page for each event. The site is empty at the start, so add an event first.

1. Run it: `webcraft-cli serve samples/venue/venue.webcraft --data venue-data`.
2. Make a code for yourself: `webcraft-cli people samples/venue/venue.webcraft --data venue-data add kit --role crew`.
3. Choose "For the crew", make an account with that name and code, and add an event. Anyone can now see it on the front page and in the calendar.
4. On the front page, sign up for the letter. The crew see the address on their page. If you sign up two times, the site keeps it one time and gives the same answer. So
   nobody can use the form to find out who is on the list.
5. On the page of the crew, change or remove an event. Also take a person off the letter when they ask. Each removal asks first, and you cannot undo it.

The front page lists the events of today and of later days. It uses the clock of the venue: `timeZone` in the file, which you cannot change in the window yet. Old events stay in the
calendar and on the page of the crew.

**WebCraft does not send the letter.** It keeps who asked for it, in `venue-data/site.db` and in each copy of that folder.

## The members' club

There is a page for anyone, a page for each person who signed in, and a page for people with the role `keeper`. Members write in a log. The name beside each entry comes from their
account, and never from the form.

1. Run it: `webcraft-cli serve samples/club/club.webcraft --data club-data`.
2. Make an invite code: `webcraft-cli people samples/club/club.webcraft --data club-data invite`. It works one time, for any name.
3. Choose "For members", make an account with the code, and write in the log.
4. To let a person write notices, find them with `people … list`. Then give them the role with `people … grant <id> keeper`.

Members can change and remove their own swims, and not those of other people. The flow compares the writer of the entry with the person who asks, so nobody can get around it with the
form. All people see all links, because a page cannot hide a link from some readers yet. Keepers can remove any swim, and change or remove notices.

If a member leaves, stop their account with `people … forget <id>`. You cannot do this on a page. What they wrote stays until a keeper removes it.

## The help desk

Each person with an account can say what is broken. People with the role `fixer` have a desk. It shows what nobody has yet, with the worst first, then their own work, and then the work of
the others.

1. Run it: `webcraft-cli serve samples/helpdesk/helpdesk.webcraft --data helpdesk-data`.
2. Make a code for a fixer: `webcraft-cli people samples/helpdesk/helpdesk.webcraft --data helpdesk-data add kit --role fixer`. For all others, make invite
   codes: `webcraft-cli people samples/helpdesk/helpdesk.webcraft --data helpdesk-data invite`.
3. Choose "Get help", make an account with a code, and ask for something. Its page says who has it and what people said.
4. As the fixer, open it from the desk. "I have it" puts your name on it. "Put it back" takes any name off.
5. Fixers can give requests to each other. For this, each fixer opens "Who is on the desk" and presses "Put me on the list" one time.

Each person with an account can read all requests and answers, so that nobody reports a thing two times. Only fixers can read the notes. Only the person who asked can say "It works now" or
"It is still broken".

If a fixer leaves, take the role away with `people … revoke`, and also take the name off that list. The first does not do the second.

**What it cannot do yet:** tell a person that there is news about their request ([`docs/design.md`](../docs/design.md) §39.9).

## The tipline

With this form, a person can tell a newspaper something, and add a photo. The site locks the tip to the key of the readers before it saves it.

- A copy of the disk does not show what a tip says. The person who runs the server cannot open a tip after it is saved.
- **A person who controls the server when a tip arrives can read that tip.**
- The site has the onion profile: no script, and nothing from other sites. It works only over Tor.

1. On a computer that is not the server, make a key and a spare key. Write the public parts into one file. Steps 1 to 3 of
   [Sealing what visitors send](../docs/guide/sealing.md) have the commands.
2. Put that file at `tipline-data/seal/tips.pub.asc`. Without it, the site does not start.
3. Get the lines for Tor: `webcraft-cli serve samples/tipline/tipline.webcraft --data tipline-data --onion --print-torrc /var/lib/tor/tipline`.
4. Run it: `webcraft-cli serve samples/tipline/tipline.webcraft --data tipline-data --onion`.
5. Make a code for yourself: `webcraft-cli people samples/tipline/tipline.webcraft --data tipline-data add kit --role reader`.
6. Send a tip with a photo, open the desk and save both files. Go to the computer with the key. Open the tip with `gpg --decrypt <file>`, and the photo with
   `gpg --output photo.jpg --decrypt <file>`.
7. When you can read your copy, choose "Remove tip" on the desk. The tip is then gone from the server. It is still in the backups until you delete them.

**This sample shows how the parts work together.** Before the safety of a real person depends on it, read what the [onion profile](../docs/guide/onion.md) and sealing cannot promise. Also ask a
person who runs such services to look at yours.

## The forum

Here people talk, and nobody knows their real names. Boards have threads, and threads have answers. The thread with the newest answer is first. The site has the onion profile: no script,
nothing from other sites, and only over Tor. Anyone can read. To write, you need a name and a password, and never an email address.

1. Get the lines for Tor: `webcraft-cli serve samples/forum/forum.webcraft --data forum-data --onion --print-torrc /var/lib/tor/forum`.
2. Run it: `webcraft-cli serve samples/forum/forum.webcraft --data forum-data --onion`.
3. Make a code for yourself: `webcraft-cli people samples/forum/forum.webcraft --data forum-data add kit --role moderator`.
4. Choose Desk, make an account with that name and code, and make the first board.
5. Give each other person a code: `webcraft-cli people samples/forum/forum.webcraft --data forum-data invite`.
6. Start a thread, answer it, and say that it was useful. Each person counts one time.
7. Report your own thread, and find the report on the desk. Close the thread, with a reason. Anyone can read this in Mod log.

**People keep control of their words.** A person can take back what they wrote. This removes the words and the name permanently, and the answers stay. A moderator can remove it too, and
then the reason stands in its place. The log says what a moderator did and why. It never says who wrote the words.

**What the person who runs it can still see:** the file `forum-data/site.db` has who wrote what and when, and which threads they found useful. Each copy of that folder has it too. A report
does not say who sent it, also not there. The site does not write down a network address, a search or a page that somebody read. There are no private messages, because the site could read them. People who need
private messages must use an app for that.

**Before you open a forum to people that you do not know,** find people who look after it. The rules on its page are only a start, and not the law where you are. You must *report* some things
to an authority, and not only remove them. Find out which things, and to whom, before the first one comes.

**What it cannot do yet:** an answer to an answer, pictures, and hiding the links that only a moderator can use
([`docs/design.md`](../docs/design.md) §39.9 and §39.10).

## The search engine

Stoneturner searches some good sites, and says which ones. People choose the sites, a command reads their pages, and the site searches what the command read. It keeps no searches. What a person
types is in the address of the page. Their own browser remembers this, and the site does not write it down.

1. Run it: `webcraft-cli serve samples/finder/finder.webcraft --data finder-data`.
2. Make a code for yourself: `webcraft-cli people samples/finder/finder.webcraft --data finder-data add kit --role keeper`.
3. Choose "For the people who keep the list", and make an account with that name and code.
4. Add a site that you run or know well, and tick "Look in it".
5. Read its pages: `webcraft-cli gather samples/finder/finder.webcraft pages --data finder-data --about https://your-search.example.org/about.html`.
   The address is your own page about the search. The command sends it to each site, so that the people there can see who reads.
6. Search. A word in a title counts more than one in the text.
7. Run the same command one time each day with a timer of the machine (cron or systemd). It updates the pages, and removes those that are gone.

**It asks before it reads.**

- It obeys `robots.txt`, and also `noindex` and `nofollow` on a page or in its headers.
- It gets one page at a time. It waits two seconds between pages, or longer if the site says so.
- It stays on the site, and in the folder that you gave.
- It stops at 200 pages of a site, unless you give a larger number (`--most`).
- It never reads a site on your own machine or network, unless you give `--near`.

**Be fair to the sites that you read.** `finder-data/site.db` has the title, a first line and the words of each page. This is a copy of the work of other people. Use it only to find their page, and
do not show the full text. If somebody asks you to leave their site out, do it on the same day: "Leave it out" removes all pages of a site at once.

**What it cannot do yet:** read an onion site, or a page that only a script draws. It also does not know when two words mean the same thing
([`docs/design.md`](../docs/design.md) §39.10).

## The VPN service's site

On Culvert, people add their devices and copy their settings. **The site carries no traffic.** The tunnel is [WireGuard](https://www.wireguard.com), on servers that you run. This sample has no such
server in it, and you must know how to run one.

1. Run it: `webcraft-cli serve samples/tunnel/tunnel.webcraft --data tunnel-data`.
2. Bring in the addresses that devices can have, one row for each. This makes 253 of them:

   ```sh
   { echo address,taken; seq -f '10.66.0.%g,no' 2 254; } > seats.csv
   webcraft-cli rows samples/tunnel/tunnel.webcraft --data tunnel-data import seats seats.csv
   ```

3. Make a code for yourself: `webcraft-cli people samples/tunnel/tunnel.webcraft --data tunnel-data add kit --role operator`.
4. Choose "For the people who run it", and make an account with that name and code. Add a server: its place, its address and port, and its public key.
5. Give each other person a code: `webcraft-cli people samples/tunnel/tunnel.webcraft --data tunnel-data invite`.
6. Under My devices, add a device with the public key that WireGuard made on it. It gets the first free address. Each person can have five devices.
7. Give the devices to the servers every few minutes, with a timer of the machine:

   ```sh
   webcraft-cli rows samples/tunnel/tunnel.webcraft --data tunnel-data export devices | python3 samples/tunnel/peers.py > peers.conf
   ```

   Put the `[Interface]` part of the server above that, and load it with `wg syncconf`. `peers.py` lets only a real key and a real address through, because this text comes from other people and
   goes into the settings of your server.

**The site never asks for a private key.** It says so at the field, and asks for the public key. But the site cannot tell a private key from a public key. If a person
pastes a private key by mistake, they must remove the device and make new keys.

**What you know about people:** a name that they invented, and for each device its name, its public key and its address in the tunnel. A VPN must know which device has which address. It is also what
an authority can ask you for. The page "What it keeps" is a promise in your name. Change it until it is true for your servers. In many places the law has rules for a VPN service, so ask a person who
knows the law where you are.

**What it cannot do yet:** take a payment ([`docs/design.md`](../docs/design.md) §41), or give the settings as one file or as a code to scan (§39.10).

The site checks a key while the person is still there. It must have 44 characters of the correct kind. But a text with 44 correct characters can still be the key of nobody. Only WireGuard finds that out.

## The marketplace

Lantern Row is a street of small shops. Anyone can open one, and anyone can order there. **Payments are test coins only,** from the public test network of Monero. They have no value. The sample shows how
escrow works, and it is not ready for a real shop. [`docs/design.md`](../docs/design.md) §41 says what can go wrong and what is missing.

1. Run it: `webcraft-cli serve samples/market/market.webcraft --data market-data --onion`, behind Tor. To run it without `--onion`, change the profile of the site first.
2. Make a code for a keeper, who watches what people sell: `webcraft-cli people samples/market/market.webcraft --data market-data add kitty --role keeper`.
3. Make a code for a mediator, who decides disputes: the same command with `add mia --role mediator`. This must be a different person, because the site never lets a keeper in as a mediator. The keeper and
   the mediator must not sell here.
4. Give each buyer and seller a code: `webcraft-cli people samples/market/market.webcraft --data market-data invite`.
5. As a seller, open a shop under My shop and add a thing. As a buyer, find it and choose "Order it".
6. The seller says yes, and a mediator says that they will stand between the two. Then the three make a wallet for this one order, in four steps. Each uses the wallet of Monero on their own
   machine. "What to type, and what to keep" on the site has each command. `webcraft-cli escrow` can also type them for you ([the guide](../docs/guide/escrow.md)).
7. **Before the buyer pays,** they look for the address of the mediator in the place where the mediator says that they print it. The person who runs the market cannot be its mediator. But they could
   make a second account, and no site can see that.
8. The buyer pays into the wallet. The seller sees the payment and sends the thing. The buyer says that it came, or asks a mediator. Then two of the three sign the payment. The page of the order
   shows each step, with who and when.
9. The page of the mediator lists the orders that wait for a mediator, the disputes, and what waited too long: paid and not sent for 7 days, or sent with no word from the buyer for 21 days. In the second case, a mediator signs
   with the seller, and the seller gets the money. The page of the buyer reminds them after 7 days and after 14 days. Nothing decides by itself.
10. When an order ended, its buyer can review it one time. The page of the shop counts the reviews.

**Who can open an order:** its buyer, its seller and the mediators. This is a rule of the collection (`shownTo`, for the people that a row names). So a page that you make later cannot show orders to
other people by mistake. A keeper gets the answer that there is no such page. The site deletes the address for the delivery when the order ends. Older copies of `market-data` still
have it, so delete them too.

**What you can still read:** the person who runs the machine can read its database, also the addresses of orders that did not end. Tell this to the people who use it.

**The money:** the site has no key and cannot pay. The person who runs it knows the price. They can also read how much the wallet of an order holds, unless all three people use the helper, which seals this. Any two
of the three can pay the money out against the third. In some places you need a license to run an escrow, or to decide disputes for other people.

**What people cannot sell** is on a page of the site. Read it, and add what the law says where you are. The person who runs a market is responsible for it.

**Photos.** A seller can add a photo to a thing, change it and remove it. The site keeps only the picture, and removes where and when somebody took it. When a keeper removes a thing, its photo is gone too.

**What it cannot do yet:** take real money, seal an address so that only the seller can read it, or tell a person that there is news about their order.

## The CRM

This is for the customers of a small team: who asked, who they are, what people said, and what they possibly buy. You are responsible for the people whose data you put in. Read "Where the data is" below first.

1. Run it: `webcraft-cli serve samples/crm/crm.webcraft --data crm-data`. The front page is at `http://127.0.0.1:8080`.
2. Make a code for yourself: `webcraft-cli people samples/crm/crm.webcraft --data crm-data add kit --role sales`. An account always needs a code.
3. On the front page, choose "Sales team: see requests". Make an account with that name and code.
4. Ask for a quote on the front page, as a customer does. Find it in Requests.
5. In Contacts, add Ada Park. Her page opens. Write down a call there, and add a deal. If you add a second person with the same email address, the site refuses. Contacts and Requests have a search: type
   the start of any word of a name, a company or an email address.
6. Look at the deal in the different lists:
   - **Deals** shows it below the month when you expect the answer, with a link to Ada. "Add a deal" adds one for any contact, and you choose the contact by name.
   - **Calendar** shows it on its day.
   - **Board** has a column for each stage, with the number of deals and their value.
   - **My deals** has only your open deals. A deal is yours if you added it, or if you press "Make this deal mine" on its page.
   - **Late,** in Deals and in My deals, has the open deals after their day. If there are any, the site writes a mail one time each day to `crm-data/outbox/`, with the number.
7. Bring in contacts from a spreadsheet. Save them as CSV with the columns Name, Company, Email and Phone. Then run
   `webcraft-cli rows samples/crm/crm.webcraft --data crm-data import contacts contacts.csv`. `export contacts --out contacts.csv` saves them again.
8. On the page of Ada, choose "Change these details". Or move her deal to Won, on the page of the deal. "Remove this contact" asks first, and lists what goes with her. **You cannot undo it.**

**Where the data is:** in `crm-data/site.db` on the machine that runs the site, and in no other place. People with the role `sales` read it on the site. Each person who can read that folder or a backup of it can
read it too, because the file is not encrypted. Keep a backup: it is the only way back after a wrong "Remove for good". If a person asks you to forget them, delete the old backups, because they still have the
data.

**What it cannot do yet:** give a deal to a different person, or bring in contacts on its own pages. [`docs/design.md`](../docs/design.md) §39.6 has the full list and what comes next.
