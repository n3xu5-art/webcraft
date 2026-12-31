# CI, merging and branches

Many agents and people work here at the same time. This page tells how we keep CI, merges and branches in order. n3xu5-rs has the same
page (`docs/HYGIENE.md` there). A merge to `main` is not a release. Release day decides what goes out ([`cycle.md`](cycle.md)). Only the
[nightly](nightly.md) and the browser version go out by themselves.

## CI

| Workflow | What it does | Time |
|---|---|---|
| `CI` | `gate`: `cargo xtask ci`, through the shared gate of craft-common-actions. `house-rules`: the shared block in `AGENTS.md`. `git-sources`: Git dependencies come only from storytold | `gate` needs about 7 to 9 minutes |
| `Cycle` | `description`: the lines `Cycle:` and `Deploy review:` in the description of the pull request | about a minute |
| `English` | Warnings for the text that you changed. It stops nothing | less than a minute |
| `Release` | Builds each download, and opens it on a clean computer. See below | about 75 minutes |
| `Mac check` | Opens the Mac download of a `Release` run on Apple silicon. `Release` starts it, up to 3 times. If a run failed and has no steps, GitHub only had no free Mac | about a minute, or 15 with no Mac |
| `Cache prune` | After each CI run on `main`, deletes parts of the cache that a newer one replaced | some seconds |

`Flatpak` and `Web page` are parts of a release. They also run alone when their own files change.

`Release` runs in these cases:

- **On a pull request that changes `packaging/` or the workflow.** It publishes nothing. On such a pull request, wait for all of its checks too.
- **Each night on `main`,** if `main` changed. It publishes a nightly.
- **By hand on `main`,** with `nightly` ticked: it publishes a nightly now, if `main` changed. With `draft` ticked: it makes a draft, and
  only Nova publishes it.

A nightly or a draft needs all checks of `CI` on its commit, in the same run. Each file has a build proof.

- A newer push to the branch of a pull request cancels its older run. On `main`, the newest push can also cancel an older run that still
  waits. So a `main` run that says "cancelled" directly after a merge is normal.
- The shared workflow has the settings for the cache, the parts and the lints of the gate
  (`storytold/craft-common-actions/.github/workflows/gate.yml`). To change how the gate itself works, change it there, and do not make a copy
  here (shared rule 17).

## Merge

Merge only when each check on the **current head commit** of the pull request passed. Merge that commit:

```sh
scripts/ci-wait.sh <PR number>     # waits up to 9 minutes, and prints the SHA that it checked
```

| Exit | Meaning |
|---|---|
| 0 | Green. Merge with that SHA: `gh api -X PUT repos/n3xu5-art/webcraft/pulls/<n>/merge -f sha=<sha> -f merge_method=squash` |
| 1 | A check failed, or was cancelled. The script lists it |
| 2 | The checks still run. Run the script again, and do not stop the task |
| 3 | No checks started in 3 minutes |

- The script uses only REST calls of `gh api`. So it works in cloud sessions, which refuse `gh pr checks --watch` (shared rule 7).
- If a cloud session can subscribe to the activity of the pull request, do that, and do not wait.
- If a failure also occurs on `main`, do not repair it in this pull request (shared rule 36). Put a link to the run on `main` there.

**What GitHub itself stops:** `main` is protected. The necessary checks are `gate`, `house-rules`, `git-sources` and `description`. But GitHub
does not stop an admin, and our agents use an admin account. So obey the rule above for each check. Auto-merge is on, and it waits only for
the necessary checks. So use it only if the pull request has no other checks than these and `English`. Do not turn on "require branches to be up to date": each merge would then need a new CI run.

## Branches

GitHub deletes the branch of a pull request after the merge. A cloud session cannot delete a branch, so delete an old one on the laptop:

1. Its last commit must be the head of a merged pull request, and no pull request can be open for it.
2. Delete it only if nobody pushed to it after that:

   ```sh
   git push --force-with-lease=refs/heads/<name>:<sha> origin :refs/heads/<name>
   ```

To get a deleted branch back, use the page of its pull request, or `git push origin <sha>:refs/heads/<name>`. The pull request keeps the commits.

Keep the branches `wip/*` until their work is merged, or until we stop that work. Keep each branch with an open pull request.
