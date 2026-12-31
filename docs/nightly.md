# Nightly builds

Until the beta, GitHub builds the newest code each night. It publishes this as a pre-release with the name "WebCraft nightly" on
[the releases page](https://github.com/n3xu5-art/webcraft/releases). There is no nightly if `main` did not change, or if a test or a build
fails. We keep the newest 14.

<!-- notes -->
## Before you use one

- **Work on copies of your site files.** When you save, WebCraft replaces the content of the file, and keeps no copy of the old content. It saves nothing before
  you press save.
- **You can lose work if you go back to an older version.** A nightly can add something new to the site file. An older version then refuses the
  file. Or it opens the file without the part that it does not know. When you save, that part is gone, and nothing tells you. Keep a copy from
  before the nightly, and open only that copy in the older version.
- **It uses the same settings as each other WebCraft on the computer:** recent files, preferences, and your answer about AI agents. Only the
  Flatpak keeps its own settings.
- **Do not run a live site on a nightly.**

## Install and update

A nightly never updates itself. Download the newer one, and put it in the place of the old one:

- **Windows:** unzip the new one and delete the old folder. Your site files are not in that folder, unless you put them there.
- **Mac:** drag it to Applications and press Replace. It takes the place of the alpha. macOS asks you about it again, as it did the first time.
- **Linux:** replace the AppImage, or let an update tool for AppImages get only the parts that changed. The Flatpak is an app of its own,
  WebCraft Nightly. It takes the place of the last nightly, and stays beside the alpha.

Help › About WebCraft shows which version you have, and `webcraft-cli --version` shows it too. These builds have no signature, and the alpha has
none too. `SHA256SUMS.txt` has the checksum of each file. `gh attestation verify <file> -R n3xu5-art/webcraft` shows that this repository
built it.
<!-- /notes -->

## How we make it

The workflow `Release` (`.github/workflows/release.yml`) does it each night. A person can also start it, with `nightly` ticked.

1. `packaging/nightly-pick.sh` decides if there is something to build.
2. The tests of CI run on that commit.
3. `packaging/nightly-version.sh` gives the version, for example `0.1.0-nightly.20261225`.
4. The workflow builds each download and opens it on a clean computer.
5. `packaging/nightly.sh` publishes all of them, and deletes those after the fourteenth.

If a test or a build fails, or if a download does not open, nothing goes out. The last nightly then stays the newest.

**Sometimes one check does not run:** to open the Mac download on Apple silicon. Sometimes GitHub has no such computer free. The workflow asks up to 3
times. If it gets none, the nightly still goes out, and its notes say so. The same download was opened on an Intel Mac. If it gets a computer and
the download does not open, the nightly stops.

**The time:** the workflow asks GitHub for two starts each night, at 01:17 and 07:17 UTC. In December 2026, GitHub started them 7 to 11 hours
late. The second start does nothing if the first one published and `main` did not change after that. If the first one failed, the second one tries
again.

**To stop the nightlies,** remove `schedule` from the file of the workflow.
