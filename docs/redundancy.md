# Redundancy: what is written twice, ranked

Measured 2026-12-14 with a token-level clone finder (80 tokens or more) plus a search for helpers
defined under the same name in several crates. About 2.5% of lines are repeats (3,216 of 128k),
and most of them are in tests. This list is what's worth cutting, best value first. Strike an item
when its PR lands. Shared code that more than WebCraft could use belongs in `storytold/craft-libs`
(shared rule 9), so those items say so.

## Cut in this round

1. **Hex and redirect helpers** (#146): `sha256_hex`/`hex` twice in `webcraft-export`, the no-store
   303 twice in `webcraft-serve`.
2. **Media types** (#147): the Cloudflare host had a short copy of serve's table, so it labelled
   pictures, fonts and video as downloads. One table now, in `webcraft-export`.

## Next, ranked

3. **The test slice fixture.** One ~120-line `tests/common/slice.rs` is copied into `mcp`, `ui`,
   `export`, `webcraft-cli` and `preview` tests (about 480 lines). A dev-only shared fixture
   (a `test-support` feature of `webcraft-model`, or a small unpublished crate) would hold it.
   Waits on #90, which edits those files.
4. **`edit`: backend and roles.** `crates/edit/src/backend.rs` and `roles.rs` share a 37-line
   block. Waits on #133 and #90.
5. **Git hosts.** `publish/src/forgejo.rs` and `github.rs` read a blob and check a repository with
   the same steps and different wording; one helper with the wording as arguments.
6. **S3 and WebDAV.** `publish/src/s3.rs` and `webdav.rs` share a 10-line block.
7. **Hex in four more crates** (`serve` peers, `rate` driver, `parcel`, `publish` n3xu5, and
   `offline` in upper case). A craft-libs helper is the right home; `offline` must keep its own
   unless that helper has no network code, which it wouldn't.
8. **UI and edit tests.** `ui/tests/blocks.rs` and `nodes.rs` (112 lines), `services`/`signin`,
   and `edit/tests` commands/refusals/undo set up the same way; shared helpers in each crate's
   test common module.
9. **Import tests.** The Astro, SFC and template project tests (about 180 lines) build the same
   project folders.
10. **The test server's media types.** `export/tests/draft.rs` has a third, shorter copy of the
    media-type table; it can call `webcraft_export::media_type`.

## Across WebCraft and n3xu5

Findings only: no code moves between the repositories (clean room and licences, shared rules 9
and 23).

- **The n3xu5 member-sites host** (`publish/src/n3xu5.rs`) was written by reading n3xu5's routes.
  A checkable contract of n3xu5's `MEMBER-SITES.md` §5.1, which both sides test against, would
  remove that second reading.
- **OpenPGP.** WebCraft encrypts with rPGP itself in `webcraft-serve` because craft-openpgp
  doesn't yet; n3xu5 wraps the same rPGP 0.21.0. The encrypt step belongs in craft-openpgp.
- **Argon2.** WebCraft is on argon2 0.5.3 (craft-openpgp's), n3xu5 on 0.6.0.
