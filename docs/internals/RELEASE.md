# Releasing

How the npm packages are built, checked and released. The five package folders are listed in
`scripts/release/packages.json`. An app author needs no Rust toolchain: every binary is inside a tarball.

## What a tarball holds

| Package | Binaries | Sources |
|---|---|---|
| main (`@nucss/nitro-ui`) | `bundler/nuc_css.wasm`, `layout/NucssEngine.xcframework` (iOS device arm64, simulator arm64 and x86_64), Android archives for `arm64-v8a` and `x86_64`, headers | TypeScript, Swift, Kotlin, C++, generated Nitro bindings, both Swift manifests and the provider's CMake and C sources |
| Tailwind (`@nucss/tailwind`) | none | CSS files and the bundler / Metro plugins |
| rn-shared (`@nucss/rn-shared`) | `metro/nuc_css.wasm`, the Metro build-time CSS compiler | TypeScript, pure-ESM web / Metro / Expo plugin / Jest JS |
| rn-lite (`@nucss/rn-lite`) | `NucssRnLite.xcframework` and Android archives for `arm64-v8a` and `x86_64` | TypeScript, pure-ESM web / Metro / Expo plugin JS, C++20 Fabric commit hook, iOS/Android specs |
| rn (`@nucss/rn`) | `NucssRn.xcframework` and Android archives for `arm64-v8a` and `x86_64` | TypeScript, pure-ESM web / Metro / Expo plugin JS, C++20 Fabric commit hook and `CssViewShadowNode`, iOS/Android `CssPaint`/`CssMotion` and specs |

- Minimum platform versions are iOS 16.0 and Android API 26 (NDK 29) for `@nucss/nitro-ui`, iOS 15.1 and Android API 24 (NDK 29) for `@nucss/rn-lite`, and iOS 16.0 and Android API 24 (NDK 29) for `@nucss/rn`.
- The NitroUI module and provider share a tarball and a version. `layout/package.json` stays private, including
  with `--publishable`. The CLI resolves this exported manifest from the app. The provider has its own native
  targets and notices. Only the parent belongs in `scripts/release/packages.json`.
- The engine archives carry no debug information ([Size](SIZE.md)).
- TypeScript is shipped as sources, as in NitroUI's own packages: NitroUI generates a native module's bindings from
  them when the app is prepared.
