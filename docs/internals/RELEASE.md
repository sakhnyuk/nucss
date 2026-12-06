# Releasing

How the npm packages are built, checked and published. Three packages are published; their folders are listed in
`scripts/release/packages.json`. An app author needs no Rust toolchain: every binary is inside a tarball.

## What a tarball holds

| Package | Binaries | Sources |
|---|---|---|
| layout (`@nucss/layout`) | the engine: `NucssEngine.xcframework` (iOS device arm64; simulator arm64 and x86_64) and Android archives for `arm64-v8a` and `x86_64`, with the header | the provider's `Package.swift`, `CMakeLists.txt` and one C file |
| main (`@nucss/core`) | `bundler/nuc_css.wasm`, the CSS compiler, which runs at build time | TypeScript, Swift, Kotlin, C++, the generated Nitro bindings |
| Tailwind (`@nucss/tailwind`) | none | two CSS files and the bundler plugin |

- Minimum platform versions are NitroUI's: iOS 16.0, Android API 26 (NDK 29).
- The engine archives carry no debug information ([Size](SIZE.md)).
- TypeScript is shipped as sources, as in NitroUI's own packages: NitroUI generates a native module's bindings from
  them when the app is prepared.
- The packages depend on each other at exact versions, and on NitroUI by the ranges in
  [NitroUI](NITRO-UI.md#versions-we-declare).

## Commands

| Command | What it does |
|---|---|
| `scripts/release/pack.sh` | builds every binary from scratch on the commit, then packs the three tarballs into `dist/npm` |
| `bun test scripts/release/tarballs.test.ts` | checks what each tarball holds |
| `bun scripts/release/expected-list.ts` | writes the expected file lists again, after a file was added to a package |
| `scripts/release/resolve-matrix.sh` | installs the tarballs with npm, bun, pnpm and yarn and checks that NitroUI's CLI code finds the layout engine, the native module and the plugin |
| `scripts/clean-install.sh --sim <UDID> --avd <AVD name>` | makes a new app from the tarballs, builds and tests it |
| `bun scripts/release/set-version.ts <version>` | sets one version for the three packages (`--check` verifies) |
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

## The clean install

`scripts/clean-install.sh` is the gate of a release. It proves that an author's steps work with the tarballs alone:

1. `create-nitro-ui` makes a new app in a folder outside every checkout.
2. The package manager installs from a registry on localhost that holds only nucss's and NitroUI's tarballs and
   proxies everything else to npm.
3. The script adds `layoutEngine` and the bundler plugin to `app.json`, and one `.css` file with a grid, a custom
   property, a state and a Tailwind class.
4. The app is built for an iOS simulator and for Android, and a test inside it reads frames through NitroUI's
   `getFrame()` and a color through `getCSSVariable`.

These steps run without Rust, cmake or this repository on their `PATH`; the script checks that first. They need
what an author's machine has: Bun, Node with npm, Xcode, a JDK 17, and the Android SDK with `adb` on `PATH`. The
commands the script ran are in `<work>/COMMANDS.md`.

| Option | Meaning |
|---|---|
| `--avd <name>` | boots a virtual device for the Android part and shuts it down at the end |
| `--android <serial>` | uses a device that is already connected |
| `--nitro pin` (default) | packs NitroUI's packages from `scripts/nitro-pin` with NitroUI's own release script, under a version npm does not have |
| `--nitro npm` | takes NitroUI from npm |

`--nitro pin` is the default because no NitroUI release on npm has `bundler.plugins`.

## CI

`.github/workflows/ci.yml`: every job is one script in `scripts/ci/`, so the local run and the CI run are the same
command. In a fresh checkout, run `scripts/ci/setup.sh` first.

| Job | Script | Runner |
|---|---|---|
| What the change touches | `changes.sh` | Linux |
| Rust tests | `rust.sh` | Linux |
| Licences, workflow lint, clean tree, docs' links | `licenses.sh`, `lint.sh` (with `clean-tree.sh`, `check-docs.ts`) | Linux |
| Compiler, plugins, types | `compiler.sh` | Linux |
| Chrome and provider harnesses | `chrome.sh`, with Chrome for Testing at `scripts/ci/chrome-version` | macOS |
| nuc-bench | `bench.sh` | macOS |
| Packages | `rust.sh`, `pack.sh` | macOS |
| App for an iOS simulator | `app-ios.sh` | macOS |
| App for Android | `app-android.sh` | Linux |

Every job runs on a pull request, on a push to `main` (a merged pull request), on a tag, and when the workflow is
started by hand. A push to another branch starts nothing: a branch is checked through its pull request. A new push
to a pull request cancels its older run. No job reads a secret or writes to the repository, so a pull request from
a fork runs the same jobs.

A pull request that changes prose only runs the licences and lint job alone: `changes.sh` finds every changed file
to be Markdown or a picture under `docs/screens/`, and the build and test jobs are skipped. A skipped job counts as
passed for a required check. Markdown that code reads or checks needs the build: `docs/CSS-SUPPORT.md`, a
`THIRD-PARTY-NOTICES.md`, anything under `vendor/`. If `changes.sh` fails, every job runs.

The Android job's Gradle resolves Maven Central through Google's mirror of it: Maven Central refuses a shared
runner's address at random (`429 Too Many Requests`), and one refused file fails a build. A CI script that runs
Gradle sets its environment with `android_env` (`scripts/ci/common.sh`), which on a runner puts
`scripts/ci/maven-central-mirror.init.gradle` into Gradle's home; `NUC_MAVEN_MIRROR=1` does the same on any machine.
Gradle's distribution and the files it downloads are cached between runs, keyed on the app's Gradle files and the
NitroUI pin, so a run with the cache downloads none of them.

Most of each app job is C and C++ that change only with the NitroUI pin: NitroUI's runtime and Hermes, compiled from
source. With `NUC_COMPILE_CACHE=<dir>` (`compile_cache` in `scripts/ci/common.sh`) the Android build compiles them
through ccache and the iOS build through Xcode's compilation caching, both storing in `<dir>`. Their keys leave out
the checkout's path, so every checkout on one machine can share one `<dir>`. The app jobs set it and keep `<dir>` in
the Actions cache, one per pin (and per Xcode on iOS); the first run that misses writes it, and a run of `main` writes
the one every pull request reads. The Android job builds one debug APK holding both ABIs.

Two things to know when a job fails:

- On Linux, `rust.sh` leaves out one test: css-motion's comparison with its committed vectors. `easing.txt` comes out
  different there, because the easing math goes through the platform's math library and the vectors are written on
  a Mac. The test runs in the macOS jobs and locally.
- The plugins' hot-update tests wait for file events and can run out of time on a machine that is busy with other
  builds.

## The public repository

The public repository starts from one commit with no history. `scripts/export-public.sh <dir> [--rev <rev>]` writes
the tracked tree of a commit into a new repository at `<dir>` as its only commit, on branch `main`, with no tag and
no remote, and checks that the tree object is the commit's. With `--verify` it also runs CI's scripts in the export
alone and fails if the build leaves a file git does not ignore.

## Publishing

Before the first release, NitroUI must have a release on npm with `bundler.plugins`. Then set the ranges with
`bun scripts/release/set-version.ts --nitro <its version> --nitro-core <the nitro-core it pins>`, move
`scripts/nitro-pin` to that release ([Updating the pin](NITRO-UI.md#updating-the-pin)), and run
`scripts/clean-install.sh --nitro npm`.

1. Tag `v<version>` on a commit of `main` (a version change lands there as a pull request) and push the tag.
   `.github/workflows/release.yml` builds everything from scratch and attaches the
   tarballs, `SHA256SUMS` and the engine archives with debug information to a draft GitHub release.
2. Start `.github/workflows/publish.yml` by hand with the tag: first with "dry run" on, then off. It publishes the
   release's tarballs with the repository secret `NPM_TOKEN`, the layout package first. Nothing is built there.
3. Publish the draft release.
