# Proposal for craft-libs: a wasm32 store in craft-settings

Status: a draft for the craft-libs maintainers. It has not been posted.

## The gap

`craft-settings` on `wasm32` compiles the `Settings` trait, `document` (toml_edit) and `migrate`, but not `SettingsStore` or `paths`: they need a file system. A Craft web build therefore has no shared way to keep preferences between visits. WebCraft's web build (issue 9) wrote its own small store on top of the pieces that do compile. The next Craft web build would have to write it again.

## What WebCraft did, and what to lift

WebCraft's web build keeps its existing `impl Settings` type unchanged. The same type is saved as TOML text in the browser's `localStorage`, under the key `<app id>:settings`. The store is generic over `T: Settings` and over a two-method `Storage` trait (`get` and `set`, each returning `Result<_, ()>`). The tests use an in-memory `Storage`, so they run natively. The code is `apps/webcraft-web/src/prefs.rs` in WebCraft, about 100 lines without tests.

## Proposed API

A `web` module in `craft-settings`, compiled only for `wasm32`, plus the generic part for every target so it can be tested natively:

- `trait TextStorage { fn get(&self, key: &str) -> Result<Option<String>, StorageError>; fn set(&self, key: &str, text: &str) -> Result<(), StorageError>; }`
- `struct WebStore<T: Settings, S: TextStorage>` with the same shape as `SettingsStore`: `open(storage) -> (Self, LoadReport)`, `get`, `update`, `set`, `tick(now) -> TickResult`, `flush`.
- `LocalStorage` (wasm32 only): `window.localStorage` through `web-sys` (feature `Storage`), `None` when the browser has none or blocks it.
- `Location::Memory` behaviour for blocked storage, so callers do not need a second code path.

Time is passed in by the caller (`now` in milliseconds, as `tick(Instant)` takes it on the desktop), because `Instant::now()` is not available on `wasm32-unknown-unknown`.

## Rules (the same as the desktop's, which is the point)

1. Loading never fails. Storage that is missing, blocked or throws gives the defaults, and the report says why.
2. Text that does not parse gives the defaults, and the text is left alone. It is not overwritten until the person changes something. (The desktop moves a damaged file aside; the web equivalent is to keep the damaged text under a second key, `<app id>:settings.broken`, when the next save replaces it.)
3. Text from a newer schema, or whose migration fails, gives the defaults and is never overwritten (the same as `ReadOnlyReason::NewerSchema` and `Migration`).
4. Migrations run through `migrate::upgrade`, and a migrated document is saved again with the next change.
5. A section that fails to read falls back to its default and the rest is kept (`deserialize_sections`), and unknown keys and comments survive a save (`merge_into` into the loaded document).
6. Saves are debounced (500 ms, as on the desktop). A failed write (storage full or blocked) is retried with the next change, quietly; the in-memory value keeps working for the visit.
7. Nothing leaves the browser. The key is per origin, as `localStorage` already is.

## Open questions for the maintainers

- Whether the web store should flush on `pagehide`, so a change made in the last half second before a tab closes is not lost. WebCraft does not do this yet.
- Whether the key should be `<app id>:settings` (WebCraft's choice, `webcraft:settings`) or follow a suite-wide scheme.
- Whether `LoadReport` should grow a field for the damaged-text key, or reuse `broken_moved_to` with a storage key in place of a path.