- The packages depend on each other at exact versions, and on NitroUI by the ranges in
  [NitroUI](NITRO-UI.md#versions-we-declare).

## Commands

| Command | What it does |
|---|---|
| `scripts/release/pack.sh` | builds every binary from scratch on the commit, then packs the five tarballs into `dist/npm` |
| `bun test ./scripts/release/tarballs.test.ts` | checks what each tarball holds |
| `bun scripts/release/expected-list.ts` | writes the expected file lists again, after a file was added to a package |
| `scripts/release/resolve-matrix.sh` | installs the tarballs with npm, bun, pnpm and yarn and checks that NitroUI's CLI code finds the layout engine, the native module and the plugin |
| `scripts/clean-install.sh --sim <UDID> --avd <AVD name>` | makes a new app by the README's commands from the tarballs and NitroUI from npm, builds and tests it |
| `bun scripts/release/set-version.ts <version>` | sets one version for the five packages, the private provider and the showcase dependencies (`--check` verifies) |
| `bun scripts/licenses/rust-notices.ts` | writes the third-party notices (`--check`: they are current and every licence is allowed) |

- **`pack.sh`** refuses a tree with uncommitted changes (`--allow-dirty` for a trial). Beside the tarballs it writes
  `SHA256SUMS`, `sizes.json` and `COMMIT`, and the engine archives with debug information into `dist/npm/debug/`.
- **`tarballs.test.ts`** compares each tarball's listing with `scripts/release/expected/<package>.txt`. It also fails
  on a path of the build machine inside a file, a slice of the wrong architecture, debug sections, a test or fixture
  among the files, or a dependency between the packages that is not the exact version.

### The file lists

`scripts/release/expected/*.txt` are generated and reviewed in the diff. A change that adds or removes a file of a
package, such as a native source or a Nitro spec, runs `bun scripts/release/expected-list.ts` and commits the lists
with it. The command needs no build, and its `--check` runs in the light CI jobs, so a stale list fails on the branch
that made it. A `files` entry that starts with `!` leaves a folder out: `!ios/Paint/Tests`.

## Local release checks

For a new release, run `bun scripts/release/set-version.ts <version>`. Also align the optional NitroUI peer in
`packages/tailwind/bun.lock`, the example tag in the publish workflow input and the three local entries
in each Fabric bench's npm lock. Preserve their `file:` paths and optional peers. Check the diff for unrelated
upgrades. In each of `apps/rn-full-bench` and `apps/rn-lite-bench`, run `npm ci --install-links`.

Use a clean commit with NitroUI checked out at the SHA in `scripts/nitro-pin`. After the host checks,
including `scripts/ci/licenses.sh` with Tailwind installed, run the following in a shell that stops on errors.

```sh
set -eu
test -z "$(git status --porcelain)"
test -z "$(git -C third_party/nitro-ui status --porcelain)"
test "$(git -C third_party/nitro-ui rev-parse HEAD)" = "$(grep -v '^#' scripts/nitro-pin | head -1)"
bun scripts/check-docs.ts --release
bun scripts/release/set-version.ts --check
bun scripts/release/expected-list.ts --check
evidence=$(mktemp -d)
out="$evidence/npm"
scripts/ci/pack.sh --publishable --out "$out"
test "$(cat "$out/COMMIT")" = "$(git rev-parse HEAD)"
(cd "$out" && shasum -a 256 -c SHA256SUMS)
scripts/release/resolve-matrix.sh
scripts/ci/install.sh "$out"
scripts/ci/rn-install.sh quick --tarballs "$out" --out "$evidence/quick"
scripts/ci/rn-install.sh quick --rn 0.86.3 --tarballs "$out" --out "$evidence/minimum"
```

Keep the evidence directory and the five archive checksums. `--publishable` controls local manifests only.
The pack job checks all five archives against the expected files, exact package versions, licences
and required binaries. Compare `sizes.json` with [Size](SIZE.md). Stop on a commit, version or checksum mismatch.

The resolution matrix stages the same built files under the package names and a test scope. Check the
bundled provider, single registration and both plugin paths with each package manager. `install.sh` checks
NitroUI setup, types, the generated provider paths and iOS and Android JS bundles with Bun and npm. The Fabric quick checks install one profile
at a time and verify its transitive Shared, first without Tailwind and then with it. They check types,
autolinking and production Metro bundles for both platforms. The local registry serves the nucss archives.
The other npm dependencies need registry access.

Use that same pack for the [Fabric release matrix](../../scripts/ci/rn-install/README.md). Build and launch both
profiles on React Native 0.86.3, 0.87.0, 0.88.2 and 0.89.1 for iOS and Android. Check Expo SDK 58 on 0.88.2 with
Android Release minification. Include bare 0.89.1 SwiftPM, SDK 59.0.5 with Router on 0.89.1
(SwiftPM and CocoaPods on iOS, R8 on Android) and a separate SDK 58 to 59 upgrade on both platforms.
Verify the SDK 59 in-place prebuild on each project. Retain the SwiftPM product graph and check
the linked module, engine and Full view and paint classes in the Release binaries.
Require all 28 Release rows and four upgrade rows. Check hot reload with Tailwind on both platforms
in bare Lite 0.88.2 and in both fresh SDK 59 profiles.
On Android a native child-added callback during ordinary Create may see the inline color. CSS must be
correct from the first displayed frame. A capture that misses it leaves the check open.

## The clean install

`scripts/clean-install.sh` checks the NitroUI part of a release. It proves that the README's steps work with the tarballs alone:

1. `create-nitro-ui`, at the NitroUI release the packages' ranges name, makes a new app in a folder outside every
   checkout.
2. The README's install command, without versions, runs against a registry on localhost that holds only nucss's
   tarballs and proxies everything else to npm. NitroUI comes from npm.
3. The script adds `layoutEngine`, the module path and the bundler plugin to `app.json`, and one `.css` file with a grid, a custom
   property and a state.
4. After preparation, the script verifies the iOS and Android provider paths, checks types and builds both JS
   bundles. On an iOS simulator and Android device, the app test reads frames through NitroUI's
   `getFrame()` and a color through `getCSSVariable`.
5. Tailwind is added to the same app, as an author adds it, and the test runs again with a Tailwind class.

These steps run without Rust, cmake or this repository on their `PATH`; the script checks that first. They need
what an author's machine has: Bun, Node with npm, Xcode, a JDK 17, and the Android SDK with `adb` on `PATH`. The
commands the script ran are in `<work>/COMMANDS.md`.

| Option | Meaning |
|---|---|
| `--pm bun` (default), `--pm npm` | the package manager that installs the app |
| `--avd <name>` | boots a virtual device for the Android part and shuts it down at the end |
| `--android <serial>` | uses a device that is already connected |
| `--variant css`, `tailwind`, `both` (default) | plain CSS, Tailwind, or the first and then the second in one app |
| `--release` | after the tests, which run in Debug builds, builds the app in Release, installs and launches it, and checks that it is running. What it draws is for a person to look at |
| `--mistakes` | first leaves `layoutEngine` out and checks that the bundler plugin, the iOS build and the Android build each stop with the sentence that names the fix |
| `--platform none` | checks preparation, provider paths, types and both JS bundles without a native build |
| `--nitro npm` (default) | NitroUI from npm |
| `--nitro pin` | packs NitroUI's packages from `scripts/nitro-pin` with NitroUI's own release script, for a pin that is not a release |
| `--ours npm` | nucss from npm too, with no registry on localhost: the same proof for a release that is out |

A release needs every cell: bun and npm, iOS and Android, Debug and Release, with `--mistakes` once.

## CI

The job IDs below match [the CI workflow](../../.github/workflows/ci.yml). Most scripts live in
[`scripts/ci/`](../../scripts/ci/). Use [setup](../../scripts/ci/setup.sh) with the targets for your job.

| Job ID | Check | Script | Runner |
|---|---|---|---|
| `changes` | What the change touches | `changes.sh` | Linux |
| `rust` | Rust tests | `rust.sh` (workspace Rust + C++20 Fabric unit tests) | Linux |
| `licenses` | Licences, workflow lint, clean tree, docs' links | `licenses.sh`, `lint.sh` (with `clean-tree.sh`, `check-docs.ts`, quarantine & reporter tests) | Linux |
| `site` | Documentation site, search index and browser tests | [Site checks](../../site/README.md) | Linux |
| `compiler` | Compiler, plugins, types | `compiler.sh`, `chrome-layout.sh` on pull requests | Linux |
| `chrome` | Chrome, provider harnesses, and nuc-bench | `chrome.sh` (M1, CDP Chrome frames, paint checks, per-node vars, `bench.sh`) | macOS |
| `pack` | Packages, and an app installed from them | `rust.sh`, `paint-tests-macos.sh`, `pack.sh`, `install.sh` | macOS |
| `app-ios` | App for an iOS simulator | `app-ios.sh` (`NUC_APP_TESTS=1` on `main` and manual runs) | macOS |
| `app-android` | App for Android | `paint-jvm.sh`, `app-android.sh` | Linux |
| `app-ios-test` | Bench and painter tests (iOS) | `app-ios-test.sh` (bench main, pixels and kit, iOS UIKit `paint-tests-ios.sh`) | macOS |
| `app-android-test` | Bench and engine tests (Android 420 dpi) | `app-android-test.sh` (KVM `x86_64` AVD at 420 dpi: bench main, pixels and kit, `engine-tests-android.sh`) | Linux |
| `rn-consumers` | Fabric npm consumers | `rn-install.sh quick` on 0.89.1 with the pack artifact | Linux |
| `rn-minimum` | React Native minimum | `rn-compat.sh check` builds Full and Lite Release on 0.86.3 from that artifact | macOS (iOS arm64), Linux (Android x86_64) |
| `rn-ios` | React Native apps on an iOS simulator | `rn-ios.sh --run-smoke` (`--showcase` on `main` and manual runs) | macOS |
| `rn-android` | React Native apps on an Android emulator | `rn-android.sh`, `android-emulator.sh`, `rn-android.sh --no-build --run-smoke` (`--showcase` on `main` and manual runs) | Linux |

Pull requests run three required Linux checks after change detection. Configure the branch ruleset with
`Rust tests`, `Compiler, plugins, types` and `Licences and workflow lint`. The last check runs even for prose alone.
For a prose-only change, GitHub counts the skipped Rust and compiler checks as passing. `changes.sh` treats Markdown
and pictures under `docs/screens/` as prose, except for `docs/CSS-SUPPORT.md`, `THIRD-PARTY-NOTICES.md` and files
under `vendor/`. If change detection fails, both build checks run.

For code changes, `Compiler, plugins, types` compares all CSS layout scenarios with headless Chrome on Linux.
A mismatch fails the check and uploads `report.json` as `chrome-layout`. The full matrix runs the same check
in the macOS Chrome job.

Pushes to `main` and manual CI runs on any branch run the entire table. A newer push supersedes an older run on
the same pull request or on `main`. Manual runs are independent. Tags do not start CI.

The Android job's Gradle resolves Maven Central through Google's mirror of it: Maven Central refuses a shared
runner's address at random (`429 Too Many Requests`), and one refused file fails a build. A CI script that runs
Gradle sets its environment with `android_env` (`scripts/ci/common.sh`), which on a runner puts
`scripts/ci/maven-central-mirror.init.gradle` into Gradle's home; `NUC_MAVEN_MIRROR=1` does the same on any machine.
The settings classpath also searches the mirror before the Gradle Plugin Portal. React Native supplies its
settings plugin through `includeBuild`, and the portal redirects the plugin's ordinary dependencies to Maven Central.
Gradle's distribution and the files it downloads are cached between runs, keyed on the app's Gradle files and the
NitroUI pin, so a run with the cache downloads none of them.

Most of each NitroUI app job is C and C++ that change only with the NitroUI pin: NitroUI's runtime and Hermes,
compiled from source. With `NUC_COMPILE_CACHE=<dir>` (`compile_cache` in `scripts/ci/common.sh`) Android builds compile
through ccache and iOS builds through Xcode's compilation caching, both storing in `<dir>`. Their keys leave out the
checkout's path, so every checkout on one machine can share one `<dir>`. In Actions, `app-ios` / `app-ios-test` and
`app-android` / `app-android-test` share keys per NitroUI pin (and Xcode version on iOS), while `rn-ios` and
`rn-android` key their compile caches on the RN apps' lockfiles. The Android showcase job builds one debug APK holding
both ABIs; the emulator test jobs build `x86_64` only.

The app-test jobs (`app-ios-test`, `app-android-test`) enforce strict harness gating (`scripts/ci/harness-report.ts`):
there are no test retries (an infrastructure-only retry runs at most once when a boot or install fails before any file
produces a `PASS`/`FAIL` line, preserving the first log as `*.attempt1.log`). Quarantined tests live in
`bench/harness/quarantine.json`; every entry must carry a GitHub issue URL and reason (validated by `lint.sh`). Any
skipped harness file fails the run unless explicitly allowed: CI passes `--allow-skipped tailwind.harness.tsx` for
`bench main` (which needs Chrome's `tailwind-record.json` export) and surfaces the skip in `$GITHUB_STEP_SUMMARY`.

Between bench main and kit, both app test jobs run the [pixel suite](BENCH.md#compare-native-pixels-with-chrome)
once on the CSS build. Missing or failed scenes fail the job. The kit suite still runs. On failure, the
`pixels-ios` or `pixels-android` artifact contains the available PNGs and JSON from this run.

The Packages job ends with `install.sh`: the clean install through JS bundling (`--platform none`), with
bun and with npm, from the tarballs the job has just packed and NitroUI from npm. Each full run checks that
an app made by the README's commands installs, prepares, type-checks and bundles. The app jobs build the showcase against
the pinned checkout; a native build against NitroUI from npm is the clean install with a platform, run before a
release.

Two things to know when a job fails:

- On Linux, `rust.sh` checks the css-motion vector file set, including the presence of `easing.txt`, decodes the
  records and compares all five binary and text pairs and `timing.txt` byte for byte. It skips only the contents
  of `easing.txt` because the platform math library can change the last digits. The vectors are written on a Mac.
  The macOS jobs and an unfiltered local test run compare all 12 files byte for byte.
- The plugins' hot-update tests wait for file events and can run out of time on a machine that is busy with other
  builds.

## Publishing

A release is built against a NitroUI release: `scripts/nitro-pin` is the commit of NitroUI's tag, and the packages'
ranges name its version ([Versions we declare](NITRO-UI.md#versions-we-declare)). `scripts/ci/release-tag.sh` refuses
a tag otherwise.

npm takes no token from this repository. Each published package requires a trusted publisher on npmjs.com: the repository
`sakhnyuk/nucss`, the workflow file `publish.yml`, the environment `npm`, allowed to run `npm stage publish` only. The
workflow's identity (OIDC) is exchanged for a short-lived token, and a staged version is not public until the packages'
owner approves it on npmjs.com with two-factor authentication.

Verify the trusted publisher for `@nucss/nitro-ui` and the other four published packages.
The private provider needs no registry entry. Local checks cannot establish registry availability
or OIDC authorization. Stop if any package lacks a token in the remote dry run, a version is already
taken, or an archive fails its version or checksum check.

1. Merge the version change and wait for the CI push run on `main` to succeed. Tag that commit as `v<version>`
   and push the tag. Release and Publish both require the latest CI push run on `main` for that exact SHA to have
   succeeded. A manual run cannot qualify. If the tag arrived early, rerun Release once the push run succeeds.
   `.github/workflows/release.yml` builds everything from scratch and attaches the tarballs, `COMMIT`, `SHA256SUMS` and the
   engine archives with debug information to a draft GitHub release.
2. Start `.github/workflows/publish.yml` from `main` with the tag, "dry run" on. Its first job downloads the draft's
   tarballs and checks them against `SHA256SUMS`; its second job, in the environment `npm`, runs
   `scripts/ci/publish.sh` only after matching the tag to the draft’s `COMMIT` and checking CI again. The dry run contacts npm without staging a release. Verify each archive against
   the release, confirm that each version is available and check that the workflow received all five tokens.
3. Start it again with "dry run" off: `npm stage publish <tarball>` for `nitro-ui`, `tailwind`, `rn-shared`,
   `rn-lite`, and `rn`. npm is given each tarball's path and sends its bytes; nothing is packed or built in the
   workflow.
4. Approve the five staged versions on npmjs.com, in the same order (`nitro-ui`, `tailwind`, `rn-shared`, `rn-lite`,
   `rn`). Both `rn-lite` and `rn` depend on `rn-shared`.
5. Publish the draft release.

If a step before 4 fails, nothing is public: delete the draft and the tag, fix by a pull request, tag again. A
version that was approved is never reused.
