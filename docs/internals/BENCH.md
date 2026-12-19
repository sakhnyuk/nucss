# nuc-bench: speed by stage and correctness in one run

`nuc-bench` is the instrument for engine work (the cascade, the layout, the Taffy fork). One run tells how long
each stage of the engine takes and whether the frames and paint values are still right. It has two layers:

| Layer | What runs | What it measures |
|---|---|---|
| 1 | The engine alone on the Mac, replaying recorded scenarios. Seconds, no screen. | Each engine operation by stage; every frame and paint value against Chrome or Yoga. |
| 2 | The bench app on a simulator, an emulator or a device. | What the platform's views end up holding, and the time of the whole path in a Release build. |

## Run

```sh
scripts/nuc-bench                       # quick: every scenario, 7 repeats, about 1 s of runs plus incremental builds
scripts/nuc-bench full                  # 21 repeats
scripts/nuc-bench --json run.json       # also the raw data (run.json, and run.trace.json for the phases)
scripts/nuc-bench --filter cards-css    # scenarios whose name contains the text
scripts/nuc-bench --phases all          # the phase split of every operation, not only of the first layout
scripts/nuc-bench --no-phases           # skip the traced build
scripts/nuc-bench compare base.json new.json
scripts/nuc-bench profile cards-css/1000 [seconds]   # Time Profiler: the hottest functions, Taffy's included
scripts/nuc-bench verify                # every replayed frame is bit-equal to the recorded one
scripts/nuc-bench explain cards-css/1000 card0       # every layout call of one node's subtree (TAFFY-PERF.md)
scripts/nuc-bench export                # record the fixtures again
```

- It needs Rust (the pinned toolchain) and Bun. `export` also needs Chrome, the provider libraries
  (`conformance/build-providers.sh`), the WebAssembly compiler and NitroUI at the pin.
- The exit status is 1 when a frame or a value fails its check, or when the fixtures are older than their
  scenarios.
- On a machine shared with other builds, set `NUC_BENCH_LOCK=<lock file>`. The script waits while the file exists,
  and a report taken while it existed says so.

## What runs

The scenarios are the conformance harnesses' own, recorded. `conformance/bench/export.ts` runs the harnesses,
records every call they make to the layout provider and writes `conformance/bench/fixtures/*.json`.
`crates/nuc-bench` replays a recording in-process with native copies of the harnesses' text measure functions.
`verify` proves the replay faithful: on the commit the fixtures were exported from, every frame is bit-equal to
the frame the TypeScript harness got.

| Group | Scenarios | Expected from |
|---|---|---|
| `cards` | `cards-css/1000`: 1000 cards with classes. `cards-example/1000`: the same list with the bench app's gallery stylesheet. | Chrome; for the gallery stylesheet, the engine's own frames at export |
| `m1` | The Yoga comparison scenarios with their mutation steps, and `cards-props/1000`: the cards through NitroUI's `layout` prop. | Yoga |
| `chrome` | The Chrome harness's 315 scenarios. | Chrome |
| `tailwind` | The Tailwind classes of the gallery's Tailwind page, one scenario per utility family. | Chrome: frames and paint values |

What affects the times:

- Every node gets a frame callback, as a view has in the app, so frame and paint delivery are part of the times.
- Every scenario runs on a thread of its own at QoS user-interactive, as an app's UI thread does. A thread of
  default QoS can start on an efficiency core of a busy machine, and totals then vary two to three times between
  runs.
- `cards-css/1000` is not the same operation as `conformance/bench-all.ts --native`: the tree is the Chrome
  harness's, every node has a frame callback, and the texts tell their min-content width. On a quiet machine the
  two first layouts come out about the same.

## Correctness

Every frame of every layout pass is compared with its expectation (Chrome within 0.05 pt, Yoga within 0.001) and
with the engine's own frame at export:

