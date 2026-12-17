# Sourced: sets CHROME to the pinned Chrome for Testing (scripts/ci/chrome-version, installed by scripts/ci/setup.sh
# into .tools/chrome, with fallback to $NUC_TOOLS/chrome in git worktrees) unless the caller already chose one.
# The harness numbers in docs/ are Chrome 158's.
if [[ -z "${CHROME:-}" ]]; then
  version="$(cat "$ROOT/scripts/ci/chrome-version")"
  if [[ -n "${NUC_CHROME_CACHE:-}" ]]; then
    search_dirs=("$NUC_CHROME_CACHE")
  else
    search_dirs=("$ROOT/.tools/chrome")
    if [[ -n "${NUC_TOOLS:-}" && "$NUC_TOOLS/chrome" != "$ROOT/.tools/chrome" ]]; then
      search_dirs+=("$NUC_TOOLS/chrome")
    fi
  fi
  CHROME=""
  # macOS: <platform>-<version>/chrome-mac-*/Google Chrome for Testing.app/Contents/MacOS/…; Linux: …/chrome-linux64/chrome
  for chrome_dir in "${search_dirs[@]}"; do
    for candidate in "$chrome_dir"/chrome/*"$version"*/*/*.app/Contents/MacOS/* "$chrome_dir"/chrome/*"$version"*/*/chrome; do
      if [[ -x "$candidate" && ! -d "$candidate" ]]; then CHROME="$candidate"; break 2; fi
    done
  done
  [[ -n "$CHROME" ]] || { echo "no Chrome for Testing $version in ${search_dirs[*]}: run scripts/ci/setup.sh chrome" >&2; exit 2; }
  export CHROME
fi
# Fail here if the executable exists but cannot load its system libraries.
chrome_version="$("$CHROME" --version)"
echo "Chrome: $chrome_version"
