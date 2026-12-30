#!/usr/bin/env bash
# Have the Mac download of this Release run opened on Apple silicon, by the Mac check workflow (.github/workflows/mac-check.yml, which says why it
# is a run of its own), and wait for the answer:
#
#   packaging/macos/check-apple-silicon.sh
#
# Writes opened=yes for $GITHUB_OUTPUT when it opened, and opened=no when GitHub had no such Mac free in TRIES requests. Fails when a Mac tried
# and the download didn't open; with NEED_MAC=true, also when there was no Mac. Needs gh, with GH_TOKEN (actions: write) and GH_REPO.
set -euo pipefail
TRIES=3

for ((try = 1; try <= TRIES; try++)); do
  run="$(gh api -X POST "repos/$GH_REPO/actions/workflows/mac-check.yml/dispatches" -f ref=main \
    -f "inputs[run]=$GITHUB_RUN_ID" -f "inputs[sha]=$GITHUB_SHA" -F return_run_details=true --jq .workflow_run_id)"
  [[ "$run" =~ ^[0-9]+$ ]] || { echo "::error::GitHub didn't say which run it started: $run" >&2; exit 1; }
  echo "Try $try: https://github.com/$GH_REPO/actions/runs/$run" >&2

  # One question that GitHub fails to answer is no reason to stop. The job's time limit ends a wait that never does.
  result=""
  until [[ -n "$result" ]]; do
    sleep "${WAIT:-20}"
    result="$(gh api "repos/$GH_REPO/actions/runs/$run" --jq 'select(.status == "completed") | .conclusion' || true)"
  done
  if [[ "$result" == success ]]; then echo "opened=yes"; exit 0; fi

  # A job that no machine took has no steps.
  steps="$(gh api "repos/$GH_REPO/actions/runs/$run/jobs" --jq '[.jobs[].steps[]?] | length')"
  if [[ "$steps" != 0 ]]; then echo "::error::The Mac download didn't open on Apple silicon ($result)." >&2; exit 1; fi
done

if [[ "${NEED_MAC:-false}" == true ]]; then echo "::error::GitHub had no Apple silicon Mac free, $TRIES times." >&2; exit 1; fi
echo "::warning::GitHub had no Apple silicon Mac free, $TRIES times. The Mac download was opened on an Intel Mac only." >&2
echo "opened=no"
