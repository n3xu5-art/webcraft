# What WebCraft cannot do yet

WebCraft is an alpha. The first one, 0.1.0-alpha.1, came out on 2026-12-24. It is for people who make websites and like to try something early.
**Do not run an important site on it.** This page lists the large gaps. Most pages of the [guide](guide/index.md) also have a part "What it cannot
do yet" or "Not possible yet", with the small ones.

| Gap | What you can do now |
|---|---|
| **The browser version** does not work with a screen reader. It also cannot open folders, use picture files, publish or run agents | Use the desktop app |
| **Sign-in with GitHub** does not run: `webcraft-cli serve` does not start with it ([guide](guide/sign-in.md)) | Use n3xu5, Google, a different OpenID provider, or accounts of the site itself |
| **Your own nodes** (components, as WebAssembly) do not run. You can only list them, and `serve` does not start if a flow uses one ([guide](guide/backend.md)) | Use the nodes on the list. If you need one more, tell us in the [issues](https://github.com/n3xu5-art/webcraft/issues) |
| **Payments:** there is only an escrow with **test coins**, which have no value ([guide](guide/escrow.md)) | Use a link to the page of a company that takes payments |
| **What a form sends is plain text** in the database, unless its flow seals it. A person who controls the server can always read what arrives from then on ([guide](guide/sealing.md)) | Seal private data, and use a server that you trust |
| **`serve` sends no email and has no TLS.** The node `Notify` writes files for a mail program ([guide](guide/serving.md)) | Use a mail program, and a reverse proxy with TLS in front |
| **The downloads have no paid signature,** so macOS and Windows show a warning | Read [the README](../README.md#install) for the steps, and check the file |
| **No copies of your work:** WebCraft writes on your file when you save, and keeps no old version | Keep your own copies |

What comes next is in the [roadmap](../ROADMAP.md) and in the [issues](https://github.com/n3xu5-art/webcraft/issues). To say what is wrong or missing,
open an issue. For a security fault, read [`SECURITY.md`](../SECURITY.md) first.

## For the developers

The checklist of the first alpha is complete. The history of this file has it. The faults that we found when we built a large example site
are in [`dogfood/quiet-ledger.md`](dogfood/quiet-ledger.md).

These things wait for Nova: the announcement of a release anywhere, paid signatures for macOS and Windows, and a video.
