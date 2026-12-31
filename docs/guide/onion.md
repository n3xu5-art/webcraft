# The onion profile

This page shows how to make a site obey the rules for a Tor onion service, and how to run it.

## What you need

- A site that is open in WebCraft.
- To publish it, a Tor service of your own. [Running a site with `serve`](serving.md) has the settings.

## Turn it on

1. Choose Site › Site settings…, and find Profile.
2. Choose Profile: Onion (Tor, no script). To turn it off, choose None.
3. Read the rules in the dialog.

<!-- screenshot: Site settings, Profile, with the rules listed -->

## The rules

If the site breaks a rule, WebCraft shows a problem. You cannot export or serve the site until you correct the problem.

- **No script runs.** The pages have no code, no video player and no review layer. The light and dark colours follow the setting of the
  reader. There is no button for them.
- **Nothing loads from another origin.** Pictures, fonts and styles come from the files of the site. Forms post to the site itself.
- **No sign-in on another origin,** because that sends readers off Tor. Use accounts that the site keeps ([Sign-in](sign-in.md)).

`serve` also sends a strict content policy. More headers prevent two things: another site cannot show the page in a frame, and other sites
do not learn where a reader came from.

The profile proves only what WebCraft writes and serves. It cannot prove that your Tor settings, your server or your habits are safe. The dialog says so.

## Links to other sites

You can have links to other sites, because they load nothing until a person follows them. Below the rules, the dialog lists each
link with its page and its address. So you can see each place where a reader can leave the site.

## Serve it

Run `webcraft-cli serve site.webcraft --onion`. A site with the profile needs `--onion`, and `--onion` needs the profile.
[Running a site with `serve`](serving.md) tells you about:

- the Tor setting that lets `serve` limit each circuit, and `--print-torrc`, which prints the lines to add
- the signed canary and the list of mirrors. You sign the files yourself, and `serve` shows them at `/canary.txt` and `/mirrors.txt`
- local accounts, and their codes.

In Site settings, "Canary is stale after (days)" sets when the status report says that the canary is too old. The minimum is 1 day, and
there is no maximum. You can use this setting with or without the onion profile.

Your visitors can see this too. Insert has **The operator's signed statement**. It says when you signed the canary, and if it is too
old. It also says how a person can check the file without your site. If you remove the file, the page says that no signed statement is there.

## A usual site with an onion mirror

You can publish one design as a usual site and as an onion site. The site itself does not change. A **mirror** is another version of the
site, with its own profile, its own name and its own ways to sign in. You can show an element on one version only, for example the line
"Read us over Tor".

### Make the mirror in the editor

1. Choose **Site settings › Mirrors**, and then **Add a mirror**.
2. Set its id, name, address, profile and sign-in. For the sign-in, use "the site's" or a list of its own.
   The address is where people see that version, such as `http://….onion`. For the commands below, use the id `onion` and the profile Onion.
3. To show an element on one version only, select it and find **Shown on** in Properties. There is a check box for the site and one for each
   mirror. All of them are ticked at first. Clear the box of each version that must not show the element. You cannot clear the last one, because an element must show somewhere.
4. To see one version of the page, use **Version**, next to the canvas width. It changes the canvas and the Code area. Layers still lists
   all elements, and says "not shown here" for those that this version does not have.
5. Choose **File › Export**. It asks which version to write.

If the mirror has an address, its export writes its own `sitemap.xml` for that address. With no address, it writes no `sitemap.xml`. A
mirror never lists its pages at the address of the site.

### Make the mirror with commands

1. Write the commands. `webcraft-cli schema command` describes them. `main` is the site itself.

   ```json
   [
     {"command": "addMirror", "mirror": {"id": "onion", "name": "The Ledger (onion)", "profile": "onion",
       "signIn": [{"id": "here", "kind": {"type": "local"}, "label": "Sign in here"}]}},
     {"command": "setShownOn", "path": [1, 1], "on": ["main"]},
     {"command": "setShownOn", "path": [1, 2], "on": ["onion"]}
   ]
   ```

2. Run `webcraft-cli apply site.webcraft commands.json`.

### Check and serve both

1. Run `webcraft-cli check site.webcraft`. It shows the problems of each version.
2. Serve the site: `webcraft-cli serve site.webcraft`.
3. Serve the mirror on another port: `webcraft-cli serve site.webcraft --mirror onion --onion`.

`export` and `people` also take `--mirror`.

If you give both the same `--data` folder, they share posts, orders and people. If each has its own folder, they share nothing. There is
a risk when they share: a person who breaks into the clearnet server can read what came in over Tor.

If only one version shows a thing, the files of the other versions never contain it. But the `.webcraft` file has all versions. So keep
that file as private as its most private part.

## Not possible yet

- If a site links to a clearnet app, such as n3xu5, the link sends the reader off Tor ([gap 27](../dogfood/quiet-ledger.md)).
- `serve` cannot connect one service to another at an `.onion` address.
- There is no dead-man switch. Scheduled flows run, but no node compares times or releases a held page
  ([gap 22](../dogfood/quiet-ledger.md)).
