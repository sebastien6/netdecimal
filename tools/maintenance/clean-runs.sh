#!/usr/bin/env bash
# Delete old GitHub Actions runs, so that the "All workflows" list and the run history stay short. Dry run by default.
#   tools/maintenance/clean-runs.sh             show what would be deleted
#   tools/maintenance/clean-runs.sh --delete    delete it (cannot be undone)
# Settings (environment):
#   KEEP=5   newest runs kept per workflow          DAYS=0   also keep every run younger than this many days
# Runs of a workflow whose file no longer exists are all deleted, which also removes it from the list on the left of the Actions page.
# Runs that are queued, running or waiting for an approval are never touched. Releases, tags, packages and signed attestations stay.
# Needs gh (logged in: `gh auth login`, with the repo scope) and the repository as the current directory.
set -euo pipefail

KEEP="${KEEP:-5}"
DAYS="${DAYS:-1}"
delete=0
[[ "${1:-}" == "--delete" ]] && delete=1

repo=$(gh repo view --json nameWithOwner -q .nameWithOwner)
cutoff=$(date -u -d "-${DAYS} days" +%Y-%m-%dT%H:%M:%SZ)
echo "Repository $repo: keep the newest $KEEP runs per workflow and anything newer than $DAYS day(s). $([[ $delete == 1 ]] && echo DELETING || echo 'Dry run (add --delete to delete)')"

total=0
while IFS=$'\t' read -r wid state path; do
  keep="$KEEP"
  [[ "$state" == "deleted" ]] && keep=0
  n=0
  count=0
  while IFS=$'\t' read -r rid created status; do
    n=$((n + 1))
    [[ "$status" == "completed" ]] || continue            # never touch active or waiting runs
    (( n <= keep )) && continue                           # the newest ones stay
    [[ "$keep" != 0 && "$created" > "$cutoff" ]] && continue # young enough
    count=$((count + 1))
    if [[ $delete == 1 ]]; then
      gh api -X DELETE "repos/$repo/actions/runs/$rid" --silent || echo "  could not delete run $rid"
    fi
  done < <(gh api "repos/$repo/actions/workflows/$wid/runs" --paginate --jq '.workflow_runs[] | [.id, .created_at, .status] | @tsv')
  if (( count > 0 )); then
    echo "  $path ($state): $count run(s)"
    total=$((total + count))
  fi
done < <(gh api "repos/$repo/actions/workflows" --paginate --jq '.workflows[] | [.id, .state, .path] | @tsv')

echo "$total run(s) $([[ $delete == 1 ]] && echo deleted || echo 'would be deleted')."
