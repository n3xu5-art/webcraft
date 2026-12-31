# Put WebCraft on a web server

`webcraft-web-<version>.zip` (made by `packaging/web/package.sh`) has a static site in the folder `webcraft-web-<version>/`:

| File | What it is |
|---|---|
| `index.html` | The page. All its addresses are relative |
| `webcraft-web-<hash>.js` | The connection between the page and the app. `wasm-bindgen` makes it |
| `webcraft-web-<hash>_bg.wasm` | The app |
| `_headers`, `.htaccess` | Examples of header rules, for Netlify, Cloudflare Pages and Apache |
| `LICENSE-MIT`, `LICENSE-APACHE`, `ATTRIBUTION.md` | The licenses, and who made the assets |
| `SHA256SUMS.txt` | The SHA-256 of each other file (`sha256sum -c SHA256SUMS.txt`) |

Copy the content of the folder to a server for static files. No program runs on the server, and we wrote no JavaScript by hand: `wasm-bindgen`
makes it from the Rust code in `apps/webcraft-web`. The editor runs only on the device of the visitor. The browser needs WebGPU or WebGL2,
which each current browser has.

The fonts are those of egui (Ubuntu-Light, Hack, Noto Emoji and the icon font). They are in the `.wasm` file, with the SIL Open Font License 1.1
or the Ubuntu Font Licence 1.0.

## What the browser version can do

It opens and saves `.webcraft` files. It can do all that the editor does with a site in memory: design, undo, the code view, problems and the
preview. It cannot do what needs the files, the keychain or the network of a computer:

- **Folders.** You cannot open a site folder, export into a folder, or write a draft for review or the site guide. The editor says that this
  is not available here. Open the folder in the desktop app and save it as a `.webcraft` file.
- **Pictures.** You cannot choose or save a picture file.
- **Publishing.** The Publish area says that it is not available here.
- **Agents.** The channel for AI agents does not open.
- **Screen readers.** This version is a preview. A person with a screen reader cannot use it yet, because egui draws all of it on one `<canvas>`, and
  gives the browser no accessibility tree (`docs/upstream/egui-web-accesskit.md`). `index.html` says so above the canvas, in real text, each time.
  A person can close this notice for that visit. **Keep the notice when you host the editor,** and tell people with a screen reader about the
  desktop app.
- **Settings.** The browser keeps the sizes of the areas, the language and simple mode (`localStorage`). It keeps no recent files, and no copy of a
  site.

**Changes that are not saved.** File, New and File, Open ask first, in a dialog of the editor. The answers are "Save", "Don't save" and "Cancel".
Save is the default: it gives the site to the host page, or downloads it. Esc is Cancel. With no host page, the browser also asks before the page
closes, if there are changes that are not saved or words in a field. A phone can close a page and not ask.

## Alone on a page

Open the page and use File, Open. The browser then asks for a `.webcraft` file. Save and Save As download the file. It goes to the folder for
downloads, because a browser cannot ask where to put it.

## In a page of your own (host mode)