| Verdict | Meaning | Fails the run |
|---|---|---|
| ok | As expected. | no |
| known difference | Differed from the expectation at export, and differs the same way. | no |
| fixed | Differed at export, matches the expectation. | no |
| changed | Differed at export, differs another way. | yes |
| regressed | Matched at export, does not match. | yes |

Paint values of the `tailwind` group get the same verdicts (`conformance/bench/check-values.ts`): the buffers that
the engine sent are compared with Chrome's `getComputedStyle` saved at export, in the value model of the Tailwind
parity check.

When an engine fix changes a frame on purpose, the frame shows as fixed or changed. Look at it, run
`scripts/nuc-bench export`, and commit the fixtures with the fix.

## Speed

For each scenario nuc-bench times the stylesheet's load, the build (every call before the first solve), the first
layout (solve and apply), the later commits of the recording, and these operations on the live tree:

| Operation | What it does |
|---|---|
| unchanged solve | Solve and apply again with nothing changed. |
| relayout all | Every node marked dirty, then a solve. |
| restyle all (sheet reloaded) | The same stylesheet loaded again: every node restyled, then a solve. |
| window resize | `nuc_set_environment` and a solve 30 pt wider. |
| remove + append a child | The last child of the node with the most children removed, a solve, appended, a solve. |
| one leaf size | Cards: the first avatar's width through the `layout` prop. |
| class of one card / text, theme class on the list | Cards: a class added. |
| press one card | Cards: `NUCStatePressed` on the first card. No rule names a card's `:active`. |
| unmount (every node destroyed) | The whole tree destroyed. |

Times are wall-clock times of the engine's calls in-process: the median and p10–p90 of the repeats. An undo
between repeats is not timed. The `chrome`, `m1` and `tailwind` groups are shown as totals.

### Phases

Every time in the operation tables comes from a build without the engine's trace. The phase split comes from a
second build with the cargo feature `trace`, run right after. Without the feature every trace macro expands to
nothing, and `scripts/nuc-bench` checks with `nm` that its untraced build has no trace code.

Read the phase tables for the shares between phases, not for their times. Tracing inflates them, per-node phases
more than bulk ones: on a quiet Mac a traced first layout is 20 % (the Tailwind fixtures) to 73 %
(`cards-css/1000`) slower. Each table prints what tracing cost in that run. Times are self times, so the phases of
a run add up to its whole time.

| Phase | Where |
|---|---|
| solve | `NLSolve` outside the phases below |
| sheet load, environment | `nuc_set_stylesheet`, `nuc_set_environment` |
| restyle walk | The walk itself: which nodes are due |
| matching | Selector matching of one node |
| style sharing | Looking up a style that an earlier node of the pass computed. Most nodes of a list stop here. |
| cascade | Ordering the matched rules, collecting their declarations |
| variables | Custom properties computed, `var()` substituted |
| css → layout style | Font size, and the declarations turned into the Taffy style |
| paint style | Visual properties |
| motion (cascade) | Transitions, animations and `@starting-style` decided in the cascade |
| take style + paint diff | The computed style taken by the node, its paint diff queued |
| containers | Size-query containers: whether a box moved |
| text refresh, paint delivery | Texts told to measure again; paint buffers sent to the painter |
| taffy block / flex / grid / leaf / hidden / out-of-flow | One Taffy algorithm on one node. A leaf's time excludes its measure callback. |
| measure callback | The host's measure function. In nuc-bench it is a few arithmetic operations. |
| frame delivery | `NLApplyLayout`: snapping and frame callbacks |
| paint after layout | Paint that needs the box, after a frame changed |
| motion tick | `nuc_motion_tick`. The fixtures do not exercise it. |

Per-node phases are also split by component kind. Under each table are the counters (solves, layout passes, nodes
restyled and shared, layout cache hits and misses, algorithm runs, measure calls, frames and paint buffers
delivered) and how many times each node is run by each algorithm, measured and restyled.
[TAFFY-PERF.md](TAFFY-PERF.md) explains the layout counters on one card.

