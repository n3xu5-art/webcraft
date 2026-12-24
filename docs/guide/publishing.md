# Publishing, drafts and handing over

This page shows how to put a site on a host, make a draft before anything goes live, get reviewers' notes back, and hand a site to
the person who will look after it.

## What you need

- A saved site. Drafts need the site's folder, so choose File › Save first.
- A place to publish: a folder, a server, or an account with a host. WebCraft keeps passwords and tokens in your computer's keychain.
  It never writes them into the site file.

## Connect a host

1. Choose View › Publish.
2. Choose Connect a host…, then Publish to and pick one: a folder, a server over SFTP, a WebDAV folder, an S3-style bucket, a GitHub
   Pages branch, a Forgejo or Gitea Pages branch, Netlify, n3xu5 or Cloudflare.
3. Fill in the fields. Each host asks for what it needs. Secrets go in password fields.
4. Choose Test the connection, then Connect. Save the site to keep the connection.

<!-- screenshot: the Publish area with a host connected -->

Host details… shows and changes the public address, which is where people see the site. With one, export writes `sitemap.xml`, which
lists every page anyone may see so that search engines find them. Pages behind sign-in and item pages aren't listed. Site settings ›
Sitemap turns it off. Disconnect removes the host's password and
token from the keychain. What is published stays where it is.

## Drafts and going live

1. Choose Make a draft. WebCraft writes the site to the host as a draft and shows its link. Copy link copies it.
2. For most hosts, the link has a random name in it, and anyone who has the link can see the draft. On a host that can't do that, a
   draft's folder is named only by its number, so anyone who can reach the folder can see it. WebCraft says which.
3. Look at the draft. When it is right, find it under Versions and choose Make live. A confirmation names exactly what will happen.
   It starts on Cancel, so a stray Enter does nothing.
4. To go back, pick an earlier version that was live and choose Put back. The version that is live now is kept.

On n3xu5, an owner approves going live. WebCraft opens a page in your browser where an owner makes it live, and it looks every few
seconds for the answer.

Only a person can make a draft live or put a version back. No menu item, shortcut, command or agent tool does it.

## Review notes

A review draft is a draft with a layer that lets a reader leave notes: fill in blanks, answer questions, comment on a section,
and add pictures.

1. Choose File › Export…, then Review draft, and Next.
2. Optionally set where notes are sent, where files are put, and a shared word. The shared word is a door, not a lock: it is written
   in the page, so it keeps a draft out of the way, not private. Left empty, the draft saves the notes as a file to email.
3. When a reader's notes arrive, choose File › Open Notes… (or Open Notes Folder…).
4. Open View › Notes. Each note says what accepting it will do. Choose Accept to apply it, as an ordinary change you can undo, or
   Dismiss to put it away. Nothing is applied on its own.

Placing blanks, questions, comment buttons and picture slots on a page is done today with an [agent](agents.md) or the
[command line](command-line.md), not from Properties.

## Hand a site over

1. In Properties, pick a part of the page. Under Who may change this, choose Anyone, Words and pictures only, or Locked. Keep
   Include everything inside it ticked, so a locked section stays locked all the way down. Colours have the same choice in Site
   settings.
2. Choose Site › Hand over…. The dialog lists what stays changeable and what is locked. Fill in Who to ask, and a note to the person
   who keeps the site.
3. Choose Hand over. WebCraft writes `SITE-GUIDE.md` beside the site file. It needs a saved site.
4. The person opens the site. View › Simple mode turns on by itself for a handed-over site. It shows pages, the canvas, words and
   pictures, and Publish, and hides layout and code.

Site › Take back the design asks first, then makes everything changeable again.

[Keeping your site up with Claude](../guides/claude-desktop.md) is the page to give the person who looks after it.

## Not yet

- A file a reader's note says is on the host can't be fetched from there yet. Only files inside the note are read.
- Release builds of WebCraft are not published yet ([`docs/alpha.md`](../alpha.md), section 4).
