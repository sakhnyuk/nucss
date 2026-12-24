# Fabric consumers from npm tarballs

Run from a clean checkout with Bun, Node 24, npm, curl, Python 3 and tar. Use the output directory of
`scripts/ci/pack.sh`. The check verifies COMMIT against Git, SHA256SUMS, sizes and package manifests.
The React Native templates have pinned checksums. Only the requested profile, its transitive Shared and
optional Tailwind are served from a disposable loopback registry. Other npm dependencies require npm access.

## Host check

```sh
out="$PWD/dist/npm"
evidence=$(mktemp -d)
runner=scripts/ci/rn-install.sh
"$runner" quick --tarballs "$out" --out "$evidence/quick"
```

Quick checks Full and Lite separately on 0.89.1. Pass `--rn 0.86.3` for the lower bound. Each consumer
first installs one profile, then adds Tailwind and tailwindcss. Both stages run TypeScript, autolinking
and production Metro for iOS and Android. The first stage also checks valid refs and exact TypeScript
failures. The last install must fail specifically because Shared is missing. Quick leaves logs, locks,
per-step hashes and quick.json outside the checkout. It removes each temporary app, including on failure.
Choose a new output directory for a retry.

For tooling development only, quick and expo accept `--source /path/to/clean/publisher` to check an
existing pack against its own checkout. The tool and publisher revisions are recorded separately.
Staged native checks require the same revision throughout.

## Release matrix

Use a fresh work directory for each profile and React Native version. Prepare once and build each platform
separately. The build command delegates bare Release to rn-compat.sh and records artifact hashes.
Use a short absolute path, especially for Android. Choose the ABI of the target device.

```sh
rn=0.86.3
profile=full
abi=arm64-v8a
cell="$evidence/bare/$rn/$profile"
mkdir -p "$(dirname "$cell")"
"$runner" prepare --rn "$rn" --profile "$profile" --tarballs "$out" --work "$cell"
"$runner" build --work "$cell" --platform android --abi "$abi"
"$runner" build --work "$cell" --platform ios
```

Repeat for full and lite on 0.86.3, 0.87.0, 0.88.2 and 0.89.1. Launch Release without Metro.
Verify the colored strip on cold start before interacting. Read width explicitly after observing
the first frame. Use the buttons for remount, class, inline, Activity, Modal and row reuse.
Reset, Mount, Paragraphs and Layout exercise the additional visual checks. Compare stock and JSX views
and both opacity references on the same frame. Keep first-frame checks open when the capture misses
the first visible frame.

For Expo SDK 58 on 0.88.2 run each profile separately. The expo step generates both native projects
with the installed config plugin. Android builds both supported ABIs and checks Release minification.

```sh
cell="$evidence/expo/$profile"
mkdir -p "$(dirname "$cell")"
"$runner" expo --profile "$profile" --tarballs "$out" --work "$cell"
"$runner" build --work "$cell" --platform android
"$runner" build --work "$cell" --platform ios
```

Add the bare RN 0.89.1 SwiftPM control and SDK 59 rows for each profile. These commands use
disposable projects. The bare control converts a fresh Pods template with the RN CLI. The upgrade
installs SDK 58, generates both projects, preserves their configuration and lock, then updates the
same app and regenerates its native projects with SDK 59. Never point this workflow at a real app.
Each SDK 59 project then runs `expo prebuild --no-clean`. Marker files must survive in both native
directories, the iOS manager must stay the same and the ABI list must appear exactly once.
SwiftPM Release builds type-check Swift imports with and without the New Architecture flag. They
also check for one definition of the engine entry point, module and, for Full, both Fabric classes.

```sh
cell="$evidence/bare/0.89.1/swiftpm/$profile"
mkdir -p "$(dirname "$cell")"
"$runner" prepare --rn 0.89.1 --ios-manager swiftpm --profile "$profile" --tarballs "$out" --work "$cell"
"$runner" build --work "$cell" --platform ios

for manager in swiftpm cocoapods upgrade; do
  cell="$evidence/expo/59/$manager/$profile"
  mkdir -p "$(dirname "$cell")"
  if [ "$manager" = upgrade ]; then
    set -- --upgrade-from 58
  else
    set -- --ios-manager "$manager"
  fi
  "$runner" expo --sdk 59 "$@" --profile "$profile" --tarballs "$out" --work "$cell"
  "$runner" build --work "$cell" --platform ios
  if [ "$manager" != cocoapods ]; then
    "$runner" build --work "$cell" --platform android
  fi
done
```

In SDK 59, open Router checks, expand and collapse the card, go back and return. Verify the text order
and all five labels. Repeat ten cycles for Full. On iOS compare Reference with Wrapped under the native
zoom source. The stock flattened and retained views are controls. Record any upstream differences.
Android exercises navigation and expansion without the iOS-only source.

For HMR use the clean Lite project after Release. Use an available Metro port and connect the device to it.

```sh
cell="$evidence/bare/0.88.2/lite"
export RCT_METRO_PORT=8081
"$runner" debug --work "$cell" --platform android --abi "$abi"
"$runner" debug --work "$cell" --platform ios
(cd "$cell/app" && node_modules/.bin/react-native start --port "$RCT_METRO_PORT" --max-workers 2)
```

On each platform tap Hits, change the background in the .button.hot rule of styles.css, then remove that rule.
Confirm the new color, then the original button background. The counter and instance timestamp must stay
unchanged without a reload. Restore the file before switching platforms.

Repeat the two Debug commands for each `expo/59/swiftpm/$profile` cell without `--abi`. From its
`app` directory run `node_modules/.bin/expo start --port "$RCT_METRO_PORT"` and connect the installed
native app to that server. Check both edits with the same counter and instance timestamp.

## Evidence

Each preparation writes observations.json. For each platform record os, numeric density and the release
digest from result.json. For HMR add debug with the corresponding Debug digest. Set a check's status
to passed only after observing it, add notes and list evidence as objects with path relative to the cell
and sha256 of the file. Keep logs, checksums, observations and supporting files after cleaning build products.

```sh
"$runner" report --tarballs "$out" --out "$evidence"
```

The command writes matrix.json and fails on missing cells, changed evidence or unresolved checks.