To see inside Taffy, which has no trace points, use `scripts/nuc-bench profile <scenario> [seconds]`. It runs the
scenario under the Time Profiler and ranks the samples by self time and by inclusive time.

## Compare

`scripts/nuc-bench compare base.json new.json` lists each operation's medians, their interquartile spread, the
change and a verdict. Correctness changes between the two runs come first. The verdict is **faster** or
**slower** only when both of these hold, and `same` otherwise:

- The medians differ by more than both runs' interquartile range.
- The Mann–Whitney U test over the repeats gives p < 0.01.

`compare` refuses two runs of different modes, or with tracing in one and not in the other. For a decision, take
both runs on a quiet machine in `full` mode, and interleave A and B when the difference is small.

## Fixtures

`conformance/bench/fixtures/{cards,chrome,m1,tailwind}.json` hold, for each scenario, its calls, its stylesheets
as CSS text, and per layout pass the frames to check. nuc-bench compiles the CSS itself, so a change of the binary
stylesheet format does not make a fixture stale. The header names the repository commit, the NitroUI commit and
the Chrome version of the export.

Every `scripts/nuc-bench` run first compares a hash of each scenario's definition with the fixture's and fails
when a fixture is stale. The full Tailwind parity set is not a fixture: it stays `bun conformance/css/tailwind.ts`.

## The bench app

`bench/` is the app that layer 2 runs in: the repository's own app, like the `example/` app of a React Native
library, made from NitroUI's `create-nitro-ui` template. It is not published. It holds the app tests
(`bench/harness/`), the cards bench screen (`bench/src/bench/`) and a gallery of reference pages, one per CSS
feature group (`bench/src/gallery/`).

```sh
scripts/nitro-checkout.sh                  # NitroUI at the pin, once
scripts/build-engine.sh                    # the engine for iOS (scripts/build-engine-android.sh for Android)
scripts/build-compiler-wasm.sh             # the CSS compiler that the bundler plugin runs
scripts/bench-setup.sh                     # bench/'s npm packages, NitroUI and nucss linked in, app.json
scripts/bench-test.sh ios <simulator UDID> [file regex]    # the app tests (Debug); or: android <adb serial>
cd bench && bun run start                  # the dev server for the gallery; then: bun run ios --device <UDID>
```

The scripts that build the app compile Hermes and NitroUI from source: tens of minutes the first time, a few GB
in `bench/.nitro`. On a machine shared with other builds or measurements, run them one at a time.

### Flavors

The app is built in several flavors, as Expo's `app.config.js` picks a variant. `bench/flavors.json` holds each
flavor's `app.json` entries, and `scripts/bench-setup.sh --flavor <name>` writes `bench/app.json` from it.

| Flavor | Provider | Contains |
|---|---|---|
| `css` (default) | nucss | The gallery, the bench, the app tests. |
| `yoga`, `starlight` | NitroUI's own | The `layout`-prop variant of the bench only, nothing of nucss. |
| `kit` | nucss | The showcase's code: the Dashboard bench (`scripts/showcase-bench.sh`) and the suite `bench/harness/kit/`. |

- On iOS the probe is in every flavor, so each app runs the bench by itself when launched with `-NucBench 1`.
- On Android the probe is compiled into one Kotlin module with nucss, so the `yoga` and `starlight` builds have
  none: their bench starts with a tap on Run, shows its table only and writes no samples file.
- `kit` exists so that the showcase carries no probe and no bench. It imports the showcase's sources and needs
  `scripts/showcase-setup.sh`. Run its suite separately with `scripts/bench-test.sh ios <UDID> --kit` or
  `scripts/bench-test.sh android <serial> --kit`. Rebuild when switching flavors. Even in Debug the app reads
  the kit's SVG masks from native resources. Reusing a `css` build with `--skip-build` leaves the icons blank.

### Compare native pixels with Chrome

