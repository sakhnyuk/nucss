#!/usr/bin/env bash
# The tracked tree holds nothing of the machine it was written on: no home folder's path, no token, no e-mail address
# outside a reviewed list, no local notes file.
#
#   scripts/ci/clean-tree.sh [dir]     dir: a git work tree (default: this checkout); its tracked files are read
#
# A hit prints `file:line: text` under the rule it broke; exit 1 if any. Every rule is a Perl regex for `git grep -P`.
# This file is not read (it spells the patterns).
set -euo pipefail
DIR="${1:-$(cd "$(dirname "$0")/../.." && pwd)}"
SELF=scripts/ci/clean-tree.sh
EMAILS=scripts/release/expected/emails.txt
failed=0

hits() { # rule, extra git grep flags, pattern, excluded paths…
  local rule="$1" flags="$2" pattern="$3"
  shift 3
  local excludes=(":!$SELF")
  for path in "$@"; do excludes+=(":!$path"); done
  local out
  # shellcheck disable=SC2086 # flags is a word list
  out="$(git -C "$DIR" grep -n -P $flags -e "$pattern" -- . "${excludes[@]}" || true)"
  if [[ -n "$out" ]]; then
    echo "clean-tree: $rule"
    echo "$out" | cut -c1-200 | sed 's/^/  /'
    failed=1
  fi
}

# A home folder of some machine. Two tests spell one on purpose.
hits "a home folder" "-I" '/Users/[^/\s"'"'"'`]+/|/home/[a-z_][a-z0-9_-]*/' 'scripts/check-docs.test.ts' 'scripts/release/tarballs.test.ts'
# Tokens.
hits "a token" "-I" '\b(ghp|gho|ghu|ghs|github_pat|npm)_[A-Za-z0-9_]{20,}'

# E-mail addresses: only the reviewed ones.
allowed="$(grep -v '^#' "$DIR/$EMAILS" | grep -v '^$' || true)"
addresses="$(git -C "$DIR" grep -h -o -I -P '[A-Za-z0-9._%+-]+@[A-Za-z0-9-]+(\.[A-Za-z0-9-]+)*\.[A-Za-z]{2,}' -- . ":!$SELF" | sort -u || true)"
unlisted=""
while IFS= read -r address; do
  [[ -z "$address" ]] && continue
  [[ "$address" =~ @[0-9]+x\. ]] && continue # a file name with a scale: icon@2x.png
  [[ "$address" =~ \.(json|png|jpg|svg|css|ts|tsx|js|md|txt)$ ]] && continue # a file name: yoga@1.json
  # GitHub's no-reply addresses, and the names reserved for examples (RFC 2606): example.com, example.org, *.example.
  [[ "$address" =~ @users\.noreply\.github\.com$ || "$address" =~ @example\.(com|org)$ || "$address" =~ \.example$ ]] && continue
  grep -qxF "$address" <<<"$allowed" && continue
  unlisted+="  $address"$'\n'
done <<<"$addresses"
if [[ -n "$unlisted" ]]; then
  echo "clean-tree: an e-mail address not in $EMAILS"
  printf '%s' "$unlisted"
  failed=1
fi

# Local notes that never belong to the tree.
for path in CLAUDE.local.md; do
  if [[ -n "$(git -C "$DIR" ls-files -- "$path")" ]]; then
    echo "clean-tree: a local file is tracked: $path"
    failed=1
  fi
done

[[ "$failed" == 0 ]] && echo "clean-tree: clean ($DIR)"
exit "$failed"
