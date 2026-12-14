# Sourced by scripts/clean-install.sh and scripts/release/resolve-matrix.sh: an npm registry on localhost that holds
# the given tarballs and proxies every other package to npm.
#
#   registry_start <folder for its files> <tarball>...     sets REGISTRY (its URL) and REGISTRY_PID
#
# A package published here is never looked up on npm (no proxy for its name), so an install from this registry
# cannot take another package of the same name or version from npm. Each tarball is published with `npm publish
# <file>` and then downloaded and compared: the registry serves the file's own bytes. The registry is verdaccio from the project's
# tools (.tools/js-tools); the caller stops it (kill "$REGISTRY_PID"). Nothing is sent anywhere but localhost.
NUC_VERDACCIO_VERSION=7.1.3

registry_tools() { # the project's .tools: this checkout's, or the main checkout's for a worktree without one
  local root tools
  root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
  tools="${NUC_TOOLS:-$root/.tools}"
  [[ -e "$tools" ]] || tools="$(dirname "$(git -C "$root" rev-parse --path-format=absolute --git-common-dir)")/.tools"
  echo "$tools"
}

registry_start() {
  local folder="$1" tools verdaccio port archive name token pattern
  shift
  tools="$(registry_tools)"
  verdaccio="$tools/js-tools/node_modules/.bin/verdaccio"
  if [[ ! -x "$verdaccio" ]]; then
    mkdir -p "$tools/js-tools"
    [[ -f "$tools/js-tools/package.json" ]] || echo '{"private":true}' > "$tools/js-tools/package.json"
    (cd "$tools/js-tools" && npm install --silent --no-audit --no-fund "verdaccio@$NUC_VERDACCIO_VERSION") || return 1
  fi
  mkdir -p "$folder"
  folder="$(cd "$folder" && pwd -P)"
  port="$(python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')"
  REGISTRY="http://localhost:$port"
  {
    echo "storage: $folder/storage"
    echo "auth:"
    echo "  htpasswd:"
    echo "    file: $folder/htpasswd"
    echo "    max_users: 1"
    echo "uplinks:"
    echo "  npmjs:"
    echo "    url: https://registry.npmjs.org/"
    echo "packages:"
    for archive in "$@"; do
      name="$(tar -xzOf "$archive" package/package.json | bun -e 'console.log(JSON.parse(await Bun.stdin.text()).name)')"
      echo "  '$name':"
      echo "    access: \$all"
      echo "    publish: \$authenticated"
    done
    # Negative consumer tests must never be rescued by a public version of a missing package.
    if [[ "${NUC_LOCAL_SCOPE_ONLY:-}" == 1 ]]; then
      echo "  '@nucss/*':"
      echo "    access: \$all"
    fi
    for pattern in "'@*/*'" "'**'"; do
      echo "  $pattern:"
      echo "    access: \$all"
      echo "    proxy: npmjs"
    done
    echo "log: { type: file, path: $folder/registry.log, level: warn }"
    echo "max_body_size: 500mb"
  } > "$folder/config.yaml"
  "$verdaccio" --config "$folder/config.yaml" --listen "localhost:$port" > "$folder/registry.out" 2>&1 &
  REGISTRY_PID=$!
  for _ in $(seq 1 90); do
    curl -fs "$REGISTRY/-/ping" >/dev/null 2>&1 && break
    kill -0 "$REGISTRY_PID" 2>/dev/null || { cat "$folder/registry.out" >&2; return 1; }
    sleep 1
  done
  curl -fs "$REGISTRY/-/ping" >/dev/null || return 1
  # npm publishes only with a token: the registry's one user, made here, used for the publishing below and nothing
  # else.
  token="$(curl -fsS -X PUT -H 'content-type: application/json' -d '{"name":"clean-install","password":"only-on-localhost"}' \
    "$REGISTRY/-/user/org.couchdb.user:clean-install" | bun -e 'console.log(JSON.parse(await Bun.stdin.text()).token ?? "")')"
  [[ -n "$token" ]] || { echo "registry: no token" >&2; return 1; }
  printf 'registry=%s/\n//localhost:%s/:_authToken=%s\n' "$REGISTRY" "$port" "$token" > "$folder/npmrc"
  local spec served
  for archive in "$@"; do
    npm publish "$archive" --registry "$REGISTRY" --userconfig "$folder/npmrc" --tag latest --loglevel error >> "$folder/publish.log" 2>&1 \
      || { tail -20 "$folder/publish.log" >&2; echo "registry: could not publish $(basename "$archive")" >&2; return 1; }
    # `npm publish <tarball>` sends the file as it is: what the registry serves is the tarball, byte for byte.
    spec="$(tar -xzOf "$archive" package/package.json | bun -e 'const m = JSON.parse(await Bun.stdin.text()); console.log(`${m.name}@${m.version}`)')"
    served="$(npm view "$spec" dist.tarball --registry "$REGISTRY" --userconfig "$folder/npmrc" 2>> "$folder/publish.log")"
    curl -fsS "$served" -o "$folder/served.tgz" && cmp -s "$folder/served.tgz" "$archive" \
      || { echo "registry: $spec is not served with the bytes of $(basename "$archive")" >&2; return 1; }
    rm -f "$folder/served.tgz"
  done
}
