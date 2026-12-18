#!/usr/bin/env bash
# The licence checks: the committed third-party notices are current and every linked crate's licence is allowed;
# the packages' versions and the dependencies between them agree; the expected file list of each package is current
# (scripts/release/expected-list.ts: cheap, so a change that adds a file to a package fails here, not only where
# the tarballs are built); the JavaScript packages the Tailwind package
# brings (needs its node_modules: scripts/ci/setup.sh nitro, skipped with a note otherwise).
source "$(dirname "$0")/common.sh"
step "Rust crates in the shipped binaries"
bun scripts/licenses/rust-notices.ts --check
step "package versions"
bun scripts/release/set-version.ts --check
bun test ./scripts/release/set-version.test.ts
step "the packages' file lists"
bun scripts/release/expected-list.ts --check
if [[ -d packages/tailwind/node_modules/@tailwindcss/node ]]; then
  step "installed JavaScript dependencies"
  bun scripts/licenses/js-licenses.ts
else
  echo "licenses: JavaScript dependencies not installed here, skipped (scripts/ci/setup.sh nitro)"
fi
