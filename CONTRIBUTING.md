# Contributing

Bug reports and requests for CSS help the most:
[open an issue](https://github.com/sakhnyuk/nucss/issues/new/choose).

## Rules for a change

- **CSS first, then React Native, then the platform.** Chrome is the reference for anything CSS defines. A departure
  from React Native goes into [From React Native](docs/FROM-REACT-NATIVE.md).
- **Valid CSS that is not supported is a warning** and is dropped, as a browser drops what it lacks. Text that is not
  CSS is a build error. Nothing is accepted silently and then ignored.
- **Nothing is styled by default.** A view without visual declarations looks as the host draws it.
- **Speed and size are never bought by dropping CSS or React Native behavior,** and no change is fitted to a
  benchmark.
- **A fix has a test** that fails without it. Checks and tolerances are not loosened to make a change pass.
- **Both platforms.** A change in what is drawn goes into the iOS painter (Swift) and the Android painter (Kotlin).
  Where a platform cannot draw it, the compiler's warning and the docs say so.
- **NitroUI is touched in four places:** the layout provider contract, `registerView`, a view's native object and
  layout node, and the bundler's plugin hook. Anything beyond them is listed in
  [NitroUI](docs/internals/NITRO-UI.md). NitroUI's checkout is never patched.

## How a change lands

- **A pull request to `main`.** Work on a branch; `main` takes no direct push.
- **CI must be green.** Pull requests run Linux checks for licences, lint, Rust, C++, the compiler, plugins and types.
  Pushes to `main` run the full suite. To test a branch before merging, select it under Actions → CI → Run workflow.
  The same scripts run [locally](#test).
- **One topic per pull request.**
- **Merged as one commit** (squash), so the pull request's title says what changed.

## What you need

Use [Bun](https://bun.sh) and the Rust version in `rust-toolchain.toml`. Chrome comparisons need Chrome.
NitroUI builds need CMake and Ninja. React Native apps need Node.js and npm.

- **iOS** requires macOS and Xcode. Install the Rust targets `aarch64-apple-ios` and `aarch64-apple-ios-sim`
  for devices and Apple silicon simulators. React Native also needs CocoaPods.
- **Android** requires the Android SDK. On Apple silicon run `scripts/install-android-tools.sh` and
  `source scripts/android-env.sh` in your build shell. See [Android tools](docs/internals/ANDROID.md#tools).
  For the Linux CI environment see [the workflow](.github/workflows/ci.yml) and [setup](scripts/ci/setup.sh).

## Build

Run commands from the repository root. Choose the host and target platform you need.

### React Native Fabric

Build the shared artifacts before installing a local app. The compiler script writes the WebAssembly module
into both Metro and the NitroUI bundler. The type generator can install its tools in a temporary directory.

```sh
scripts/build-compiler-wasm.sh
bun scripts/rn-types.ts
bun scripts/sync-native-shared.ts
```

Build one native library for your profile and platform. The Android examples include phones and x86_64 emulators.

| Profile | iOS | Android |
|---|---|---|
| Full | `scripts/build-rn-full-ios.sh` | `ABIS="arm64-v8a x86_64" scripts/build-rn-full-android.sh` |
| Lite | `scripts/build-rn-lite-ios.sh` | `ABIS="arm64-v8a x86_64" scripts/build-rn-lite-android.sh` |

For a Full example, continue with [Expo Showcase](apps/rn-showcase/README.md#running-locally).
The [Full](apps/rn-full-bench/) and [Lite](apps/rn-lite-bench/) benchmarks share [test code](apps/rn-bench-shared/).
[Stock React Native](apps/rn-stock-bench/) provides the baseline. To build and run the Fabric smoke tests
for both profiles, use `scripts/ci/rn-ios.sh --run-smoke` or `scripts/ci/rn-android.sh --run-smoke`
with a simulator or emulator available. These scripts build the artifacts themselves.

### NitroUI

```sh
scripts/nitro-checkout.sh           # NitroUI at the pinned commit, into third_party/
scripts/build-engine.sh             # the engine for iOS (an XCFramework)
scripts/build-engine-android.sh     # the engine for Android
scripts/build-compiler-wasm.sh      # the CSS compiler the bundler plugin runs
```

NitroUI apps: `bench/` for the tests and benchmarks, [`showcase/`](showcase/README.md) for app authors.

```sh
scripts/showcase-setup.sh                      # then, in showcase/: bun run start, bun run ios --device <UDID>
scripts/bench-setup.sh                         # add --platform android for Android
scripts/bench-test.sh ios <simulator UDID>     # the app tests; `android <serial>` for Android
```

## Test

```sh
cargo test --workspace --all-features                          # compiler, engine, wire format
(cd packages/core && bun test)                                 # the package's JavaScript
conformance/build-providers.sh                                 # then:
(cd conformance && bun compare.ts)                             # layout against Yoga and Starlight
(cd conformance/css && bun compare.ts)                         # frames against Chrome
scripts/nuc-bench                                              # speed by stage, and frames still right
bun scripts/check-docs.ts                                      # links and pages
```

CI runs the same scripts from `scripts/ci/` ([releasing](docs/internals/RELEASE.md)).

Two generated pages are checked in. Regenerate them when what they describe changes:

```sh
NUC_BLESS=1 cargo test -p css-compiler --all-features support  # docs/CSS-SUPPORT.md
(cd conformance/css && bun tailwind.ts --out ../../docs/TAILWIND-PARITY.md)
```

## Shared native sources

Native sources shared across `@nucss/core`, `@nucss/rn-lite`, and `@nucss/rn` live in two canonical directories:

- `native/paint/` — NitroUI-free iOS (`Swift`) and Android (`Kotlin`, `com.nucss.paint` / `com.nucss.motion`) painters and motion players, synced into `packages/core` and `packages/rn`.
- `native/rn-cpp/` — shared C++20 React Native Fabric layer, synced into `packages/rn-lite/cpp` and `packages/rn/cpp`.

Edit the canonical files under `native/` and synchronize the package copies:

```sh
bun scripts/sync-native-shared.ts          # copy canonical sources into packages and prune stale files
bun scripts/sync-native-shared.ts --check  # compare generated copies and check boundaries
bun scripts/sync-native-shared.ts --check-boundaries  # CI lint checks sources without generated copies
```

`@nucss/rn-shared`, `@nucss/rn-lite`, and `@nucss/rn` declarations (`types/`) are generated, not checked in: `scripts/release/pack.sh` and
`scripts/pack-for-app.sh` write them before packing, and `bun scripts/rn-types.ts` writes them by hand.

More: [architecture](docs/internals/ARCHITECTURE.md), [conformance](conformance/README.md),
[Chrome harness](conformance/css/README.md), [benchmarks](docs/internals/BENCH.md).
