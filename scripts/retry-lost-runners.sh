#!/usr/bin/env bash
# Ask again for the runners GitHub did not have for a workflow run.
#
#   GH_REPO=<owner>/<repo> scripts/retry-lost-runners.sh <run id>
#
# GitHub is often short of Apple silicon Macs. A job that waits about fifteen
# minutes for one is dropped ("The job was not acquired by Runner of type
# hosted even after multiple attempts"), and the run is marked as failed with
# nothing wrong in the code. This waits for the run to end, has the dropped
# jobs run again, and does so until each has had its runner or MAX_ATTEMPTS is
# reached. A run in which any job failed on its own is left alone: running that
# again until it passes would hide it.
#
# It stays until the end rather than leaving the next try to another run of
# `retry-runners.yml`: GitHub does not promise to start a workflow for
# something another workflow's token did.
#
# DRY_RUN=1 says what it would do and does nothing. Needs `gh` and `jq`.
set -euo pipefail
# So that a question GitHub never answers stops this, rather than reading as
# "no jobs were dropped".
shopt -s inherit_errexit

run=${1:?usage: retry-lost-runners.sh <run id>}
[[ $run =~ ^[0-9]+$ ]] || { echo "not a run id: $run" >&2; exit 2; }
: "${GH_REPO:?set GH_REPO to <owner>/<repo>}"
max=${MAX_ATTEMPTS:-10}
every=${POLL_SECONDS:-120}

# A question GitHub fails to answer once is asked again. Held back until it is
# answered: `gh api` prints an error's own body where the answer would be.
ask() {
  local try answer
  for try in 1 2 3 4; do
    if answer=$(gh api "$@"); then
      [ -z "$answer" ] || printf '%s\n' "$answer"
      return
    fi
    [ "$try" = 4 ] || sleep $((try * 15))
  done
  return 1
}

listed() { paste -sd, - <<<"$1" | sed 's/,/, /g'; }

# The names of the jobs, of those given, that never had a runner. A job somebody
# cancelled, or a newer push did, can look the same but for the reason written
# on it.
lost() {
  local jobs id name why
  jobs=$(jq -r '.jobs[] | select(.conclusion == "cancelled" and (.runner_id // 0) == 0)
    | "\(.id)\t\(.name)"' <<<"$1")
  while IFS=$'\t' read -r id name; do
    [ -n "$id" ] || continue
    why=$(ask "repos/$GH_REPO/check-runs/$id/annotations" --jq '.[].message')
    [[ $why != *"not acquired by Runner"* ]] || echo "$name"
  done <<<"$jobs"
}

asked=0 # the attempt this last had run again
while :; do
  about=$(ask "repos/$GH_REPO/actions/runs/$run")
  field() { jq -r "$1" <<<"$about"; }
  attempt=$(field .run_attempt)

  # Still going, or GitHub has not yet begun the attempt just asked for.
  if [ "$(field .status)" != completed ] || [ "$attempt" -le "$asked" ]; then
    [ -z "${DRY_RUN:-}" ] || { echo "run $run is still going"; exit 0; }
    sleep "$every"
    continue
  fi

  # "success", or "cancelled": somebody, or a newer push, stopped it.
  ended=$(field .conclusion)
  if [ "$ended" != failure ]; then
    echo "run $run ended on attempt $attempt: $ended"
    exit 0
  fi

  jobs=$(ask "repos/$GH_REPO/actions/runs/$run/jobs?filter=latest&per_page=100")
  names=$(lost "$jobs")
  if [ -z "$names" ]; then
    echo "run $run: every job had its runner; whatever failed is for a person to read"
    exit 0
  fi

  failed=$(jq -r '.jobs[] | select(.conclusion == "failure" or .conclusion == "timed_out") | .name' <<<"$jobs")
  if [ -n "$failed" ]; then
    echo "::warning::Run $run had no runner for $(listed "$names"), and is not run again because $(listed "$failed") failed."
    exit 0
  fi

  # Running an old commit of `platforms.yml` again would stop the newer run
  # (`cancel-in-progress`), and an old release's would put its iPhone app over
  # the newer one's in TestFlight.
  newest=$(ask "repos/$GH_REPO/actions/workflows/$(field .workflow_id)/runs?per_page=50" |
    jq --argjson run "$about" '[.workflow_runs[]
      | select(.head_branch == $run.head_branch
          and .head_repository.id == $run.head_repository.id) | .id] | max // 0')
  if [ "$newest" -gt "$run" ]; then
    echo "::warning::Run $run had no runner for $(listed "$names"), and is not run again because $newest is newer."
    exit 0
  fi

  echo "attempt $attempt had no runner for: $(listed "$names")"
  if [ "$attempt" -ge "$max" ]; then
    echo "::warning::GitHub had no runner in $max attempts. Re-run the failed jobs of run $run by hand later."
    exit 0
  fi
  [ -z "${DRY_RUN:-}" ] || { echo "would run its failed jobs again"; exit 0; }
  ask --silent -X POST "repos/$GH_REPO/actions/runs/$run/rerun-failed-jobs"
  asked=$attempt
  sleep "$every"
done
