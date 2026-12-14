#!/usr/bin/env bash
# Whether a change needs the build and test jobs of .github/workflows/ci.yml, or is prose only.
#
#   scripts/ci/changes.sh <base> <head>    two commits; the change is what <head> adds to their merge base
#
# Prints `code=true` or `code=false` (and appends it to $GITHUB_OUTPUT when set). Prose only: every changed file is
# Markdown or a picture under docs/screens/, except the Markdown that code reads or checks:
#   docs/CSS-SUPPORT.md          written by the compiler; a Rust test compares it (crates/css-compiler/src/support.rs)
#   THIRD-PARTY-NOTICES.md       generated; the package tests compare the packed copy with it
#   vendor/**                    the Taffy fork's README is its crate's documentation
# The licences and lint job runs on every change and checks prose too (scripts/ci/lint.sh: clean tree, links).
set -euo pipefail
cd "$(dirname "$0")/../.."
[[ $# -eq 2 ]] || { echo "usage: scripts/ci/changes.sh <base> <head>" >&2; exit 2; }

# Propagate git errors so an unavailable merge base cannot look like a prose-only change.
files="$(mktemp)"
trap 'rm -f "$files"' EXIT
git diff --name-only --no-renames -z "$1...$2" > "$files"
code=false
while IFS= read -r -d '' file; do
  case "$file" in
    docs/CSS-SUPPORT.md | THIRD-PARTY-NOTICES.md | */THIRD-PARTY-NOTICES.md | vendor/*) code=true ;;
    *.md | docs/screens/*) ;;
    *) code=true ;;
  esac
  [[ "$code" == true ]] && { echo "needs the build: $file"; break; }
done < "$files"

echo "code=$code"
[[ -z "${GITHUB_OUTPUT:-}" ]] || echo "code=$code" >> "$GITHUB_OUTPUT"
