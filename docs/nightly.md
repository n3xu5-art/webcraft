# Nightly builds

Until the beta, the newest code is built every night and published as a pre-release named "WebCraft nightly" on
[the releases page](https://github.com/n3xu5-art/webcraft/releases). A night is skipped when nothing changed on `main`, or when a test
or a build of it fails. The newest 14 are kept.

<!-- notes -->
## Before you use one

- **Work on copies of your site files.** Saving writes over the file, WebCraft keeps no backup, and nothing is saved until you save.
- **Going back can lose work.** A nightly may add something new to the site file. An older build either refuses that file, or opens it,
  leaves out the part it doesn't know and drops it for good when you save, without telling you. Keep a copy from before you moved to a
  nightly, and open only that copy in the older build.
- **It shares its settings with any other WebCraft on the machine:** recent files, preferences and the answer about AI agents. The
  Flatpak doesn't: it keeps its own.
- **Don't run a live site on one.**

## Installing and updating

A nightly never updates by itself. To move to a newer one, download it and replace the old one:

- **Windows:** unzip the new one, and delete the old folder. Your site files aren't in it unless you put them there.
- **Mac:** drag it to Applications and choose Replace. It takes the place of the alpha, and macOS asks about it again, as it did the first
  time.
- **Linux:** replace the AppImage, or let an AppImage update tool fetch only what changed. The Flatpak is an app of its own,
  WebCraft Nightly: it installs over the last nightly, and beside the alpha.

Help › About WebCraft says which one you have, as `webcraft-cli --version` does. These builds are unsigned, as the alpha is. `SHA256SUMS.txt` lists each
file's checksum, and `gh attestation verify <file> -R n3xu5-art/webcraft` shows that this repository built it.
<!-- /notes -->

## How it's made

The Release workflow (`.github/workflows/release.yml`) does it each night, and by hand with `nightly` ticked. `packaging/nightly-pick.sh`
decides whether there is one to make, the tests of CI run on that commit, `packaging/nightly-version.sh` gives the build its version (`0.1.0-nightly.20261225`), and
`packaging/nightly.sh` publishes it and deletes the ones past the fourteenth. It is all of the downloads or none: if a test fails, or one doesn't build or
doesn't open, the last nightly stays the newest. One check may be missing: opening the Mac download on Apple silicon. GitHub sometimes has no
such machine free, so the workflow asks up to 3 times. If no request gets a machine, the nightly still goes out. The notes say so, and the
same download was opened on an Intel Mac. If a machine gets the Mac download and cannot open it, the nightly stops.

The workflow asks GitHub for two starts each night, at 01:17 and 07:17 UTC. GitHub starts them hours late: 7 to 11 hours in December 2026. The
second start does nothing if `main` did not change after the first one published. If the first one failed, the second one tries again.

To stop them, turn the Release workflow's schedule off: remove `schedule` from that file.