Run `scripts/test-pixels.sh ios <UDID>` or `scripts/test-pixels.sh android <serial>` after preparing the
CSS bench for that platform and installing the [pinned Chrome](../../scripts/ci/chrome-version).
The test uses port 18763 on localhost. It builds a Debug app by default. Use `--skip-build` only to
reuse an up-to-date CSS build. The regular app tests run separately and do not need this server.

On pushes to `main` and manual CI runs, both app test jobs reuse the CSS build after bench main and
before the kit rebuild. A failed job uploads the available PNGs and JSON from this run as `pixels-ios`
or `pixels-android`. The platform’s bench logs include the output of the pixel test.

The device and Chrome each lay out the [same boxes](../../bench/harness/pixels/scenes.ts) from the
[same CSS](../../bench/harness/pixels/scenes.css). A color marker identifies each scene. The test
checks the box positions and sizes at the device's pixel scale, then compares the whole 288 × 128 CSS
pixel region. On iOS the probe draws the scene’s view hierarchy. On Android it requests a frame, waits for
a commit on hardware-accelerated API 29+ or a draw and the next frame otherwise, then reads the window
once with PixelCopy. The overlap scene also compares four Android samples with that capture.

| Scene | What can fail | Maximum channel difference |
|---|---|---|
| `overlap` | A sibling disappears or a child escapes its parent's clip | 4 |
| `angle` | A diagonal gradient follows the wrong direction in a wide box | 6 |
| `periods` | Thin stripes disappear in a repeating gradient with 150 periods | 4 |
| `corners` | Content escapes a rounded corner or the edge moves | 4, with the arc rule below |
| `shadow` | A blurred shadow changes or its solid edge moves | 24 on 2 × 2 averages and sharp edges |

At a circular edge, two renderers can cover different fractions of a pixel. Only pixel squares intersecting
the arc qualify. Both colors must be opaque mixtures of the same foreground and background, and the
difference in estimated coverage must be less than one third. The report counts these cases under
`stats.aa`. At a sharp edge in the shadow scene the comparison also checks individual pixels before averaging.

Open the directory printed after `Pixel artifacts` under `conformance/matrix/build/`. For each scene,
compare `.chrome.png` with `.device.png` and inspect `.diff.png` for amplified differences. The JSON
records the capture rectangle, device scale, versions, layouts and first failing coordinates. Missing
or invalid images and results from a different run fail verification. To exercise the comparison and
report checks on the host, run `bun test ./conformance/matrix`.

### Adding a test

A test is a file `bench/harness/<name>.harness.tsx`, or `<name>.ios.harness.tsx` / `<name>.android.harness.tsx`
for one platform. It runs in the app through NitroUI's harness, reads views back through the probe (`CssProbe`
from `@nucss/bench`) and compares them in the form of `conformance/css/values.ts`.

- Its CSS is a probe stylesheet beside it, `<name>-probe.css`, with a class prefix of its own: every file of one
  run shares one stylesheet.
- `scripts/bench-test.sh ios <UDID> <name>` runs that file only. Options after `--` go to `nitro-ui test`.
- Do not add a gallery page for a test: a new page changes the wire guard's golden and the `cards-example`
  fixture.

`packages/nitro-ui/bundler/test/build.test.ts` needs the app set up too: it bundles the gallery's stylesheets from
`bench/`.

## Layer 2: the real app on iOS

```sh
xcrun simctl create nuc-<name> com.apple.CoreSimulator.SimDeviceType.iPhone-17-Pro com.apple.CoreSimulator.SimRuntime.iOS-27-0
scripts/nuc-bench app-ios <simulator UDID> [--json run.json] [--no-build]
```

The simulator needs no window. The command does two things:

