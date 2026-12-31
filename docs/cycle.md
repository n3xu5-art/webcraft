# The weekly cycle

WebCraft uses the same week as n3xu5. It has three stages, Nigredo, Albedo and Rubedo, and then the exit. The week ends on Wednesday
at about 1 AM US Eastern. The full description is in n3xu5's
[`docs/CYCLE.md`](https://github.com/n3xu5-art/n3xu5-rs/blob/main/docs/CYCLE.md), with the rules in a form that a program can check. This page
tells only what is different here. `cargo xtask ci` checks the same rules with the same code (`xtask/src/cycle.rs`).

We merge into `main` each day, when `cargo xtask ci` passes. No stage stops a merge. The focus of a day is only the stage that you prefer
when you choose work.

## The week here

| Day | Focus | What we do |
|---|---|---|
| Wednesday | **Open** | Write `docs/cycle/weeks/<next Wednesday>.md` from `docs/cycle/WEEK-TEMPLATE.md`. The friction of last week goes in first |
| Thursday to Saturday | **Nigredo** | Build: the first open brief in `docs/gaps.md`, the friction, and the list in `docs/alpha.md` |
| Sunday | **Albedo** | Write a critique of the work that we merged this week, in `docs/cycle/critiques/`. Move duplicates to craft-libs, or remove them. Resolve or defer each ruling |
| Monday | **Rubedo** | A person who did not build it uses the newest build. Write down their friction, in their own words if you can. If one of the people who built it does a test, that is a critique and not friction |
| Tuesday | **Release day** | Nova decides what is good enough for a release. The workflow `Release` makes a draft, when a person runs it on `main`. Only Nova publishes it (shared rule 4) |

## The records

- `docs/cycle/LEDGER.md` has the stage of each artifact and its evidence. Albedo needs the date when a human saw it work. Rubedo needs a
  written critique. An exit needs friction from outside, written down, and 8/8.
- `docs/cycle/weeks/YYYY-MM-DD.md` is the record of one week, with the name of its Wednesday. It has `## Nigredo`, `## Albedo`,
  `## Rubedo`, `## Deploy review` and `## Exits`, in this order.

## Pull requests

The description has two lines. They are in the template:

```
Cycle: nigredo | albedo | rubedo | exit | upkeep
Deploy review: <what release day should weigh> or "nothing to weigh"
```
