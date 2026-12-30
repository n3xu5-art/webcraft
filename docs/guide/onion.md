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

In Site settings, Canary is stale after (days) sets when the status report calls the canary old (at least 1 day; no upper limit). The setting is there
with the onion profile and without it.

Your visitors can see this too. Insert has **The operator's signed statement**: it says when you signed the canary, if it is too old, and how a person can check the file without your site. If you remove the file, the page says
that no signed statement is there.

## An ordinary site with an onion mirror

One design can be published as both. The site itself stays as it is, and a **mirror** is another version of it, with its own profile, name and
ways to sign in. An element can be shown on one version only, for a line like "Read us over Tor".

1. Add the mirror, and say what is shown where, with commands (`webcraft-cli schema command` describes them):

   ```json
   [
     {"command": "addMirror", "mirror": {"id": "onion", "name": "The Ledger (onion)", "profile": "onion",
       "signIn": [{"id": "here", "kind": {"type": "local"}, "label": "Sign in here"}]}},
     {"command": "setShownOn", "path": [1, 1], "on": ["main"]},
     {"command": "setShownOn", "path": [1, 2], "on": ["onion"]}
   ]
   ```

   `webcraft-cli apply site.webcraft commands.json` applies them. `main` is the site itself.

   In the editor, **Site settings › Mirrors** does the same: **Add a mirror**, then its id, name, address, profile and sign-in ("the
   site's", or its own list). The address is where people see that version, such as `http://….onion`. With one, the mirror's export
   writes its own `sitemap.xml` at that address; without one it writes none. A mirror never lists its pages at the site's address. Once the site has a mirror, the editor's Properties has **Shown on** for the selected element: a check box for the site and for each
   mirror, all ticked to start with. The last ticked box can't be cleared, since an element is shown somewhere. **Version**, beside the
   canvas width, shows the page as one version shows it, in the canvas and the Code area; Layers still lists every element, and says
   "not shown here" of the ones that version leaves out. **File › Export** asks which version to write.
2. `webcraft-cli check site.webcraft` says what is wrong with each version.
3. Serve each one: `webcraft-cli serve site.webcraft`, and `webcraft-cli serve site.webcraft --mirror onion --onion` on another port.
   `export` and `people` take `--mirror` too.

Give both the same `--data` folder and they share posts, orders and people. Give each its own and they share nothing. Sharing has a cost:
anyone who breaks into the clearnet server can read what came in over Tor.

What only one version shows is never in what another writes. The `.webcraft` file holds them all, so keep it as private as its most private
part.

## Not yet

- Making a mirror in the editor. Agents and `webcraft-cli apply` can, as above.
- A site that links to a clearnet app, such as n3xu5's, sends the reader off Tor
  ([gap 27](../dogfood/quiet-ledger.md)).
- Peers on `.onion` addresses between services. `serve` can't reach them yet.
- A dead-man switch. Scheduled flows run, but no node compares times or releases a held page yet
  ([gap 22](../dogfood/quiet-ledger.md)).
