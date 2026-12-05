#!/usr/bin/env bash
# Test of scripts/nitro-checkout.sh: a NitroUI checkout it makes in a new directory has every submodule initialised
# at every depth, and those the clone has initialised borrow its objects (an alternates file) instead of cloning
# again; run again on a checkout an older version of the script wired our gallery into, it puts NitroUI's example app
# back, and it refuses a checkout with any other change.
#
#   scripts/test-nitro-checkout.sh [ref]
#
# ref: default the pin. The clone: $NITRO_UI_CLONE, else the one behind this checkout's third_party/nitro-ui. The
# checkout is a git worktree of that clone in a temporary directory ($TMPDIR, or $NITRO_TEST_DIR), removed at the end
# (also its worktree entry in the clone). Stops after the submodules (NITRO_CHECKOUT_STOP): no bun install.
# Exit 0: passed; 1: failed.
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT="$PWD"
CLONE="${NITRO_UI_CLONE:-$ROOT/third_party/nitro-ui}"
CLONE_GIT="$(git -C "$CLONE" rev-parse --path-format=absolute --git-common-dir)"
CLONE_TOP="$(dirname "$CLONE_GIT")"
BASE="$(mktemp -d "${NITRO_TEST_DIR:-${TMPDIR:-/tmp}}/nitro-checkout-test.XXXXXX")"
DIR="$BASE/nitro-ui"
cleanup() {
  git --git-dir="$CLONE_GIT" worktree remove --force "$DIR" 2>/dev/null || true
  git --git-dir="$CLONE_GIT" worktree prune
  rm -rf "$BASE"
}
trap cleanup EXIT
trap 'exit 1' INT TERM

NITRO_UI_CLONE="$CLONE_TOP" NITRO_CHECKOUT_STOP=submodules scripts/nitro-checkout.sh "${1:-}" "$DIR" > "$BASE/log" 2>&1 \
  || { cat "$BASE/log"; echo "FAIL: nitro-checkout.sh exited non-zero"; exit 1; }

fail=0
# `-`: not initialised; `+`: not at the commit the parent records.
missing="$(git -C "$DIR" submodule status --recursive | grep -E '^[-+U]' || true)"
if [[ -n "$missing" ]]; then
  echo "FAIL: submodules not checked out at their recorded commit:"
  echo "$missing"
  fail=1
fi
count="$(git -C "$DIR" submodule status --recursive | wc -l | tr -d ' ')"
[[ "$count" -gt 0 ]] || { echo "FAIL: no submodules at all"; fail=1; }

# Borrowed objects: every submodule the clone has initialised has an alternates file in the new checkout.
while read -r path; do
  [[ -e "$CLONE_TOP/$path/.git" ]] || continue
  gitdir="$(git -C "$DIR/$path" rev-parse --path-format=absolute --git-dir)"
  if [[ ! -s "$gitdir/objects/info/alternates" ]]; then
    echo "FAIL: $path is initialised in the clone but its objects were not borrowed"
    fail=1
  fi
done < <(git -C "$DIR" submodule --quiet foreach --recursive 'echo "$displaypath"')

if [[ "$fail" == 0 ]]; then echo "ok: $count submodules, all initialised"; fi

# A checkout an older nitro-checkout.sh wired our gallery into (NitroUI's example app changed, folders added) is put
# back; a change anywhere else makes it stop.
echo '{}' > "$DIR/apps/example/app.json"
mkdir -p "$DIR/apps/example/src/css-demo" && echo '// ours' > "$DIR/apps/example/src/css-demo/Old.tsx"
if NITRO_UI_CLONE="$CLONE_TOP" NITRO_CHECKOUT_STOP=submodules scripts/nitro-checkout.sh "${1:-}" "$DIR" > "$BASE/log2" 2>&1 &&
   [[ -z "$(git -C "$DIR" status --porcelain --ignore-submodules=dirty)" ]]; then
  echo "ok: an older checkout's wiring of the example app is undone"
else
  cat "$BASE/log2"; echo "FAIL: the older wiring was not undone"; fail=1
fi
echo '<!-- someone else -->' >> "$DIR/README.md"
rc=0
NITRO_UI_CLONE="$CLONE_TOP" NITRO_CHECKOUT_STOP=submodules scripts/nitro-checkout.sh "${1:-}" "$DIR" > "$BASE/log3" 2>&1 || rc=$?
if [[ $rc == 2 && -n "$(git -C "$DIR" status --porcelain -- README.md)" ]]; then
  echo "ok: a change outside the example app stops it and is kept"
else
  cat "$BASE/log3"; echo "FAIL: a foreign change was not refused (exit $rc)"; fail=1
fi
exit "$fail"
