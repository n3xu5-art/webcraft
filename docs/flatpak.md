# The Flatpak

A Flatpak is one file that runs on most kinds of Linux, in a sandbox. `packaging/linux/flatpak-bundle.sh` makes it from the Linux tarball of a
release: `webcraft-<version>-linux-<arch>.flatpak`, with the id `art.n3xu5.webcraft`. When the packaging changes, the workflow `Flatpak` builds
it for x86_64 and aarch64, installs it and opens the window (`packaging/linux/flatpak-check.sh`).

```sh
flatpak install --user ./webcraft-<version>-linux-x86_64.flatpak   # gets the runtime from Flathub if it is not there
flatpak run art.n3xu5.webcraft
flatpak run --command=webcraft-cli art.n3xu5.webcraft --help
```

The Flatpak of a [nightly](nightly.md) is an app of its own: WebCraft Nightly (`art.n3xu5.webcraft.nightly`). You can install it beside a
release, and it keeps its own settings. Both see the same folder Documents.

A single file does not update itself. Updates must come from a repository: Flathub, or one of our own.

## What it can do

| Permission | Why |
|---|---|
| Wayland, or X11 if there is no Wayland, and shared memory | the window |
| the graphics card | drawing |
| the network | to publish, to check a live site, and to edit text in the browser |
| the keyring of the desktop | the password or token of a host |
| the folder Documents | a site keeps its pictures in `images/`, beside the site file |

It can reach nothing else, also not the other parts of your home folder. The file dialogs can reach more, through the portal of the desktop:

- **Open a site folder** works in each place.
- If you open only a site file outside Documents, it comes without its pictures.

To publish with SFTP, WebCraft needs your SSH keys, and the sandbox cannot see them. Use the AppImage for that. Or let the Flatpak read them:
`flatpak override --user --filesystem=~/.ssh:ro art.n3xu5.webcraft`. For a nightly, use `art.n3xu5.webcraft.nightly` there.

## Flathub

We read [their requirements](https://docs.flathub.org/docs/for-app-authors/requirements) on 2026-12-24. We cannot send the manifest of our
Flatpak there, for two reasons:

- **No AI in the manifest.** "Flathub manifests must not contain AI-generated or AI-assisted content". This stays true if you tell them about
  the AI. No agent can open the pull request, or write its description, its commit messages or its replies. A person does all of it.
- **They build from source, with no network.** Their manifest builds WebCraft from a commit with a tag. It has a list of the crates from
  `flatpak-cargo-generator.py`. A program makes that list, and they permit this.

AI can help to make the app itself, if we say so: which parts, and about how much. The reviewers can still refuse the app for that, for its
quality, or because it is difficult to maintain.

They also ask for:

- stable software (an alpha is not enough), a history of development, and people who use it
- a proof that we own `n3xu5.art` (a token at `/.well-known/org.flathub.VerifiedApps.txt`)
- screenshots
- a license that lets them distribute the icon. This is still open (`ATTRIBUTION.md`).