1. **Values, in the Debug app.** The app tests run through NitroUI's test harness with nucss's provider and
   bundler plugin unchanged. The probe reads views back from UIKit, and they must equal what Chrome's
   `getComputedStyle` gives. `tailwind.harness.tsx` does this for every case of the Tailwind fixtures, with the
   engine's verdicts: equal, known difference, or a failure. A value that the probe cannot take apart is counted
   as not compared: the dashes of a styled border are separate shapes in UIKit.
2. **Timings, in a Release build** launched with `-NucBench`. The bench screen runs by itself and writes its
   samples; the script pulls them and prints a table. `--json` writes a run file that `compare` reads.

The bench screen mounts 200 and 1000 cards, with the `layout` prop and with classes, and times five steps: mount,
relayout all, one card, all cards' padding, unmount. A step is timed from the start of React's render to its
layout effect, so the time covers React, NitroUI, the engine and UIKit. Each number is the median of 7 runs.

**The probe** is `packages/bench`, a development-only Nitro module that an app for users never links. It reads a
view and its subviews back from the platform: the frame, the layer's opacity, background, corners, border, shadow
and transform, the painter's own layers, and a label's font and color.

**Signposts.** The painter marks its work as signpost intervals on iOS (subsystem `nucss`; Instruments'
os_signpost instrument turns them on while it records) and as trace sections on Android — one `paint` / `nucss paint`
interval per delivered batch (or per view on the non-batched fallback path). While nothing records,
an interval costs a flag check, 11 ns a call measured on a Mac. An engine built with its `trace` feature
(`NUC_ENGINE_FEATURES=trace scripts/build-engine.sh`) also reports its phases as intervals, named as in the phase
table.

## Layer 2 on Android

```sh
scripts/nuc-bench app-android <adb serial> [--json run.json] [--no-build] [--no-values] [--apk file] [--save-apk file] [--only classes/1000]
```

The same two parts as on iOS, on an emulator or a device:

1. **Values, in the Debug app**, with the same tests. The Android probe reads a `View`'s frame, alpha and
   matrix (its translation, rotation and scale, then its animation matrix), the model of nucss's box drawable
   (background, borders, radii, shadows) and a `TextView`'s size, weight, italics and color. A view's matrix holds
   the plane z = 0 only, so a transform is compared on those entries.
2. **Timings, in a Release APK** with R8, launched with the intent extra `NucBench`. Beside the numbers the script
   prints the digests of the installed library and dex, ART's compilation state of the app and the thermal
   status.

For an A/B of two fixed builds, `--save-apk` keeps the APK with the commit it was built from and `--apk` installs
a saved APK again. `--only` runs one case, for a profile.

It needs everything of `scripts/android-env.sh`. The values part also needs a product of
`scripts/nuc-bench export` that a fresh checkout does not have (`app-ios` needs it too).

### Profiling

The release manifest is `profileable` from the shell:

```sh
scripts/android-profile.sh <serial> <out dir> --apk <file> --only classes/1000 [--simpleperf] [--seconds 90]
.tools/venv/bin/python scripts/android-trace-report.py <out dir>/trace.pftrace [--step "mount "]
```

`android-profile.sh` records a Perfetto system trace, or simpleperf samples with call stacks, while the app runs
one case. `android-trace-report.py` takes every window of a bench step and prints the main thread's state, the
self time of every trace section in it and the garbage collector's time. It needs the venv's `perfetto`, `pandas`
and `numpy`, and Perfetto's `trace_processor_shell` in `.tools/perfetto`. [ANDROID-PERF.md](ANDROID-PERF.md) reads
such a trace of a mount.

The engine's tests that depend on the platform run on a device or emulator with
`scripts/engine-tests-android.sh [--abi arm64-v8a|x86_64] <serial> [test target …]`.

## NitroUI 1000-card benchmark

These release builds use NitroUI 0.4.0 (`2d2f0b0d660b`). The CSS column includes selector matching and
the cascade. The other columns use NitroUI's `layout` prop. The [Fabric benchmark](#react-native-fabric-1000-card-benchmark)
uses separate apps.

