# Publishing, drafts and handing over

On this page, you learn to put a site on a host. You also make a draft before people can see it, get notes from readers, and give the site to
another person.

You need these:

- A saved site. A draft needs the folder of the site, so select File › Save first.
- A place for the site: a folder, a server, or an account with a host.

WebCraft keeps passwords and tokens in the keychain of your computer. It never writes them into the site file.

## Connect a host

1. Select View › Publish.
2. Select Connect a host…. In Publish to, select one:
   - a folder
   - a server with SFTP, a WebDAV folder, or a bucket with the S3 protocol
   - a branch for GitHub Pages, or for the Pages of Forgejo or Gitea
   - Netlify, n3xu5 or Cloudflare
3. Fill in the fields. Each host asks only for what it needs.
4. Select Test the connection, then Connect. For n3xu5, the button is Sign in with n3xu5.
5. Save the site, to keep the connection.

**Host details…** shows the public address, where people see the site. You can change it there. If there is one, the export writes `sitemap.xml`, so that
search engines find your pages. It lists only the pages that all people can see. It does not list pages with sign-in or the pages of single rows. To
turn it off, use Site settings › Sitemap.

**Disconnect** removes the password and the token of the host from the keychain. The published site stays there.

## Drafts, and the live site

1. Select Make a draft. WebCraft writes the site to the host as a draft and shows its link. Copy link copies it.
2. Look at the draft.
3. If it is correct, find it below Versions, and select Make live. WebCraft asks you, and says exactly what it will do. Cancel is selected first,
   so Enter by accident does nothing.

**Who can see a draft?** On most hosts, the link has a random name in it, and each person with the link can see the draft. Some hosts cannot do that. There, the
folder of the draft has only a number, so each person who can open the folder can see it. WebCraft tells you which of the two it is.

**To go back,** select an old version that was live, and select Put back. WebCraft keeps the version that is live now.

**On n3xu5,** an owner must agree. WebCraft opens a page in your browser where an owner makes the site live. It asks for the answer again and again, after
some seconds.

Only a person can make a draft live, or put a version back. No menu item, shortcut, command or agent tool does it.

## Notes from readers

A review draft is a draft on which a reader can write notes. They can fill in blanks, answer questions, write about a section, and add pictures.

1. Select File › Export…, then Review draft, and Next.
2. If you want, set where the notes go, where the files go, and a shared word. If you do not say where the notes go, the draft saves them as a file, which
   the reader sends to you by mail.
3. When the notes arrive, select File › Open Notes…, or Open Notes Folder….
4. Open View › Notes. Each note says what happens if you accept it. Select Accept to do it. You can undo it, as each change. Select Dismiss to put
   the note away. Nothing changes without you.

**The shared word does not make a draft private.** It is written in the page. It only stops people who come by accident.

To put blanks, questions, comment buttons and places for pictures on a page, use an [agent](agents.md) or the [command line](command-line.md). Properties
cannot do it yet.

## Give the site to another person

1. In Properties, select a part of the page. In "Who may change this", select Anyone, Words and pictures only, or Locked.
2. Keep the tick at "Include everything inside it". Then all parts of a locked section are locked. The colors have the same setting, in Site settings.
3. Select Site › Hand over…. It lists what the person can change and what is locked. Fill in "Who to ask", and write a note to the person.
4. Select Hand over. WebCraft writes `SITE-GUIDE.md` beside the site file. The site must be saved.

When the person opens the site, View › Simple mode is on. It shows the pages, the canvas, words and pictures, and Publish. It hides layout and code.

To change everything again yourself, select Site › Take back the design. WebCraft asks you first.

Give the person the page [Keeping your site up with Claude](../guides/claude-desktop.md).

## What it cannot do yet

- A note can say that a file is on the host. WebCraft cannot get that file. It reads only files that are in the note.
