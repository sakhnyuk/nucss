#!/bin/sh
# Checks that vendor/taffy and its patches match the Taffy fork they come from (FORK.md):
#   1. the published taffy 0.16.1 (cargo's registry copy, else the crate downloaded from crates.io) with
#      patches/*.patch applied in order gives src/;
#   2. the fork's combined branch nucss/v0.16.1-patched has exactly this src/;
#   3. each patch's diff equals the src/ change its fix branch brings in the fork (compared from the first
#      `diff --git` line; the text above it is a description, not part of the diff).
# Usage: vendor/taffy/check-clone.sh [path to a clone of the fork]
#   Without a path: $NUC_TAFFY_CLONE, else a temporary clone of the published fork ($FORK below).
# Prints one line per check and exits non-zero if any fails.
set -eu

HERE=$(cd "$(dirname "$0")" && pwd)
FORK=https://github.com/sakhnyuk/taffy
CLONE=${1:-${NUC_TAFFY_CLONE:-}}
COMBINED=nucss/v0.16.1-patched
UPSTREAM=d0ab9cf7344d702d2d24774d31e5237bde989c14 # tag v0.16.1, the published crate's commit
CRATE_SHA256=0540afe6467b1fe9ac55f748212d517f3ae349e77c00aaafb3e57095576c2c8b # taffy-0.16.1.crate on crates.io
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
trap 'exit 130' INT TERM
fail=0
ok() { echo "ok   $*"; }
bad() { echo "FAIL $*"; fail=1; }
body() { sed -n '/^diff --git/,$p' "$1"; }
patch_file() { ls "$HERE/patches" | grep "^$1-"; }
sha256() { if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | cut -d' ' -f1; else shasum -a 256 "$1" | cut -d' ' -f1; fi; }

if [ -z "$CLONE" ]; then
  CLONE="$WORK/clone"
  git clone -q --no-checkout "$FORK" "$CLONE" || { echo "FAIL cannot clone $FORK"; exit 1; }
  # A fresh clone has the branches as origin/*: the checks name them as local branches.
  for b in $(git -C "$CLONE" for-each-ref --format='%(refname:short)' refs/remotes/origin | grep -E '^origin/(fix|nucss)/'); do
    git -C "$CLONE" branch -q --no-track "${b#origin/}" "$b" 2>/dev/null || true
  done
fi

