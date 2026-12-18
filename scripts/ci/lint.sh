#!/usr/bin/env bash
# The tracked tree is clean (scripts/ci/clean-tree.sh: nothing of the machine it was written on); the docs' links
# and pages resolve (scripts/check-docs.ts); the workflows pass actionlint (which also runs shellcheck on their `run:`
# steps when shellcheck is installed), and every shell script parses. actionlint is a pinned release binary in
# .tools/actionlint, checked against the release's checksum file.
source "$(dirname "$0")/common.sh"
step "clean tree"
scripts/ci/clean-tree.sh
step "the docs' links and pages"
bun scripts/check-docs.ts
bun test ./scripts/check-docs.test.ts
step "benchmark fixture freshness"
bun conformance/bench/export.ts --check
step "native shared boundaries"
bun scripts/sync-native-shared.ts --check-boundaries
step "release CI checks"
scripts/ci/green-main.test.sh
step "harness quarantine and reporters"
bun scripts/ci/harness-report.ts --validate bench/harness/quarantine.json
bun test ./scripts/ci/harness-report.test.ts ./scripts/ci/rn-smoke-*.test.ts ./conformance/matrix ./scripts/ci/rn-compat/verify.test.ts ./scripts/ci/rn-install/verify.test.ts ./scripts/rn-bench-1000-report.test.ts
VERSION=1.7.9
BIN="$NUC_TOOLS/actionlint/actionlint"
if [[ ! -x "$BIN" || "$("$BIN" -version | head -1)" != "$VERSION" ]]; then
  os="$(uname -s | tr 'A-Z' 'a-z')"
  arch="$(uname -m | sed 's/x86_64/amd64/; s/aarch64/arm64/')"
  file="actionlint_${VERSION}_${os}_${arch}.tar.gz"
  base="https://github.com/rhysd/actionlint/releases/download/v$VERSION"
  mkdir -p "$NUC_TOOLS/actionlint"
  curl -fsSL "$base/$file" -o "$NUC_TOOLS/actionlint/$file"
  expected="$(curl -fsSL "$base/actionlint_${VERSION}_checksums.txt" | grep " $file\$" | cut -d' ' -f1)"
  actual="$(if command -v sha256sum >/dev/null; then sha256sum "$NUC_TOOLS/actionlint/$file"; else shasum -a 256 "$NUC_TOOLS/actionlint/$file"; fi | cut -d' ' -f1)"
  [[ -n "$expected" && "$expected" == "$actual" ]] || { echo "lint: checksum of $file does not match" >&2; exit 1; }
  tar -xzf "$NUC_TOOLS/actionlint/$file" -C "$NUC_TOOLS/actionlint" actionlint
  rm "$NUC_TOOLS/actionlint/$file"
fi
step "actionlint $("$BIN" -version | head -1)"
# xcode-27 is a GitHub-hosted image label actionlint's list may not know yet; nucss-macos is the self-hosted Mac Mini label.
cat > "$ROOT/target/actionlint.yaml" 2>/dev/null <<'YAML' || { mkdir -p "$ROOT/target"; printf 'self-hosted-runner:\n  labels:\n    - xcode-27\n    - nucss-macos\n' > "$ROOT/target/actionlint.yaml"; }
self-hosted-runner:
  labels:
    - xcode-27
    - nucss-macos
YAML
"$BIN" -config-file "$ROOT/target/actionlint.yaml" .github/workflows/*.yml
step "shell scripts parse"
status=0
while IFS= read -r file; do
  bash -n "$file" || status=1
done < <(git ls-files 'scripts/*.sh' 'scripts/**/*.sh' 'conformance/*.sh' 'vendor/taffy/*.sh' scripts/nuc-bench)
exit "$status"
