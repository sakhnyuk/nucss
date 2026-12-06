#!/usr/bin/env bash
# Writes the tracked tree of one commit into a new git repository as its only commit: the public repository's first
# commit. No history, no tags, no remote. Author and committer are the project's public identity, the date is in UTC,
# and no git configuration of this machine (hooks, templates, signing, identity) takes part.
#
#   scripts/export-public.sh <dir> [--rev <rev>] [--message <text>] [--scan <script>] [--verify]
#
# <dir> must not exist or be empty. --rev: the commit to export (default HEAD; uncommitted changes never go). The
# message defaults to `nucss <version>` (packages/core/package.json at that commit).
#
# --scan <script>: a check of your own that the export must pass before it is committed: run as `<script> <dir>` on
# the exported files, with the commit message in $EXPORT_MESSAGE; if it fails, nothing is committed. Without it the
# script says that no such scan ran.
#
# The export is checked before the script ends: one commit, by the public identity; its tree object is the tree of
# the exported commit (the same files, modes and bytes); no remote and no tag; scripts/ci/clean-tree.sh passes on it.
#
# --verify then proves the export builds and tests on its own, as a fresh clone would, with CI's own scripts in the
# export: setup (NitroUI cloned at the pin), Rust tests, the compiler and plugin tests and type checks, licences,
# lint, the Chrome harnesses, every binary built from scratch and the tarballs tested. The only thing taken from this
# machine is its tools (toolchains, the Android SDK, Chrome: `.tools`, $NUC_TOOLS or this checkout's); nothing of
# this checkout's sources or build products. It ends with `git status` of the export: every build product must be
# ignored. Devices and simulators are not used. On a shared machine, run the whole script in one build slot.
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT="$PWD"
NAME=sakhnyuk
EMAIL=32235469+sakhnyuk@users.noreply.github.com
die() { echo "export-public: $1" >&2; exit "${2:-1}"; }

DIR="" REV=HEAD MESSAGE="" SCAN="" VERIFY=0
while [[ $# -gt 0 ]]; do
  case "$1" in
    --rev) REV="${2:?--rev takes a commit}"; shift ;;
    --message) MESSAGE="${2:?--message takes a text}"; shift ;;
    --scan) SCAN="${2:?--scan takes a script}"; shift ;;
    --verify) VERIFY=1 ;;
    -*) die "unknown option $1" 2 ;;
    *) [[ -z "$DIR" ]] || die "one folder only" 2; DIR="$1" ;;
  esac
  shift
done
[[ -n "$DIR" ]] || die "usage: scripts/export-public.sh <dir> [--rev <rev>] [--message <text>] [--scan <script>] [--verify]" 2
[[ -z "$SCAN" || -x "$SCAN" ]] || die "$SCAN is not an executable script" 2
SHA="$(git rev-parse --verify --quiet "$REV^{commit}")" || die "no commit $REV" 2
if [[ -e "$DIR" ]]; then
  [[ -d "$DIR" && -z "$(ls -A "$DIR")" ]] || die "$DIR exists and is not an empty folder" 2
fi
mkdir -p "$DIR"
DIR="$(cd "$DIR" && pwd -P)"
case "$DIR/" in "$ROOT/"*) die "$DIR is inside this checkout" 2 ;; esac
VERSION="$(git show "$SHA:packages/core/package.json" | bun -e 'console.log(JSON.parse(await Bun.stdin.text()).version)')"
MESSAGE="${MESSAGE:-nucss $VERSION}"

# The commit's tracked files, as git stores them (symlinks, modes).
git archive --format=tar "$SHA" | tar -x -C "$DIR"

# The caller's own scan of what is about to become public.
if [[ -n "$SCAN" ]]; then
  EXPORT_MESSAGE="$MESSAGE" "$SCAN" "$DIR" || die "the scan $SCAN failed on the export: nothing is committed"
else
  echo "export-public: no private scan ran (--scan <script>)"
fi

# A repository that knows nothing of this machine's configuration.
clean_git() {
  env -u GIT_DIR -u GIT_WORK_TREE -u GIT_INDEX_FILE GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 \
    GIT_AUTHOR_NAME="$NAME" GIT_AUTHOR_EMAIL="$EMAIL" GIT_COMMITTER_NAME="$NAME" GIT_COMMITTER_EMAIL="$EMAIL" \
    GIT_AUTHOR_DATE="$WHEN" GIT_COMMITTER_DATE="$WHEN" git -C "$DIR" "$@"
}
WHEN="$(date -u +%Y-%m-%dT%H:%M:%S+0000)"
clean_git init --quiet --initial-branch=main --template=
clean_git add --all
clean_git -c commit.gpgsign=false -c core.hooksPath=/dev/null commit --quiet --no-verify --message "$MESSAGE"

# The checks.
fail() { echo "export-public: $1" >&2; exit 1; }
[[ "$(clean_git rev-list --count HEAD)" == 1 ]] || fail "the export has more than one commit"
[[ "$(clean_git log -1 --format='%an <%ae>|%cn <%ce>')" == "$NAME <$EMAIL>|$NAME <$EMAIL>" ]] || fail "the commit's author or committer is not $NAME <$EMAIL>"
[[ "$(clean_git log -1 --format=%B)" == "$MESSAGE" ]] || fail "the commit's message is not the given one"
[[ "$(clean_git rev-parse 'HEAD^{tree}')" == "$(git rev-parse "$SHA^{tree}")" ]] || fail "the export's tree differs from $SHA's"
[[ -z "$(clean_git remote)" ]] || fail "the export has a remote"
[[ -z "$(clean_git tag)" ]] || fail "the export has tags"
[[ "$(clean_git branch --format='%(refname:short)')" == main ]] || fail "the export's branch is not main alone"
"$ROOT/scripts/ci/clean-tree.sh" "$DIR"
echo "export-public: $DIR: one commit $(clean_git rev-parse --short HEAD) \"$MESSAGE\" by $NAME, the tree of ${SHA:0:12}"

[[ "$VERIFY" == 1 ]] || exit 0

# --verify: the export alone, with this machine's tools.
TOOLS="${NUC_TOOLS:-$ROOT/.tools}"
TOOLS="$(cd "$TOOLS" && pwd -P)" || die "no tools at $TOOLS" 2
ln -s "$TOOLS" "$DIR/.tools"
LOG="$DIR.verify.log"
: > "$LOG"
echo "export-public: verifying in $DIR (log $LOG)"
# One script per step, each its own process; the first that fails stops the run. NitroUI's objects may come from an
# existing NitroUI clone (NITRO_UI_CLONE); otherwise from GitHub.
for step in "setup.sh rust ios android wasm nitro chrome" rust.sh compiler.sh licenses.sh lint.sh chrome.sh bench.sh pack.sh; do
  echo "export-public: scripts/ci/$step"
  # shellcheck disable=SC2086 # the step's arguments
  (cd "$DIR" && env -u CARGO_TARGET_DIR scripts/ci/$step) >> "$LOG" 2>&1 \
    || { tail -40 "$LOG" >&2; fail "scripts/ci/$step failed in the export (log $LOG)"; }
done
left="$(clean_git status --porcelain)"
[[ -z "$left" ]] || { echo "$left" >&2; fail "the build left files git does not ignore"; }
echo "export-public: verified: setup, rust, compiler, licences, lint, chrome and pack pass in the export alone (log $LOG)"
