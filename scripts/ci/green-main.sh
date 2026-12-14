#!/usr/bin/env bash
# Require the latest CI push run on main for the exact commit used to build these packages.
# Resolve the full tag ref so annotated tags work and a branch with the same name cannot match.
set -euo pipefail
tag="${1:?release tag}"
commit="${2:?build commit}"
[[ "$tag" =~ ^v[0-9][0-9A-Za-z.+-]*$ && "$commit" =~ ^[0-9a-f]{40}$ ]] || {
  echo "Invalid release tag or build commit" >&2
  exit 1
}

repo="repos/${GITHUB_REPOSITORY:?}"
tag_commit="$(gh api "$repo/commits/refs/tags/$tag" --jq '.sha')"
if [[ "$tag_commit" != "$commit" ]]; then
  echo "$tag points to $tag_commit, but the packages are from $commit" >&2
  exit 1
fi

run="$(gh api "$repo/actions/workflows/ci.yml/runs?event=push&branch=main&head_sha=$commit&per_page=1")"
if ! jq -se --arg sha "$commit" '
  .[0].workflow_runs[0] | .head_sha == $sha and .event == "push" and .head_branch == "main"
    and .status == "completed" and .conclusion == "success"
' <<< "$run" >/dev/null; then
  echo "Release requires successful push CI on main for $commit" >&2
  jq -r '.workflow_runs[0] | if . then [.html_url, .status, .conclusion] | @tsv else "No matching run" end' <<< "$run" >&2
  exit 1
fi
jq -r '.workflow_runs[0].html_url' <<< "$run"