# 1. the published crate + patches == src/
registry=$(ls -d "${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/taffy-0.16.1 2>/dev/null | head -1)
if [ -z "$registry" ]; then
  if curl -fsSL https://static.crates.io/crates/taffy/taffy-0.16.1.crate -o "$WORK/taffy.crate" &&
    [ "$(sha256 "$WORK/taffy.crate")" = "$CRATE_SHA256" ]; then
    tar -xzf "$WORK/taffy.crate" -C "$WORK" && registry="$WORK/taffy-0.16.1"
  fi
fi
if [ -z "$registry" ]; then
  bad "no taffy-0.16.1: not in cargo's registry, and the crate from crates.io could not be downloaded or verified"
else
  mkdir "$WORK/applied" && cp -R "$registry/src" "$WORK/applied/src"
  (cd "$WORK/applied" && git init -q . && for p in "$HERE"/patches/*.patch; do git apply "$p"; done)
  if diff -r "$WORK/applied/src" "$HERE/src" >/dev/null; then ok "taffy 0.16.1 as published + patches 0001-0012 == src/"
  else bad "taffy 0.16.1 as published + patches != src/"; fi
fi

# 2. combined branch == src/
mkdir "$WORK/combined"
git -C "$CLONE" archive "$COMBINED" src | tar -x -C "$WORK/combined"
if diff -r "$WORK/combined/src" "$HERE/src" >/dev/null; then ok "$COMBINED src/ == src/ (diff -r)"
else bad "$COMBINED src/ != src/"; fi

# 3. each patch == its src/ change in the clone
compare() { # number, from, to, what
  git -C "$CLONE" diff --abbrev=8 "$2" "$3" -- src/ >"$WORK/expected"
  body "$HERE/patches/$(patch_file "$1")" >"$WORK/actual"
  if cmp -s "$WORK/expected" "$WORK/actual"; then ok "patch $1 == $4"
  else bad "patch $1 != $4"; fi
}
# 0001-0006: independent branches off upstream, merged in this order; patch k is merge k's change.
merges=$(git -C "$CLONE" rev-list --first-parent --merges --reverse "$UPSTREAM..$COMBINED")
prev=$UPSTREAM
n=0
for m in $merges; do
  n=$((n + 1))
  num=$(printf '%04d' $n)
  branch=$(git -C "$CLONE" log -1 --format=%s "$m" | sed "s/^Merge branch '\([^']*\)'.*/\1/")
  compare "$num" "$prev" "$m" "merge of $branch on $COMBINED"
  prev=$m
done
[ $n -eq 6 ] || bad "expected 6 merges (patches 0001-0006) on $COMBINED, found $n"
# For information (not a check): each of 0001-0006 against its own branch's diff from upstream. They differ
# where an earlier patch changed the context, and for 0005 and 0006 where their merges adapted them to the
# patches before them (a conflict in flexbox.rs; FORK.md, "The clone").
for num in 0001 0002 0003 0004 0005 0006; do
  name=$(patch_file "$num" | sed 's/^[0-9]*-//; s/\.patch$//')
  git -C "$CLONE" diff --abbrev=8 "$UPSTREAM" "fix/$name" -- src/ >"$WORK/expected"
  body "$HERE/patches/$(patch_file "$num")" >"$WORK/actual"
  grep '^[-+][^-+]' "$WORK/expected" >"$WORK/e" || true
  grep '^[-+][^-+]' "$WORK/actual" >"$WORK/a" || true
  if cmp -s "$WORK/expected" "$WORK/actual"; then echo "info patch $num == fix/$name against upstream"
  elif cmp -s "$WORK/e" "$WORK/a"; then echo "info patch $num: fix/$name against upstream, same changed lines, other context"
  else echo "info patch $num: fix/$name against upstream changes $(wc -l <"$WORK/e" | tr -d ' ') lines, the patch $(wc -l <"$WORK/a" | tr -d ' ') (adapted at its merge)"; fi
done
# 0007-0010: stacked, each on the one before.
b7=fix/block-scroll-overflow-last-margin
b8=fix/aspect-ratio-limits-ratio-axis-only
b9=fix/flex-basis-cross-size-keyword
base7=$(git -C "$CLONE" rev-list --first-parent --merges -1 "$b7")
compare 0007 "$base7" "$b7" "$b7 against the six merges"
# 0008 was taken from 0007's first commit, before 0007's second commit reflowed one expression of
# block.rs; 0008's branch reflowed it back. So: patch 0008 == $b8 against $b7, plus that reflow.
compare 0008 "$b7~1" "$b8" "$b8 against $b7~1 (0007's first commit)"
compare 0009 "$b8" "$b9" "$b9 against $b8"
b10=fix/leaf-measure-content-box
compare 0010 "$b9" "$b10" "$b10 against $b9"
b11=fix/calc-indefinite-basis
compare 0011 "$b10" "$b11" "$b11 against $b10"
b12=fix/calc-size-content-based
compare 0012 "$b11" "$b12" "$b12 against $b11"
# The combined branch is $b9, one whitespace-only commit, then 0010, 0011 and 0012 cherry-picked (the same src/
# changes).
compare 0010 "$COMBINED~3" "$COMBINED~2" "$COMBINED~2 (0010 cherry-picked)"
compare 0011 "$COMBINED~2" "$COMBINED~1" "$COMBINED~1 (0011 cherry-picked)"
# 0012 changes block.rs below the whitespace-only commit's expression: on the combined branch its block.rs hunks
# sit one line higher and the blobs differ, the changed lines are the same.
git -C "$CLONE" diff --abbrev=8 "$COMBINED~1" "$COMBINED" -- src/ | grep '^[-+][^-+]' >"$WORK/e" || true
body "$HERE/patches/$(patch_file 0012)" | grep '^[-+][^-+]' >"$WORK/a" || true
if cmp -s "$WORK/e" "$WORK/a"; then ok "patch 0012 == $COMBINED's last commit (0012 cherry-picked; same changed lines)"
else bad "patch 0012 != $COMBINED's last commit (0012 cherry-picked)"; fi
stripped() { git -C "$CLONE" show "$1:src/compute/block.rs" | tr -d ' \t\n'; }
if [ "$(git -C "$CLONE" rev-parse "$COMBINED~4")" = "$(git -C "$CLONE" rev-parse "$b9")" ] &&
  [ "$(git -C "$CLONE" diff --name-only "$b9" "$COMBINED~3")" = "src/compute/block.rs" ] &&
  [ "$(stripped "$b9")" = "$(stripped "$COMBINED~3")" ]; then
  ok "$COMBINED~3 == $b9 + one whitespace-only commit"
else bad "$COMBINED~3 is not $b9 + one whitespace-only commit"; fi

exit $fail