A page can give files to WebCraft and get what a person saves. All Craft apps for the web do this in the same way
([`craft-web-host`](https://github.com/storytold/craft-libs/tree/main/crates/web-host), version `"1"` of the contract). There are two ways to turn it on,
with the same messages:

- **`?host=parent`** in the address of an iframe (`.../webcraft/?host=parent`). The page around it talks to the app with `postMessage`. The two
  must have the **same origin**. With a different origin, or with no iframe, you get the normal editor. The reason: messages to a different origin do
  not arrive, and saved work would be lost.
- **`data-host="page"`** on the canvas, with exactly this value, for a page that loads the app into itself. The messages are DOM
  `CustomEvent`s on the canvas. The canvas keeps the id `webcraft_canvas`.

| Message | Direction | Fields |
|---|---|---|
| `webcraft:ready` | app to page | `version`, `appVersion`, `file`. The app listens now. Send a site |
| `webcraft:open` | page to app | `name`, `bytes` (an `ArrayBuffer` or a `Uint8Array`). The app opens the site in the place of the open one, **and does not ask about changes that are not saved**. Look at `dirty` before you send it. If it is larger than 64 MiB, or a `File`, the answer is `webcraft:failed` |
| `webcraft:save` | app to page | `name`, `bytes` (an `ArrayBuffer`, transferred), `saveAs`, `id`. The page stores the file |
| `webcraft:saved` | page to app | `id`. The page stored the save with this `id` |
| `webcraft:dirty` | app to page | `dirty`. There are changes that are not saved, or there are none now |
| `webcraft:failed` | app to page | `error`. The app could not start, or could not use what the page sent |

- **Add your listeners before `init`.** The app sends `webcraft:ready` while `init` still runs. `apps/webcraft-web/test/index.html` in the source is a
  small page that does this.
- Each save has an `id` (`save-1`, `save-2` and more). `webcraft:dirty` stays `true` until the page answers `webcraft:saved` with that `id`. So a page
  can use `dirty` to ask before a person leaves. But `dirty` does not include words that a person still types in a field. If a page never answers, the site stays "not saved" for that page. The editor itself
  shows the site as saved when it sends the save.
- `saveAs` is `true` if the person chose a name (Save As), and `false` for Save.
- File, Open in the menu says that the page around the editor opens the files. The app has no message to ask for one.
- **Trust.** With `data-host="page"`, each script on the page can control the app. Use it only on a page that you control. The app does not trust the
  files from a page. It checks their size before it copies them, and reads a site with the same limits as a file from the disk.
- **Phones.** The page becomes smaller when the keyboard of the phone opens. A frame does not get this signal. So the page around it must make the
  frame smaller (`window.visualViewport`). The editor sees only the size of its own frame. A frame of a tablet with less than 480 px gets the layout
  for a phone, and the frame of a phone keeps all its bars.

## How it draws

WebCraft uses WebGPU if the browser has it, and WebGL2 if not. `?webgl` in the address always uses WebGL2. This helps if a driver for WebGPU has
faults, and in browsers without a window.

## The settings of the server

- **Types:** send `.wasm` as `application/wasm` and `.js` as `text/javascript`. nginx needs `application/wasm wasm;` in `mime.types`.
- **Compression:** gzip or Brotli for `.wasm`, `.js` and `.html`.
- **Cache:** `Cache-Control: public, max-age=31536000, immutable` for the `.wasm` and `.js` files with a hash, and `no-cache` for `index.html`.
- **HTTPS:** WebGPU and the clipboard need `https://` or `http://localhost`.
- **File size:** some hosts refuse a file larger than 25 MiB, for example Cloudflare Pages. `package.sh` fails if the `.wasm` file is larger than
  24 MiB.
- **Frames:** do not send `X-Frame-Options: DENY`, or a `frame-ancestors` rule without the page around the editor. An iframe with `sandbox` needs
  `sandbox="allow-scripts allow-same-origin"`.
- WebCraft does not use `SharedArrayBuffer`, so it needs no headers for cross-origin isolation.

You can put it at any address: at the start of a domain, in a folder or in a bucket. To try it on your computer, run
`python3 -m http.server 8772` in the folder and open http://localhost:8772/.

## On GitHub Pages

`.github/workflows/web-page.yml` puts the browser version of the newest nightly at `https://n3xu5-art.github.io/webcraft/`. It publishes only while GitHub
Pages is on for the repository. Nova turned it on, on 2026-12-30. Only the owner of the repository can do this: a merge or a push cannot.

- **To turn it on:** go to Settings, Pages, and set **Source** to GitHub Actions. If the workflow **Web page** is off in Actions, turn it on. Then go to
  Actions, **Web page**, and press **Run workflow**. If nobody does this, the next nightly publishes the page. Each nightly after that replaces it.
- **To take it away,** do both steps:
  1. Go to Settings, Pages, the menu beside "Your site is live at", and press **Unpublish site**.
  2. On the same page, set **Source** to Deploy from a branch, and the branch to **None**. Without this step, the next run of `Release` publishes the
     page again, also if that run finds nothing new.

  To be sure, turn off the workflow **Web page** in Actions too.
- **What it publishes:** `packaging/web/page.sh` takes the web zip of the newest release. It makes sure that `Release` built it on `main`
  (`gh attestation verify`). It also makes sure that the page says what the browser version cannot do. It keeps the files of the release before, because a
  browser can keep the old `index.html` for ten minutes.
- **What GitHub sees:** GitHub records the IP address of each visitor, for security ([What is GitHub
  Pages?](https://docs.github.com/en/pages/getting-started-with-github-pages/what-is-github-pages)). The editor sends nothing.
- **What is different there:** GitHub Pages does not use `_headers`. So a browser asks for the files again after ten minutes.
- **A limit:** GitHub asks for less than 100 GB of traffic in a month. The first visit of a person loads about 23 MB, before compression.
