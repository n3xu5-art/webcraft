# The weekly cycle

WebCraft works on the same week as n3xu5: the charter's Magnum Opus stages (Nigredo, Albedo,
Rubedo, then the exit) laid over a week that closes on Wednesday at about 01:00 US Eastern. The
full description, and the rules written as checkable predicates, are n3xu5's
[`docs/CYCLE.md`](https://github.com/n3xu5-art/n3xu5-rs/blob/main/docs/CYCLE.md). This page is
what differs here. `cargo xtask ci` checks the same rules with the same code (`xtask/src/cycle.rs`).

Rolling release: `main` takes work every day once `cargo xtask ci` passes, and no stage stops a
merge. A day's focus is the stage you prefer when you pick work, never a lock.

## The week here

| Day | Focus | In WebCraft |
|---|---|---|
| Wednesday | **Open** | Write `docs/cycle/weeks/<next Wednesday>.md` from `docs/cycle/WEEK-TEMPLATE.md`; last week's friction goes in first. |
| Thursday to Saturday | **Nigredo** | Build: the first brief in `docs/gaps.md`, the friction, the alpha list (`docs/alpha.md`). |
| Sunday | **Albedo** | A written critique of the week's merged work in `docs/cycle/critiques/`; duplicates moved to craft-libs or cut; rulings resolved or deferred. |
| Monday | **Rubedo** | Someone who didn't build it uses the newest build; their friction is written down, word for word where possible (a dogfood run like `docs/dogfood/` is a critique, not friction, unless someone outside the build did it). |
| Tuesday | **Release day** | Nova decides what's worthy of a release. A release is a draft from the `Release` workflow, run by hand on `main`; publishing it is hers (shared rule 4). |

## The records

- `docs/cycle/LEDGER.md`: each artifact's stage and its evidence (a dated human witness for
  Albedo, a written critique for Rubedo, recorded outside friction and 8/8 for an exit).
- `docs/cycle/weeks/YYYY-MM-DD.md`: one per week, named by its Wednesday, with `## Nigredo`,
  `## Albedo`, `## Rubedo`, `## Deploy review`, `## Exits` in that order.

## Pull requests

The description carries two lines (they are in the pull request template):

```
Cycle: nigredo | albedo | rubedo | exit | upkeep
Deploy review: <what release day should weigh> or "nothing to weigh"
```
