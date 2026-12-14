<!-- Name the brief or issue in the title, e.g. "WC-21: …", and link it: "Closes #4". -->

Cycle: <!-- nigredo | albedo | rubedo | exit | upkeep (docs/cycle.md) -->
Deploy review: <!-- what release day should weigh, or "nothing to weigh" -->

**What changed**

**Checked** (what ran: `just check`, and anything by hand: the window, a browser, a real host)

**Not checked**

**Accessibility** (what the tests and the tree cover; shared rule 21 and craft-contrib's standards/accessibility.md)

- [ ] I claimed the issue before starting (shared rule 6), and this does only what it describes (rule 8).
- [ ] A test fails without the change, and nothing unrelated changed (rules 29, 8).
- [ ] New dependencies or assets: licence on the allowlist, craft-libs checked first, reason in the commit (or none).
- [ ] CI files are unchanged, or this pull request is only a CI change (rule 17).