Times in milliseconds on an iPad Pro 11-inch (M2, iPadOS 27.2.1).

| 1000 cards | NuCSS, CSS classes | NuCSS, `layout` prop | Yoga | Starlight |
|---|---:|---:|---:|---:|
| Mount | 198 | 200 | 196 | 192 |
| Relayout all | 14.3 | 16.1 | 20.4 | 16.4 |
| One card changes | 13.3 | 11.3 | 15.3 | 13.3 |
| Every card's padding changes | 17.4 | 25.5 | 28.9 | 24.8 |
| Unmount | 8.9 | 8.3 | 8.3 | 8.3 |

On a Galaxy A23 5G (Android 14), mounting 1000 cards takes 1.21 s with CSS classes and 1.20 s with
the `layout` prop on the NuCSS engine. The CSS version takes 14–20% less time for relayout and padding updates.

In the separate showcase theme benchmark on an iPhone 16 Pro Max simulator (iOS 27.0, Apple M4 Pro,
light appearance), adding the `dark` class to the dashboard takes 5 ms from React render to layout effect.

## React Native Fabric 1000-card benchmark

Three standalone React Native Release apps (`apps/rn-full-bench` for `@nucss/rn`, `apps/rn-lite-bench` for
`@nucss/rn-lite`, and `apps/rn-stock-bench` for a stock `StyleSheet` baseline with no `@nucss/*` packages) share a
pure-TypeScript runner under `apps/rn-bench-shared/` and match the 1,000-card tree of `bench/`:

```sh
scripts/rn-bench-1000.sh android <adb serial> [--targets full,lite,stock] [--rounds 3] [--nitro-ref <json>]
scripts/rn-bench-1000.sh ios <udid> [--simulator] [--targets full,lite,stock] [--rounds 3] [--nitro-ref <json>]
```

Each target writes a JSON result (`jsCommitMs`, double-rAF `wallMs`, native commit-hook breakdown, and per-case frame
metrics) that `scripts/rn-bench-1000-report.ts` aggregates alongside whole-run Android `gfxinfo` latency and an optional
NitroUI reference run.

## React Native runtime smoke

The same two nucss bench apps also build with a second entry, `index.smoke.js`, that runs a smoke of the Fabric layer
instead of the app: a Release build with the smoke bundled in, so no Metro runs.

```sh
scripts/ci/rn-ios.sh [--targets full,lite] [--no-build] [--run-smoke [udid]] [--only <id>] [--showcase]
scripts/ci/rn-android.sh [--targets full,lite] [--no-build] [--run-smoke [serial]] [--only <id>] [--showcase]
```

Without `--run-smoke` they only build: the engine for the platform, the CSS compiler, `npm ci --install-links` from the
apps' lockfiles, and each app (iOS: `pod install` and `xcodebuild` for the simulator with `ENTRY_FILE=index.smoke.js`;
Android: `assembleRelease -PnucSmoke`). Output and logs go to `target/rn-ci/`. With `--run-smoke` they install the apps
on the simulator or device, wait for the JSON each writes (`apps/rn-bench-shared/smokeRunner.ts`), and
`scripts/ci/rn-smoke-report.ts` prints a table (also to `$GITHUB_STEP_SUMMARY`) and fails unless every expected case
passed. `rn-android.sh` starts no emulator. The full smoke's CSS sets `box-sizing: border-box` on every view, as
Tailwind's preflight does: a `content-box` view is laid out by Taffy, so without it no tree would reach Yoga
passthrough, and the stage checks that its own views are passthrough CssViews (in lite: not CssViews) before any case
runs. `--showcase` also compiles `apps/rn-showcase` (Debug) without running it; it installs as the showcase's README
does, without a lockfile, so it follows Expo's current releases within the ranges of its `package.json`.

