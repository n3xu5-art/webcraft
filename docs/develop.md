# Build, test, change and release WebCraft

**Nova, 2026-12-30:** *"Documentation should always be sufficient for developers/operators to iterate without AI"*.

AI agents wrote most of this code, but you do not need one. This page starts with an empty computer and ends with a release.
[`code.md`](code.md) tells how the code is divided and why. To use WebCraft, read [the guide](guide/index.md).

We tested the steps on a clean Ubuntu 24.04 on 2026-12-30.

## 1. Set up the computer

You need 8 GB of memory and 40 GB of free disk. On macOS and Windows, you need [Rust](https://rustup.rs), Git and a C
compiler. On macOS, this is the Xcode Command Line Tools. On Windows, it is the Visual Studio C++ Build Tools. We did not test these two.

1. On Ubuntu or Debian, install the system packages:

   ```sh
   sudo apt update
   sudo apt install -y build-essential pkg-config git curl rustup \
     libxkbcommon-dev libwayland-dev libx11-dev libxrandr-dev libxi-dev libgl1-mesa-dev libgtk-3-dev libdbus-1-dev
   ```

   The packages with `-dev` in their name are for the window of the editor. In one test, the checks passed without them.

   If your system has no `rustup` package, get it from [rustup.rs](https://rustup.rs).

2. Install Rust, and the part that builds for browsers:

   ```sh
   rustup default stable
   rustup target add wasm32-unknown-unknown
   ```

   WebCraft needs Rust 1.98 or newer.

3. Get the code:

   ```sh
   git clone https://github.com/n3xu5-art/webcraft
   cd webcraft
   ```

## 2. Run it

| Program | Command |
|---|---|
| The editor | `cargo run --release -p webcraft` |
| The command line | `cargo run -p webcraft-cli -- --help` |
| A site with its backend | `cargo run -p webcraft-cli -- serve samples/blog/blog.webcraft` |
| The app for the offline computer | `cargo run --release -p webcraft-offline-app` |

The first build takes some minutes. `serve` shows the address of the site. It keeps its data in the folder `webcraft-data`, in the
folder where you run the command. To keep your copy of the repository clean, use another folder: `--data /tmp/blog`.

**The browser version** needs [Trunk](https://trunkrs.dev): `cargo install --locked trunk`. Then, in the folder `apps/webcraft-web`, run
`trunk serve` and open the address that it shows.

## 3. Run the checks

```sh
cargo xtask ci
```

This is the gate. GitHub runs the same command on each pull request. It does these steps:

1. It checks the format. `cargo fmt --all` corrects it.
2. It runs clippy. Each warning is an error.
3. It runs all tests.
4. It checks that the parts of the browser version build for a browser.
5. It checks that the offline app has no network code, and that nothing on a server can decrypt.
6. It checks the records of the weekly cycle ([`cycle.md`](cycle.md)) and of the rated parts (`catalogue/`).

The full run takes a long time on a small computer. While you work, run the tests of one part:

```sh
cargo test -p webcraft-export
cargo test -p webcraft-export --test check
```

**Tests that compare with a file.** The folder `crates/export/tests/golden/` has the exact HTML and CSS that WebCraft must write. If you
change the output on purpose, write the files again and read the difference:

```sh
WEBCRAFT_BLESS=1 cargo test -p webcraft-export
git diff crates/export/tests/golden
```

The same works for `webcraft-edit` and for the schemas of `webcraft-mcp`. Never write them again only to make a test pass.

## 4. Make a change

1. Look at the open issues and pull requests. If nobody works on it, write in the issue that you do.
2. Make a branch: `git switch -c my-change`.
3. Write a test that fails without your change. [`code.md`](code.md) has an example.
4. Change the code until the test passes.
5. Change the page of the guide that describes this function. If people see the change, add it to `CHANGELOG.md`, below "Unreleased".
6. Run `cargo xtask ci`, or let GitHub do it.
7. Push, and open a pull request. If you are not a maintainer, you cannot push to our repository. Make a fork on GitHub first, and push
   to that. The description has a form. Two of its lines have a fixed format, and a check reads them:
   - `Cycle:` with `nigredo` (new work), `albedo` (criticism and corrections), `rubedo` (other people use it), `exit` or `upkeep`
     (maintenance). If you do not know, write `upkeep`.
   - `Deploy review:` with the risk for a release, or `nothing to weigh`.
8. Merge only when all checks of the last commit are green. A maintainer merges.

Changes to sealing (`crates/seal`, `crates/offline`), to sign-in, to passwords and tokens, and to code that reads files from strangers need a
second person who knows the subject.

[`../AGENTS.md`](../AGENTS.md) has all rules. Its first part belongs to the ArtCraft project and is the same in all their apps. It applies to
people too.

## 5. Make a release

GitHub makes all downloads: for Linux, macOS and Windows, a Flatpak, and the browser version. The workflow is
`.github/workflows/release.yml`.

**Nightly versions** come without help, each night when `main` changed. [`nightly.md`](nightly.md) tells how.

**A version with a number:**

1. Choose the number. Until 1.0, a new minor or alpha number can change the site file or the command line. The changelog must then say how.
2. Set it. This also changes `Cargo.lock`:

   ```sh
   cargo xtask version set 0.1.0-alpha.3
   ```

3. In `CHANGELOG.md`, put the number and the date in place of "Unreleased". Write the page for the release, with the
   last one as an example. Its name must be exact, for example `docs/releases/0.1.0-alpha.3.md`. If not, the release stops at its end.
4. Merge this as a pull request.
5. On GitHub, open **Actions**, select **Release**, press **Run workflow**, select `main` and tick `draft`. This takes about 75 minutes. It
   runs all tests, builds each download, and opens each one on a clean computer.
6. Open **Releases** and look at the draft. Download the file for your system and try it.
7. Press **Publish release**. Only a person does this step.

**The browser version on GitHub Pages** comes from the newest nightly. [`../packaging/web/HOSTING.md`](../packaging/web/HOSTING.md) tells how to turn it on
and off.

## 6. When something fails

| What you see | Cause | What to do |
|---|---|---|
| `pkg-config` or `gtk` or `xkbcommon` in an error | The system does not have one of the packages | Do step 1 of §1 again |
| `can't find crate for core` with `wasm32` | The part for browsers is not installed | `rustup target add wasm32-unknown-unknown` |
| A golden test fails | The output changed | Read the difference. If it is correct, write the files again (§3) |
| `git-sources` fails on GitHub | A library comes from a Git address that is not `github.com/storytold`, or `Cargo.lock` is old | Run `cargo check` and commit `Cargo.lock`. Use only libraries from crates.io or `storytold` |
| `house-rules` fails | Somebody changed the first part of `AGENTS.md` | Put it back. That text changes only in `storytold/craft-contrib` |
| `description` fails | The two lines of the pull request are not correct | §4, step 7 |
| A test of the window fails only on your computer | It needs fonts or a graphics driver | Look if it passes on GitHub. If it does, tell us in an issue |
| `Mac check` is red and has no steps | GitHub had no free Mac | Nothing. The workflow tries again, 3 times. If it is a draft of a release, the release then fails: run the failed jobs again later |
