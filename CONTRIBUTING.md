# Contributing to WebCraft

Thanks for helping. WebCraft is a visual web editor that writes plain, semantic, accessible HTML and
CSS you own. It is built to ArtCraft's house rules while the ArtCraft maintainers decide whether it
becomes one of their apps (storytold/artcraft#2220). Contributions are MIT OR Apache-2.0, like the
rest of the code.

You are welcome to work by hand, with an AI agent, or both. Whoever opens the pull request is
accountable for it: read what your agent wrote before you send it. The house rules in
[`AGENTS.md`](AGENTS.md) are ArtCraft's (from `storytold/craft-contrib`) and apply here as written,
including claiming before you build (rule 2) and keeping pull requests moving (rule 14).

## The short version

1. **Pick an open brief** from the list below, or an issue labelled `brief`.
2. **Claim it** with a comment on its issue ("I'll take this"), so two people (or two agents) don't
   build the same thing. Our own agents work from the same list and skip claimed issues.
3. **Read the rules:** [`AGENTS.md`](AGENTS.md) (the house rules, written for people and agents
   alike) and the brief itself in [`docs/gaps.md`](docs/gaps.md). The brief says what to build,
   which files to touch, the tests, and what "done" means.
4. **Run the gate** before you push: `just check` (or `cargo xtask ci`). It runs formatting, clippy
   with warnings as errors, every test, the wasm32 check of the web build's crates, and the
   catalogue records. CI runs the same thing on your pull request, through ArtCraft's shared gate
   (`storytold/craft-common-actions`); don't change CI in a feature pull request (house rule 11).
5. **Open a pull request on GitHub** that names the brief (`WC-19: ...`) and says what you checked
   by hand, if anything (the desktop window, a browser).

## Proposing your own work

[`ROADMAP.md`](ROADMAP.md) lists the open areas, each with an existing pattern to follow, and what's out of
scope. Open an issue with the **Proposal** form: it asks for exactly what a brief needs (what a person gets, the
pattern it follows, done when, dependencies and licences, accessibility). Once a maintainer accepts it, it gets
the `brief` label and you can claim it. Bugs use the **Bug** form; small, clear fixes can go straight to a
pull request.

## Pointing an agent at it

An agent needs no setup beyond a Rust toolchain (1.98 or newer, with the `wasm32-unknown-unknown`
target) and `just`. Give it something like:

> Read AGENTS.md and CONTRIBUTING.md in this repository, then implement brief WC-NN from
> docs/gaps.md exactly as written. Don't add crates the brief doesn't name. Run `just check` until it
> passes. Don't commit anything else.

The briefs are written to be finished in one run by a capable model. If a brief needs a judgment the
text doesn't settle, stop and ask on the issue rather than deciding.

## Open briefs

| Brief | What | Size | Notes |
|---|---|---|---|
| WC-18a2 | The web app on ArtCraft's host bridge (`craft-web-host`) | M | After WC-18a1, which is in progress |
| WC-19 | A Files area: the site's own files and a host's remote files | M | Brief to be written; ask on the issue |
| WC-20 | Editing text directly in the live preview | design | Needs a design before code |
| WC-21 | First run asks which AI may connect, or none (the default) | S | |

`docs/gaps.md` has every brief, done and open; the open ones are also GitHub issues.

## What review means

A maintainer reads every line before merging, and some areas get a line-by-line review by the
strongest reviewer we have: anything touching credentials or the keychain, the publishing hosts,
and the importer's parsing of untrusted files. Expect questions, and a reply within a few days.

New dependencies need a reason in the commit (house rule: check `storytold/craft-libs` first).
Nothing that phones home, no telemetry, no network access in tests except the ones already marked
`#[ignore]`.

## Where the code lives

GitHub (`n3xu5-art/webcraft`) is where pull requests land. The project also keeps a mirror at
`git.n3xu5.art/n0v4p4x/webcraft`; merged work is pushed to both.
