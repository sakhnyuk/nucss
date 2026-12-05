# Sourced: sets CHROME to the pinned Chrome for Testing (scripts/ci/chrome-version, installed by scripts/ci/setup.sh
# into .tools/chrome) unless the caller already chose one. The harness numbers in docs/ are Chrome 158's.
if [[ -z "${CHROME:-}" ]]; then
  version="$(cat "$ROOT/scripts/ci/chrome-version")"
  CHROME=""
  # macOS: <platform>-<version>/chrome-mac-*/Google Chrome for Testing.app/Contents/MacOS/…; Linux: …/chrome-linux64/chrome
  for candidate in "$ROOT"/.tools/chrome/chrome/*"$version"*/*/*.app/Contents/MacOS/* "$ROOT"/.tools/chrome/chrome/*"$version"*/*/chrome; do
    if [[ -x "$candidate" && ! -d "$candidate" ]]; then CHROME="$candidate"; break; fi
  done
  [[ -n "$CHROME" ]] || { echo "no Chrome for Testing $version in .tools/chrome: run scripts/ci/setup.sh chrome" >&2; exit 2; }
  export CHROME
fi
echo "Chrome: $("$CHROME" --version)"
