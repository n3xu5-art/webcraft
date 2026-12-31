<!-- Name the brief or the issue in the title, for example "WC-21: …", and link it: "Closes #4". -->

Cycle: <!-- nigredo | albedo | rubedo | exit | upkeep (docs/cycle.md). If you are not sure, write: nigredo -->
Deploy review: <!-- what release day must think about, or: nothing to weigh -->

**What changed**

**Checked** (what you ran: `just check`, and what you did by hand: the window, a browser, a real host)

**Not checked**

**Accessibility** (what the tests and the accessibility tree cover: shared rule 21, and standards/accessibility.md in craft-contrib)

- [ ] I claimed the issue before I started (shared rule 6), and this does only what the issue describes (rule 8).
- [ ] A test fails without this change, and nothing else changed (rules 29 and 8).
- [ ] This change also changes the documents that it makes wrong.
- [ ] New dependencies or assets: their license is on the list, I looked in craft-libs first, and the commit has the reason (or there are none).
- [ ] CI files are unchanged, or this pull request is only a CI change (rule 17).