| Case | App | What it checks |
|---|---|---|
| S1 | full | A view with no `display` is a block laid out by Yoga (`YogaBlock`, no `CssViewState`): frames and suppressed flex-item properties, with no Taffy call, foreign-leaf probe or island clone; as a flex row of three it becomes a Taffy island with the properties back, then a block again; an empty flex container stays in Yoga; the pending-metadata sweep stays linear for 200 views |
| S2 | full | Taffy islands: grid frames, `calc()`, `@container` at two widths, grid ↔ flex three times; Taffy layout calls are counted, which shows S1's zeros are live |
| S3 | full | `Text`, `ScrollView`, `Image` and `Switch` inside a grid: their sizes, text that grows, and, once the leaves' own state updates after the mount are done, no new probe for a paint-only change |
| S4 | full | A layout-only view is flattened and mounts once it has a background; NativePaint → CssPaint → NativePaint keeps the inline opacity and background on screen; `!important` beats an inline background and the inline one returns |
| S5 | full | 100 views styled in their first commit; a `<CSSScope>` variable through `useCSSVariable`; the color scheme; a root variable read right after it is set |
| S6 | full | A `FlatList` scrolled down and back, then its rows switched between NativePaint and CssPaint: each row's paint mode, state and screen color match its class |
| S7a–S7e | lite | Tailwind frames and first-commit styling; the color scheme; `:disabled` and `[data-*]`; `transitionend` after a class change; `:active` from a native touch (Android only) |
| S7f | lite, Android | Physical and logical borders through LTR → RTL → LTR, hairlines, changing inline values under CSS and restoring them when the class is removed |
| S7g | lite, Android | Border thickness after a change from one color to distinct side colors, compared with an inline React Native update and a fresh view |
| S8 | full | Icon size and position in `TouchableOpacity` and `View` columns across three sizes and implicit, flex and block display |
| S9 | full | The viewport and button center of a reopened `Modal` compared with a root modal as the opener's padding changes |

In S8, Yoga measures the icon under `TouchableOpacity`. A whole-pixel size stays exact. For a fractional
size Yoga rounds the start down and the end up, so the icon spans the ceiling of its size in pixels
or one more pixel depending on its origin. Icons inside CSS columns use the regular frame check.

Most checks read frames, the runtime's `inspectNode`, the platform view of a tag or the commit counters
of `getMetrics()`. S7f and S7g also use Android PixelCopy to read the middle row of each border box.
A color marker identifies the scene. The inner view's bounds measure the space reserved for the border
independently of the pixels. A failed comparison saves the affected area under `target/rn-ci/android/`
when the device returns the image. Look for `rn-lite-S7*.png` alongside the JSON and the smoke log.

A case fails if a check fails, the case throws or it takes over 10 s. Overflowing the runtime's
512-commit ring also fails the run.
`--only <text>` runs only the cases whose id contains it (the app reads it as `NucSmokeOnly`), and only the targets
that have such a case; a text that no case id contains stops the script before the build. The report fails a run of a
target it was not told to expect, and a result file that is not what the app writes.

## Limits

| Limit | What to use instead |
|---|---|
| Layer 1's text measure functions are stand-ins (words of 30 × 20 pt), so a measure callback's time is not a real label's. | Layer 2 measures real text. |
| Layer 1 runs on the Mac's CPU. Ratios between phases carry over to a phone; absolute times do not. | Layer 2 on a device. |
| The fixtures have no motion: a tick of a running transition is not timed. | The tick times in [MOTION.md](MOTION.md). |
| `cards-example` is expected from the engine's own frames at export, so it is a regression check only. | `cards-css` is compared with Chrome. |
| The Dashboard's `theme dark` step changes nothing when the system is in dark appearance: the tokens are `light-dark()`, so the screen is dark already. | Run it with the system in light appearance. |
| The React Native smoke checks `:active` on Android only: it starts a touch with a `MotionEvent`, and a simulator has no such entry. | `:active` on iOS is checked by hand in `apps/rn-lite-bench`. |
