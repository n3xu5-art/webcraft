# The onion profile

This page shows how to hold a site to the rules that make it fit for a Tor onion service, and where to go to run it.

## What you need

- A site open in WebCraft.
- To publish it, a Tor service of your own. [Running a site with `serve`](serving.md) has the settings.

## Turn it on

1. Choose Site › Site settings… and find Profile.
2. Choose Profile: Onion (Tor, no script). None turns it off.
3. The dialog lists the rules in words.

<!-- screenshot: Site settings, Profile, with the rules listed -->

## What it enforces

Breaking a rule is a problem. The site can't be exported or served until you mend it.

- **No script runs.** No code in the pages, no video player, and no review layer. The light and dark switch follows the reader's own
  setting, with no button.
- **Nothing loads from another origin.** Pictures, fonts and styles come from the site's own files. Forms post to the site itself.
- **No sign-in on another origin,** because it would send readers off Tor. Use accounts kept by the site
  ([Sign-in](sign-in.md)).

`serve` also sends a strict content policy and headers that keep the page from being framed or leaking where a reader came from.

The profile proves what WebCraft writes and serves. It can't prove your Tor setup, your server or your habits. The dialog says so.

## Links to other sites

Links to other sites are allowed, because they load nothing until someone follows them. Under the rules, the dialog lists each one by
page and address, so you can see exactly where readers may leave from.

## Serve it

Run `webcraft-cli serve site.webcraft --onion`. `--onion` and the profile always go together. [serving.md](serving.md) covers:

- the Tor setting that lets limits apply per circuit, and `--print-torrc`, which prints the lines to add;
- the signed canary and mirrors list, served at `/canary.txt` and `/mirrors.txt` from files you sign yourself;
- local accounts and the codes for them.

In Site settings, Canary is stale after (days) sets when the status report calls the canary old (1 to 365 days). The setting is there
with the onion profile and without it.

## Not yet

- One design with two mirrors, a clearnet one and an onion one, from the same site file ([gap 9](../dogfood/quiet-ledger.md)).
  Today they are two files.
- A site that links to a clearnet app, such as n3xu5's, sends the reader off Tor
  ([gap 27](../dogfood/quiet-ledger.md)).
- Peers on `.onion` addresses between services. `serve` can't reach them yet.
- A dead-man switch. Scheduled flows run, but no node compares times or releases a held page yet
  ([gap 22](../dogfood/quiet-ledger.md)).
