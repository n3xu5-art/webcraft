# Help with WebCraft

Thank you for your help. WebCraft is a visual web editor. It writes plain, accessible HTML and CSS that belong to you. It follows the house
rules of ArtCraft while the ArtCraft maintainers decide if it becomes one of their apps (storytold/artcraft#2220).

You can work by hand, with an AI agent, or both. The person who opens a pull request is responsible for it. So read what your agent wrote
before you send it. Your work gets the license of the code: MIT OR Apache-2.0.

We also want to apply for a program that gives free AI tools to open source projects, and it looks at how many people contribute. That is
not a reason to send a change that is not useful.

## The short version

Is this your first change? Read [Your first change](docs/first-change.md).

1. **Select an issue** with the label [`good first issue`](https://github.com/n3xu5-art/webcraft/labels/good%20first%20issue) or
   [`help wanted`](https://github.com/n3xu5-art/webcraft/labels/help%20wanted). The label
   [`no code`](https://github.com/n3xu5-art/webcraft/labels/no%20code) shows the ones that need no programming.
2. **Say that you do it,** in a comment on the issue ("I'll take this"). Then two people do not do the same work. Our own agents use the same
   list, and leave these issues alone.
3. **Read the rules** in [`AGENTS.md`](AGENTS.md). They are for people and for agents. Read the brief too, in [`docs/gaps.md`](docs/gaps.md) or in
   the issue. It says what to build, which files to change, which tests to write, and when the work is complete.
4. **Set up your computer** and make the change: [`docs/develop.md`](docs/develop.md). [`docs/code.md`](docs/code.md) tells where the code is.
5. **Run the gate** before you push: `cargo xtask ci`, or `just check`, which is the same. GitHub runs it too.
6. **Open a pull request.** Put the name of the brief in the title (`WC-19: …`). Say what you tried by hand, for example the desktop window
   or a browser.

Do not change the checks on GitHub (`.github/`) in a pull request that also changes something else. This is shared rule 17.

## A change also changes its document

**Nova, 2026-12-30:** *"Documentation should always be sufficient for developers/operators to iterate without AI"*.

If your pull request changes how something works, change the document about it in the same pull request. If there is no document, write
a short one. Write what it does, how to use it, and why you made it in this way. Test the commands in it.

Write in simple English: short sentences, usual words, one word for one thing. The rules and the word list are in n3xu5's
[`docs/ENGLISH.md`](https://github.com/n3xu5-art/n3xu5-rs/blob/main/docs/ENGLISH.md). Is English not your first language? Write as you can. We correct
the text with you.

## Your own idea

[`ROADMAP.md`](ROADMAP.md) lists the open subjects, with an example to follow for each one, and what we will not do. To propose something, open an
issue with the **Proposal** form. It asks what a person gets, which example it follows, when it is complete, which libraries it needs, and
how it stays accessible. When a maintainer accepts it, it gets the label `brief`, and you can start.

**If a fault is about security, do not open an issue.** Read [`SECURITY.md`](SECURITY.md). For each other fault, use the **Bug** form. For a small and clear correction, open a pull request immediately.

## With an AI agent

An agent needs the same computer as you do. Tell it something like this:

> Read AGENTS.md and CONTRIBUTING.md in this repository, then implement brief WC-NN from
> docs/gaps.md exactly as written. Don't add crates the brief doesn't name. Run `cargo xtask ci` until it
> passes. Don't commit anything else.

If the brief does not answer a question, the agent must stop and ask in the issue. It must not decide.

## The review

An agent of the project reads each line, and Nova decides what goes in. These parts get a second, slower review: passwords and tokens,
the hosts for publishing, and the import of files from strangers. Expect questions. You get an answer in a few days.

- A new library needs a reason in the commit, and a license that ArtCraft permits (`standards/licences.md` in `storytold/craft-contrib`). Look in
  `storytold/craft-libs` first.
- WebCraft sends no data home and counts nothing.
- Tests do not use the network. The exceptions have the mark `#[ignore]`.

## Where the code is

Pull requests go to GitHub (`n3xu5-art/webcraft`). There is a copy at `git.n3xu5.art/n0v4p4x/webcraft`, which gets the merged work.
