# Code that is there more than one time

This page lists copies in the code that we can still remove. The items keep their numbers. Items 1 to 9 were removed in December 2026: the
history of this file has them. When the pull request for an item is merged, take the item out.

On 2026-12-14, about 2.5% of the lines were copies, and most of them were in tests. Code that other apps can use too belongs in
`storytold/craft-libs` (shared rule 9).

## What is open

- **10. The test site "slice".** `crates/mcp/tests/common/slice.rs` and `crates/ui/tests/common/slice.rs` are the same file (129 lines). One
  shared piece for tests can hold it: a feature `test-support` of `webcraft-model`, or a small crate that we do not publish.
- **11. Backend and roles in `edit`.** `crates/edit/src/backend.rs` and `roles.rs` shared 37 lines on 2026-12-14.
- **12. Bytes to hexadecimal.** `serve`, `rate`, `parcel`, `publish`, `edit`, `live`, `catalogue` and `offline` each have their own. A helper in craft-libs is the
  correct place. `offline` can use it only if that helper has no network code. It writes capital letters.
- **13. Tests of `ui` and `edit`.** On 2026-12-14, `ui/tests/blocks.rs` and `nodes.rs` started with the same 112 lines. The tests for layers and
  properties, and the tests of `edit` for commands, refusals and undo, also start in the same way. Put this in the common test module of each
  crate.

## In WebCraft and in n3xu5

These are only findings. No code moves from one repository to the other, because of the rules for shared code and for clean-room work
(shared rules 9, 10 and 23). [`n3xu5-parts.md`](n3xu5-parts.md) §6 has the four ways in which the two projects share their work.

- **The API for member sites.** Somebody wrote `publish/src/n3xu5.rs` after they read the routes of n3xu5. If §5.1 of n3xu5's
  `MEMBER-SITES.md` becomes a schema, both sides can test against it.
- **OpenPGP.** WebCraft encrypts with rPGP in its own code, because craft-openpgp cannot do it yet. n3xu5 uses the same rPGP 0.21.0. The encrypt
  step must move to craft-openpgp.
- **Argon2.** WebCraft has argon2 0.5.3, which craft-openpgp brings. n3xu5 has 0.6.0.
