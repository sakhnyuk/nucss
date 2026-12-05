#!/usr/bin/env bash
# Puts NitroUI at a given commit into <dir>, ready for nucss's packages and apps to build against it.
#
#   scripts/nitro-checkout.sh [ref] [dir]
#
# ref: any commit-ish of NitroUI (default: the pin, scripts/nitro-pin). dir: default third_party/nitro-ui of this
# checkout. Steps: a NitroUI checkout of the ref (a git worktree of the NitroUI clone, created if missing), its
# submodules (borrowing objects from the clone's own submodules), `bun install`, then scripts/link-package-deps.sh
# when dir is this checkout's third_party/nitro-ui. NitroUI's files are never changed: our apps (bench/, showcase/)
# take NitroUI's packages from it by links (scripts/bench-setup.sh, scripts/showcase-setup.sh).
#
# Where the NitroUI objects come from: $NITRO_UI_CLONE (a NitroUI clone), else the clone behind an existing
# third_party/nitro-ui, else a fresh clone from GitHub into third_party/nitro-ui.
# NITRO_CHECKOUT_STOP=submodules stops once the checkout and its submodules are there (scripts/test-nitro-checkout.sh).
#
# Safe to run again: a checkout with changes stops it, except the ones an older version of this script made, which
# are undone (it used to wire our gallery into NitroUI's example app: changes under apps/example/ and in bun.lock). It
# never changes the working tree of a NitroUI checkout that belongs to another nucss checkout (the clone's
# main working tree is only touched when it is this checkout's own third_party/nitro-ui).
#
# Exit codes: 0 ready; 2 usage or refused; 1 anything else.
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT="$PWD"
OWN="$ROOT/third_party/nitro-ui"
PIN="$(grep -v '^#' scripts/nitro-pin | head -1 | tr -d '[:space:]')"
REF="${1:-$PIN}"
DIR="${2:-$OWN}"
UPSTREAM=https://github.com/margelo/nitro-ui.git
die() { echo "nitro-checkout: $1" >&2; exit "${2:-1}"; }
abs() { (cd "$1" 2>/dev/null && pwd -P) || echo "$1"; }
[[ -d .tools/venv/bin ]] && export PATH="$ROOT/.tools/venv/bin:$PATH" # cmake and ninja for NitroUI's bun install

# The clone: its git directory and its main working tree (whose submodules lend their objects).
if [[ -n "${NITRO_UI_CLONE:-}" ]]; then
  CLONE_GIT="$(git -C "$NITRO_UI_CLONE" rev-parse --path-format=absolute --git-common-dir)"
elif [[ -e "$OWN/.git" ]]; then
  CLONE_GIT="$(git -C "$OWN" rev-parse --path-format=absolute --git-common-dir)"
else
  echo "nitro-checkout: no NitroUI clone found, cloning $UPSTREAM into $OWN"
  git clone "$UPSTREAM" "$OWN"
  CLONE_GIT="$OWN/.git"
fi
CLONE_TOP="$(dirname "$CLONE_GIT")"
git_clone() { git --git-dir="$CLONE_GIT" "$@"; }

SHA="$(git_clone rev-parse --verify --quiet "$REF^{commit}" || true)"
if [[ -z "$SHA" ]]; then
  git_clone fetch --quiet --tags origin
  SHA="$(git_clone rev-parse --verify --quiet "$REF^{commit}")" || die "unknown NitroUI ref: $REF" 2
fi

if [[ -e "$DIR/.git" ]]; then
  DIR="$(abs "$DIR")"
  if [[ "$DIR" == "$(abs "$CLONE_TOP")" && "$DIR" != "$(abs "$OWN")" ]]; then
    die "$DIR is the NitroUI clone's own working tree and belongs to another checkout; not touching it" 2
  fi
  # Undo what an older version of this script did: our gallery wired into NitroUI's example app (its app.json,
  # package.json, src/App.tsx, a release manifest, the synced folders) and bun.lock rewritten for it.
  if [[ -n "$(git -C "$DIR" status --porcelain --ignore-submodules=dirty -- apps/example)" ]] &&
     [[ -z "$(git -C "$DIR" status --porcelain --ignore-submodules=dirty -- . ':!apps/example' ':!bun.lock')" ]]; then
    echo "nitro-checkout: undoing an older nitro-checkout's wiring of NitroUI's example app"
    git -C "$DIR" checkout --quiet -- apps/example
    git -C "$DIR" clean -fdq -- apps/example/src apps/example/nuc-bench apps/example/android/app/src/release
  fi
  git -C "$DIR" checkout --quiet -- bun.lock 2>/dev/null || true
  DIRTY="$(git -C "$DIR" status --porcelain --ignore-submodules=dirty)"
  [[ -z "$DIRTY" ]] || die "$DIR has changes that are not this script's; commit or remove them first:
$DIRTY" 2
  git -C "$DIR" checkout --quiet --detach "$SHA"
elif [[ -e "$DIR" ]]; then
  die "$DIR exists and is not a git checkout" 2
else
  mkdir -p "$(dirname "$DIR")"
  git_clone worktree add --quiet --detach "$DIR" "$SHA"
  DIR="$(abs "$DIR")"
fi
echo "NitroUI $SHA ($(git -C "$DIR" log -1 --format='%ci %s' | cut -c1-80)) in $DIR"

# Submodules at every depth (NitroUI's own have submodules: mbedtls's `framework`, simdutf-swift's `simdutf`), each
# borrowing objects from the clone's copy of the same submodule where that one is initialised. Not `--recursive`: it
# would hand a submodule's reference to the submodules inside it.
init_submodules() { # <checkout dir> <the clone's same dir, or empty: nothing to borrow from>
  local dir="$1" lend="$2" path
  [[ -f "$dir/.gitmodules" ]] || return 0
  while read -r path <&3; do
    if [[ -n "$lend" && -e "$lend/$path/.git" ]]; then
      git -C "$dir" submodule update --init --quiet --reference "$lend/$path" -- "$path"
      init_submodules "$dir/$path" "$lend/$path"
    else
      git -C "$dir" submodule update --init --quiet -- "$path"
      init_submodules "$dir/$path" ""
    fi
  done 3< <(git -C "$dir" config --file .gitmodules --get-regexp '\.path$' | awk '{print $2}')
}
if [[ "$DIR" == "$(abs "$CLONE_TOP")" ]]; then init_submodules "$DIR" ""; else init_submodules "$DIR" "$CLONE_TOP"; fi
[[ "${NITRO_CHECKOUT_STOP:-}" == submodules ]] && { echo "nitro-checkout: stopped after the submodules"; exit 0; }

(cd "$DIR" && bun install --silent)

if [[ "$DIR" == "$(abs "$OWN")" ]]; then
  scripts/link-package-deps.sh
else
  echo "nitro-checkout: $DIR is not this checkout's third_party/nitro-ui; link-package-deps.sh skipped"
fi
# Nothing of ours inside NitroUI (bun install may rewrite bun.lock: that is NitroUI's own state, put back).
git -C "$DIR" checkout --quiet -- bun.lock 2>/dev/null || true
LEFT="$(git -C "$DIR" status --porcelain --ignore-submodules=dirty)"
[[ -z "$LEFT" ]] || die "NitroUI's checkout has changes after the setup:
$LEFT"
echo "nitro-checkout: ready (NitroUI $SHA)"
