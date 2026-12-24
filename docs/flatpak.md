# The Flatpak

`packaging/linux/flatpak-bundle.sh` turns a release's Linux tarball into one file,
`webcraft-<version>-linux-<arch>.flatpak`, under the id `art.n3xu5.webcraft`. The `Flatpak` workflow
builds it for x86_64 and aarch64, installs it, and opens the window
(`packaging/linux/flatpak-check.sh`) whenever the packaging changes.

```sh
flatpak install --user ./webcraft-0.1.0-alpha.1-linux-x86_64.flatpak   # fetches the runtime from Flathub if it is missing
flatpak run art.n3xu5.webcraft
flatpak run --command=webcraft-cli art.n3xu5.webcraft --help
```

A [nightly](nightly.md)'s Flatpak is an app of its own, WebCraft Nightly (`art.n3xu5.webcraft.nightly`). It installs beside
a release and keeps its own settings; both see the same Documents folder.

A single file doesn't update itself. Updates need a repository to come from: Flathub, or one of our own.

## What it may do

| Permission | Why |
|---|---|
| Wayland, or X11 where there is none; shared memory | the window |
| the GPU | drawing |
| the network | publishing, checking a live site, editing text in the browser |
| the desktop's keyring | a host's password or token |
| the Documents folder | a site keeps its pictures in `images/` beside the site file |

Everything else is out of reach, the rest of the home folder included. The file dialogs reach
further through the desktop's portal: **Open a site folder** works anywhere, but a site file opened
by itself outside Documents comes without its pictures. Publishing over SFTP signs in with
your SSH keys, which the sandbox can't see: use the AppImage for that, or let the Flatpak read them
with `flatpak override --user --filesystem=~/.ssh:ro art.n3xu5.webcraft`.

## Flathub

Read on 2026-12-24 at https://docs.flathub.org/docs/for-app-authors/requirements. The bundle's
manifest can't be sent there, for two reasons:

- **No AI in the manifest.** "Flathub manifests must not contain AI-generated or AI-assisted
  content", and disclosure doesn't lift that. No agent may open the pull request, or write its
  description, commit messages or replies. A person does all of it.
- **Built from source, offline.** Their manifest compiles WebCraft from a tagged commit, with the
  crates listed by `flatpak-cargo-generator.py`. That list is a tool's output, which they allow.

The app itself may be made with AI if the submission says so: which parts, and roughly how much.
Reviewers can still refuse it for that, for its quality, or for how hard it is to maintain.

They also ask for stable software (an alpha doesn't qualify), a history of development and real
use, proof of holding `n3xu5.art` (a token at `/.well-known/org.flathub.VerifiedApps.txt`),
screenshots, and a licence that lets them pass on the icon (`ATTRIBUTION.md`: still open).
