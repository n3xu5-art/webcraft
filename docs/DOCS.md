# All documents, and what we do with each one

Nova wants all documents in simple English. The rules, the word list and the check are in n3xu5's
[`docs/ENGLISH.md`](https://github.com/n3xu5-art/n3xu5-rs/blob/main/docs/ENGLISH.md). There are too many documents for one
week. This list has one decision for each document, and puts the documents that most people read first.

When you finish a document, write the date in its "State" cell in the same pull request. If you add a document, write it in
simple English. It then needs no line here.

**How to do one.** Read the old text and find its facts. Check each fact against the code. Write the new text, then
run the check on the full file. A second reader compares the meaning of old and new before the merge.

| Decision | Meaning | Documents | Words on 2026-12-30 |
|---|---|---|---|
| Rewrite | The same facts in simple English | 29 | 32,328 |
| Shorten | Remove what is not true or not necessary, then rewrite | 8 | 177,606 |
| Nova says yes first | Nothing changes before Nova says yes to the exact words | 1 | 405 |
| Already simple | Only small corrections | 2 | 2,026 |
| Record | It tells what occurred. It does not change | 9 | 11,723 |
| Not our text | Another project, a program or a test needs it as it is | 23 | 3,033 |

## Group 1: for users and new helpers

| Document | Words | Decision | Note | State |
|---|---|---|---|---|
| `CONTRIBUTING.md` | 682 | rewrite | also the list of open briefs, which is old | 2026-12-31 |
| `README.md` | 1,102 | rewrite |  | 2026-12-31 |
| `ROADMAP.md` | 1,583 | shorten |  | 2026-12-31 |
| `docs/alpha.md` | 1,038 | shorten | the first alpha is out: keep only what is open | 2026-12-31 |
| `docs/flatpak.md` | 416 | rewrite |  | 2026-12-31 |
| `docs/guide/agents.md` | 892 | rewrite |  | 2026-12-31 |
| `docs/guide/backend.md` | 1,025 | rewrite |  | 2026-12-31 |
| `docs/guide/command-line.md` | 1,132 | rewrite |  | 2026-12-31 |
| `docs/guide/escrow.md` | 1,043 | rewrite |  | 2026-12-31 |
| `docs/guide/exporting.md` | 1,755 | rewrite |  | 2026-12-31 |
| `docs/guide/forms.md` | 871 | rewrite |  | 2026-12-31 |
| `docs/guide/getting-started.md` | 723 | rewrite |  | 2026-12-31 |
| `docs/guide/index.md` | 279 | rewrite |  | 2026-12-31 |
| `docs/guide/onion.md` | 870 | rewrite |  | 2026-12-31 |
| `docs/guide/pages-and-canvas.md` | 2,685 | rewrite |  | 2026-12-31 |
| `docs/guide/publishing.md` | 800 | rewrite |  | 2026-12-31 |
| `docs/guide/sealing.md` | 1,250 | rewrite | new: from `serving.md` | 2026-12-31 |
| `docs/guide/services.md` | 1,280 | rewrite | new: from `serving.md` | 2026-12-31 |
| `docs/guide/serving.md` | 1,750 | shorten | sealing, services, data pages and rows are pages of their own now | 2026-12-31 |
| `docs/guide/data-pages.md` | 2,200 | rewrite | new: from `serving.md` | 2026-12-31 |
| `docs/guide/rows.md` | 900 | rewrite | new: from `serving.md` | 2026-12-31 |
| `docs/guide/sign-in.md` | 1,088 | rewrite |  | 2026-12-31 |
| `docs/guide/styles.md` | 536 | rewrite |  | 2026-12-31 |
| `docs/guide/translating.md` | 777 | rewrite |  | 2026-12-31 |
| `docs/guides/claude-desktop.md` | 788 | rewrite |  | 2026-12-31 |
| `docs/nightly.md` | 538 | rewrite |  | 2026-12-31 |
| `docs/status.md` | 2,672 | rewrite | for people who run a server | 2026-12-31 |
| `packaging/web/HOSTING.md` | 1,506 | rewrite |  | 2026-12-31 |
| `presets/blueprint/README.md` | 1,098 | rewrite |  | 2026-12-31 |
| `samples/README.md` | 4,411 | rewrite |  | 2026-12-31 |

## Group 3: rules for the work

| Document | Words | Decision | Note | State |
|---|---|---|---|---|
| `.github/pull_request_template.md` | 153 | rewrite |  | 2026-12-31 |
| `AGENTS.md` | 3,037 | rewrite | only "This repository". The first part belongs to ArtCraft | 2026-12-31 |
| `crates/htmlread/README.md` | 230 | rewrite |  | 2026-12-31 |
| `docs/cycle.md` | 345 | rewrite |  | 2026-12-31 |
| `docs/cycle/WEEK-TEMPLATE.md` | 168 | rewrite |  | 2026-12-31 |
| `docs/hygiene.md` | 706 | rewrite |  | 2026-12-31 |
| `docs/redundancy.md` | 516 | shorten | keep only the open items | 2026-12-31 |

## Group 4: the designs, in quiet weeks

| Document | Words | Decision | Note | State |
|---|---|---|---|---|
| `docs/design.md` | 75,653 | shorten | divide it: one file for each section that is still true | |
| `docs/editor.md` | 6,156 | shorten | it is built: say what is there now | |
| `docs/gaps.md` | 82,800 | shorten | the briefs that are done go to a record. Then rewrite the open ones | |
| `docs/reflow.md` | 3,311 | shorten | it is built: say what is there now | |

## No rewrite

### Nova says yes first

| Document | Words | Note |
|---|---|---|
| `SECURITY.md` | 405 | the page for reports of faults |

### Already simple

| Document | Words | Note |
|---|---|---|
| `docs/podcasts.md` | 1,983 |  |
| `locales/README.md` | 43 |  |

### Record

| Document | Words | Note |
|---|---|---|
| `ATTRIBUTION.md` | 403 | new rows in simple English |
| `CHANGELOG.md` | 5,683 | new entries in simple English |
| `docs/cycle/LEDGER.md` | 101 | new rows in simple English |
| `docs/cycle/critiques/2026-12-20-sealing.md` | 1,219 |  |
| `docs/cycle/weeks/2026-12-16.md` | 102 |  |
| `docs/cycle/weeks/2026-12-23.md` | 293 |  |
| `docs/dogfood/quiet-ledger.md` | 2,047 | a test on 2026-12-10. The open gaps go to gaps.md |
| `docs/releases/0.1.0-alpha.1.md` | 762 |  |
| `docs/releases/0.1.0-alpha.2.md` | 1,113 |  |

### Not our text

| Document | Words | Note |
|---|---|---|
| `crates/edit/tests/golden/site-guide.md` | 501 | test data, or a file that a program makes |
| `crates/export/tests/golden/askama/README.md` | 104 | test data, or a file that a program makes |
| `crates/export/tests/golden/containers/README.md` | 286 | test data, or a file that a program makes |
| `crates/export/tests/golden/forms/askama/README.md` | 98 | test data, or a file that a program makes |
| `crates/export/tests/golden/forms/zola/content/_index.md` | 5 | test data, or a file that a program makes |
| `crates/export/tests/golden/islands/askama/README.md` | 104 | test data, or a file that a program makes |
| `crates/export/tests/golden/islands/zola/content/_index.md` | 5 | test data, or a file that a program makes |
| `crates/export/tests/golden/islands/zola/content/about.md` | 8 | test data, or a file that a program makes |
| `crates/export/tests/golden/tailwind/askama/README.md` | 120 | test data, or a file that a program makes |
| `crates/export/tests/golden/tailwind/zola/content/_index.md` | 5 | test data, or a file that a program makes |
| `crates/export/tests/golden/tailwind/zola/content/about.md` | 8 | test data, or a file that a program makes |
| `crates/export/tests/golden/video/askama/README.md` | 104 | test data, or a file that a program makes |
| `crates/export/tests/golden/video/zola/content/_index.md` | 5 | test data, or a file that a program makes |
| `crates/export/tests/golden/video/zola/content/about.md` | 8 | test data, or a file that a program makes |
| `crates/export/tests/golden/zola/content/_index.md` | 5 | test data, or a file that a program makes |
| `crates/export/tests/golden/zola/content/about.md` | 8 | test data, or a file that a program makes |
| `crates/import/tests/projects/astro-app/src/pages/blog/post.md` | 3 | test data, or a file that a program makes |
| `crates/import/tests/projects/eleventy-site/notes/readme.md` | 2 | test data, or a file that a program makes |
| `crates/import/tests/projects/hugo-site/content/notes.md` | 6 | test data, or a file that a program makes |
| `crates/import/tests/projects/jekyll-site/_posts/2024-01-01-hello.md` | 5 | test data, or a file that a program makes |
| `docs/upstream/craft-html-tree-and-css.md` | 549 | text for other projects |
| `docs/upstream/craft-settings-web-store.md` | 564 | text for other projects |
| `docs/upstream/egui-web-accesskit.md` | 530 | text for other projects |

## Text that is not in a document

| Text | Place | Decision |
|---|---|---|
| The words in the window of the editor | `crates/ui/src`, read by `crates/strings` | keep for now. Each English text is the key of its translation, so a change breaks the Spanish file. Change them in one step, with the translators |
| The help of `webcraft-cli`, and the descriptions for agents | `apps/webcraft-cli`, `crates/mcp` | rewrite, group 3 |
| The guide that goes with a site, and the README files of an export | `crates/edit/src/guide.rs`, `crates/export` | rewrite, group 3. The golden files change too |
| The words on the sample sites | `samples/`, `presets/` | keep: they are examples of sites, not our documents |
