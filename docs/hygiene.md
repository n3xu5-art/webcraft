# Workflow and branch hygiene

How CI, merging and branches are kept tidy while many agents merge in parallel. n3xu5-rs has the
same page (`docs/HYGIENE.md` there). Merging to `main` is not shipping: release day decides what
goes out (`docs/cycle.md`).

## CI

| Workflow | What | Time |
|---|---|---|
| `CI` | `gate` (`cargo xtask ci` through craft-common-actions' shared gate), `house-rules`, `git-sources` | gate about 7 to 9 min |
| `Cycle` | `description`: the PR description's `Cycle:` and `Deploy review:` lines | about a minute |
| `Cache prune` | after each `main` CI run, deletes cache entries a newer one replaced (as FigCraft does) | seconds |
| `Release` | our own (`docs/gaps.md`, WC-29): builds and opens every download on a pull request that touches `packaging/`; publishes a [nightly](nightly.md) when `main` has changed; makes a draft, which only Nova publishes, when run by hand on `main` with `draft` ticked; either needs all of `CI` to pass on its commit, in the same run, and each file has a build proof | about 75 min |
| `Mac check` | opens a `Release` run's Mac download on Apple silicon; `Release` starts it, up to 3 times. A run marked as failed with no steps means only that GitHub had no Mac free | about a minute, or 15 without a Mac |

- A newer push to a PR's branch cancels its older run. On `main`, the shared gate's `main CI turn`
  lets the newest push's run finish and cancels an older one still waiting, so a `main` run
  showing "cancelled" right after a merge is expected.
- The gate's caching, sharding and lint legs are inputs of the shared workflow
  (`storytold/craft-common-actions/.github/workflows/gate.yml`). Changes to how the gate itself
  works go upstream there, not into a copy here (shared rule 17).

## Merging

Merge only when every check on the PR's **current head commit** has passed, and merge that commit:

```sh
scripts/ci-wait.sh <PR number>     # blocks up to 9 min; prints the head SHA it checked
```

| Exit | Meaning |
|---|---|
| 0 | green: merge with that SHA (`gh api -X PUT repos/n3xu5-art/webcraft/pulls/<n>/merge -f sha=<sha> -f merge_method=squash`) |
| 1 | a check failed or was cancelled; the failing ones are listed |
| 2 | still running at the timeout: run it again instead of stopping the task |
| 3 | no checks appeared within 3 minutes |

It uses only `gh api` REST calls, so it works in cloud sessions where `gh pr checks --watch`
(shared rule 7) is refused; where that command works, it does the same job. A cloud session that
can subscribe to the PR's activity should do that instead of waiting. A failure that also happens
on `main` isn't the PR's to fix (shared rule 36): link the `main` run.

## Branches

- After a merge, delete the PR's branch (shared rule 4 asks the operator first; Nova has asked for
  merged branches to be cleared). Until the repository deletes merged branches by itself
  (proposal below), cloud sessions can't delete branches, so it's a laptop job.
- Safe to delete: a branch whose tip is the head of a merged PR and that has no open PR. Delete it
  only if its tip hasn't moved, so a branch someone pushed to since is kept:
  `git push --force-with-lease=refs/heads/<name>:<sha> origin :refs/heads/<name>`.
  A deleted branch can be restored from its PR page, or with
  `git push origin <sha>:refs/heads/<name>` (the PR keeps the commits).
- Keep: `wip/*` hand-off branches until their work is merged or dropped (`wip/craft-libs-*`
  belongs to the craft-libs port), and any branch with an open PR.

## Proposals (repository settings; Nova's call)

1. **Delete head branches after merge** (`delete_branch_on_merge`).
2. **Protect `main` with required checks**: `gate / gate (ubuntu-24.04)`,
   `house-rules / House rules match craft-contrib`, `git-sources / Git dependencies come from
   storytold` and `description`. Not "require up to date": with this many parallel merges it would
   force a rebase and a fresh CI run before every merge.
3. **Allow auto-merge.** With 2 in place, an agent turns on auto-merge (squash) when it opens a PR
   and moves on; GitHub merges the head commit once the required checks pass. No thread has to
   stop and wait for CI.
