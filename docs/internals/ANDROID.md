# nucss on Android

How to build and run nucss on Android, how the package plugs into NitroUI's Android build, how the Kotlin painter
is put together, and what NitroUI's Android views force it to work around. For contributors. What an app author
sees differently on Android is in [PLATFORMS.md](../PLATFORMS.md).

## Tools

`scripts/install-android-tools.sh` installs what the build needs, and `scripts/android-env.sh` sets the
environment (source it). Everything except the SDK packages and the emulator image lives in `.tools/`, so the
machine's own Java and Rust are not touched.

| Tool | Where |
|---|---|
| JDK 17 (Temurin) | `.tools/jdk-17` |
| Rust 1.100.0 with `aarch64-linux-android` and `x86_64-linux-android` | `.tools/rustup`, `.tools/cargo` |
| Gradle home | `.tools/gradle-home` |
| NDK 29.0.14206865, CMake 3.22.1 | The Android SDK, beside what is there |
| AVD `nuc-android`: Android 16 (API 36), arm64-v8a, 440 × 956 dp | `~/.android/avd` |

The AVD has the size of the iOS screenshots, so the two platforms' shots compare.

Gradle downloads plugins and libraries from Google's repository, the Gradle Plugin Portal and Maven Central. With
`NUC_MAVEN_MIRROR=1`, `scripts/ci/maven-mirror.sh` adds an init script to the Gradle home that sends the Maven
Central requests to Google's mirror of it instead (`--remove` takes it out); CI's Android job always builds so.

## Build and run

```sh
source scripts/android-env.sh
export PATH="$NUC_TOOLS/venv/bin:$PATH"     # cmake and ninja for NitroUI's own `bun install`
emulator -avd nuc-android -no-snapshot-save -no-boot-anim   # shows up as emulator-5554
scripts/build-engine-android.sh             # the engine, into packages/layout/android/arm64-v8a (or ABIS="arm64-v8a x86_64")
scripts/bench-setup.sh                      # the bench app (BENCH.md)
scripts/bench-test.sh android emulator-5554 # its tests
scripts/engine-tests-android.sh emulator-5554 # native Rust bionic/thread tests (auto-detects device ABI; pass --abi arm64-v8a|x86_64 to override)
scripts/ci/paint-jvm.sh                     # pure-JVM Kotlin painter/motion unit tests (packages/core/android/jvm-tests)
```

A Debug build by hand loads its JS from a dev server:

```sh
cd bench
./node_modules/.bin/nitro-ui android --build-only --abi arm64-v8a
adb -s emulator-5554 install -r android/app/build/outputs/apk/debug/app-debug.apk
NITRO_DEV_SERVER_URL=http://localhost:8091 ./node_modules/.bin/nitro-ui start
adb -s emulator-5554 reverse tcp:8091 tcp:8091
# launch the app with the intent extra: --es NitroUIDevServerURL http://localhost:8091
```

A Release build carries its JS: add `--release` and install `apk/release/app-release.apk`. It uses R8 and the
app's debug key.

- **Symlinks in a worktree.** The app reaches `@nucss/core` and `@nucss/layout` through `node_modules/<name>`
  symlinks that its setup script makes. They must point at this checkout's `packages/…`. NitroUI's CMake takes the
  layout provider from that directory, so a link to another checkout silently builds the other checkout's code.
- **Build times.** The first Debug build compiles Hermes and NitroUI from source: about 4 minutes and 3.8 GB in
  `.nitro/android`. A Release build takes about 2 minutes the first time and 11–16 s after a Kotlin change. The
  engine for Android builds in about 25 s from scratch.

## How the package plugs into NitroUI's build

| Part | How |
|---|---|
| Layout provider | NitroUI's runtime adds the `layoutEngine` package as a CMake subdirectory and links its target `NitroLayoutProvider`. `packages/layout/CMakeLists.txt` makes it from the prebuilt engine archive of the build's ABI. |
| Native module | NitroUI compiles the package's C++ into a static library and its Kotlin with the runtime's. |
| JNI functions | `android/nitro-ui.cmake`, NitroUI's hook, puts `android/jni/NucJni.cpp` into the runtime library itself. |
| Nodes and views | The painter and the animator are registered by node (`nuc_set_node_painter`, `nuc_set_node_animator`). `NodeViews` finds a node's view through NitroUI's `ViewState`: nucss's views are added when created; NitroUI's own views are found by walking the activity's window and every other window one of nucss's views is in (a sheet is a dialog with its own window). A view in no window is not found (a list's cell laid out ahead of a scroll): the engine holds its paint, and when one of nucss's views comes into a window the painter asks for the held paint (`nuc_deliver_held`) instead of waiting for a solve that may not come. |

Two reasons behind the table:

- The JNI file cannot be a member of the static library. The JVM finds JNI functions by name, nothing references
  them at link time, and the linker would drop the member.
- Registration is by node because NitroUI creates every node with `NLCreate(density)` and binds the node's frames
  to its own C++ object. On iOS the painter is addressed by the node's owner.

## The painter

The Kotlin painter lives canonically under `native/paint/android/src/main/java/com/nucss/paint/` (synced into
`packages/core/android/src/main/java/com/nucss/paint/`) and follows the iOS one (`native/paint/ios/Paint`) part by
part, with the same three rules:

- A view that no CSS styles is never touched.
- Each part remembers what the view had before CSS changed it and puts it back when the style goes.
- Inline wins: the engine never sends what the `style` prop or a `Text`'s own props set.

| Part | How it is drawn |
|---|---|
| Box: backgrounds, gradients, borders, radii, shadows | One `BoxDrawable` becomes the view's background. It wraps the view's own background and draws around it. |
| Outline | An `OutlineDrawable` in the view's foreground, above the children. |
| Radius and clipping | A uniform circular radius goes to NitroUI's `cornerRadius` prop, `overflow` to `clipsToBounds`. |
| Text | `TextView` properties where they exist; line height as a span with CSS's half-leading. |
| Opacity, transform | `View.alpha`; the transform properties as one matrix through `View.setAnimationMatrix` (API 29+). |
| Filter | `opacity()` multiplies the alpha; one `drop-shadow()` is a cached ALPHA_8 silhouette or downscaled `RenderNode` / render effect (API 31 for arbitrary subtrees). |

Details that are easy to get wrong:

- **Drawing order of the box**, bottom to top: outer shadows, the view's own background drawable (NitroUI keeps
  changing it from its props), the CSS background color and layers, the border, inset shadows. NitroUI's
  containers set `clipChildren = false`, so an outer shadow is not cut by the parent.
- **An outer `box-shadow` is a nine-slice mask** (`com/nucss/paint/ShadowMasks.kt`, `com/nucss/paint/ShadowSlices.kt`): the shape's corners
  and the first pixels of its straight edges, stretched between them, blurred once into an ALPHA_8 bitmap and kept
  in a 2 MB LRU keyed by the corners, the blur and the sub-pixel position. A box that moves or changes size draws
  the same bitmap in its color, so a moving shadow is not blurred again. An inset shadow, a
  `corner-shape: squircle` corner and a mask over the budget keep the path: a `RenderNode` with a blur
  `RenderEffect` on API 31 and later, a `BlurMaskFilter` before.
- **A `repeating-conic-gradient` is drawn in one pass** (`com/nucss/paint/ConicRepeatShader.kt`, `com/nucss/paint/GradientCache.kt`,
  `com/nucss/paint/GradientCacheKey.kt`): on Android 13 (API 33) and later a cached AGSL `RuntimeShader` evaluates a single
  period with 4-sample angular anti-aliasing; before API 33 or above 32 stops per period its wedges are rasterized
  once across the full integer `ceil(w) × ceil(h)` tile into an `ARGB_8888` cache and remembered on the layer draw.
  Flat spans of equal stops are not densified in Oklab/OKLCH, and a box with `background-blend-mode` or multi-layer
  repeating gradients bakes its background stack once into the same display-scaled LRU cache (8–24 MB, single-entry
  cap `budget / 4`, cleared on `TRIM_MEMORY_RUNNING_LOW`, `TRIM_MEMORY_RUNNING_CRITICAL`, and
  `>= TRIM_MEMORY_UI_HIDDEN`). Baking waits for `CacheStabilityGate` (≥ 2 draws or ≥ 120 ms unchanged) and is skipped
  while the view is scaled above 1× so animated keys do not thrash the LRU and hard stripes stay sharp under zoom.
- **A `mask-image` is cached in an `ALPHA_8` bitmap** (`com/nucss/paint/MaskMasks.kt`, `com/nucss/paint/MaskKey.kt`, `com/nucss/paint/MaskDrawable.kt`): all
  mask layers (`mask-composite`, `mask-mode: alpha | luminance`, loaded images) are rasterized once after
  `CacheStabilityGate` settles into a shared 4 MB `ALPHA_8` LRU and composited into the view's hardware layer in one
  `DST_IN` draw, without per-frame nested `saveLayer` passes. Masks backed by `Bitmap.Config.HARDWARE` drawables,
  pending async images, animating keys, or software canvases fall back to direct `saveLayer`.
- **A `drop-shadow()` avoids re-blurring invariant subtrees** (`com/nucss/paint/DropShadowDrawer.kt`, `native/paint/android/src/main/java/com/nucss/paint/DropShadowPlan.kt`,
  `com/nucss/paint/Effects.kt`): on a `CssViewGroup` with `alpha == 1` and `!clipToOutline`, when the visible subtree is made of
  opaque clipping barriers (itself, or its direct visible children when the host paints no CSS background/border/shadow
  and only carries NitroUI's empty `GradientDrawable`, including masked children reusing `MaskBitmapCache`), once
  `CacheStabilityGate` settles the silhouette is rasterized analytically at downscale `k` (`1` for `σ < 4`, `2` for
  `4 ≤ σ < 12`, `4` for `σ ≥ 12`), blurred once into a shared 4 MB `ALPHA_8` LRU, and tinted/offset at draw time;
  `onDescendantInvalidated` skips invalidation for changes strictly inside an opaque clipping barrier. Arbitrary,
  dynamic, or warming-up `CssViewGroup` subtrees draw through a `1/k`-scaled `RenderNode` blur on API 31+ (including
  `k = 1` for tight shadows), while leaf views and views with `alpha < 1` or `clipToOutline` keep
  `view.setRenderEffect(...)` ([Android performance](ANDROID-PERF.md)).
- **Radius and clipping go through NitroUI's props** because NitroUI applies its own again after every prop
  change. Radii that differ, are elliptical or round only some corners are drawn by the box drawable, and
  `cornerRadius` stays 0.
- **Children of nucss's `View` are clipped to the padding box with the inner radii**, whatever the radii
  (`CssViewGroup`), as CSS says. One of NitroUI's own views clips its children to one circular radius, and to the
  rectangle when the radii differ.
- **`overflow` with a radius cuts the view's outer shadows and outline**: NitroUI clips the whole view to its
  outline.
- **Colors are resolved when they are applied**, for the scheme the view has then, and again when the
  configuration changes. They are sRGB integers: a display-p3 color is converted and clipped.
- **A style the painter does not draw is reported once** in logcat (tag `nucss`): `clip-path`,
  `background-clip: text` and others.

The parts without `android.*` (the wire reader, color math, box geometry, under `native/paint/android/src/main/java/com/nucss/paint/`) are tested on the
JVM (`packages/core/android/jvm-tests`). The wire reader and the color math are checked against vectors that Rust
tests write (`crates/css-paint/tests/vectors`, `crates/css-compiler/tests/vectors`). The Swift tests read the same
files.

## The black window after a color scheme switch

NitroUI recreates the Activity when the system's dark mode changes. With NitroUI's own components the new window
can stay black. nucss's `View` avoids it for its own children.

- **Why the window waits.** `NitroActivity` keeps its splash screen while any visible view has a pending layout
  request, and cancels every frame until then.
- **Why a view keeps a request forever.** NitroUI's `ViewState.setFrame` lays a view out outside Android's layout
  pass: it measures the view alone and lays out its children at their last measured sizes. A child whose box
  stays the same skips its `onLayout` while its own request is cleared. Its children's requests are then left
  under an ancestor that has none, and no layout pass reaches them again. It takes two solves before Android's
  first layout pass, the second one moving a container but not its children: a safe-area inset that arrives in a
  second commit is enough.
- **What nucss does.** `CssViewGroup.onLayout`: when NitroUI lays the view out outside Android's pass, a child
  that was laid out before, has a layout request and keeps its box is measured at its size first, so that it lays
  out its own children. New children are left alone, because the frame that NitroUI gives each one next measures
  it. Measuring them too makes a mount of 1000 cards about 32 % slower on a phone.
- **Cost.** None measured: an interleaved A/B on a Galaxy A23 and the emulator shows no step slower.
- **Limit.** A parent that is one of NitroUI's own classes (its `View`, a scroll view's content view) still lays
  out its children the old way, and a screen whose views sit directly in such parents can still be held black.
  [NITRO-UI.md](NITRO-UI.md) lists it among the gaps.
- **Test.** `bench/harness/layout-requests.harness.tsx` moves a container by a second commit before the first
  layout pass, and `CssProbe.pendingLayout` must come back empty.

## Motion

Transitions and animations run from the same engine decisions as on iOS. The Kotlin host samples every running
transition and animation at each frame's time on the UI thread, and this painter draws the values.
[MOTION.md](MOTION.md), section "Android", has the design, the differences from iOS and the costs.

To see frame statistics, run `adb shell setprop log.tag.NitroCssMotion DEBUG` before the app starts. The log tag
`NitroCssMotion` then reports each run of frames: the frame callback's time, the gaps between frames and the views
resized per frame.

## Speed and profiling

- What a mount and a moving shadow cost on devices and where the time goes: [ANDROID-PERF.md](ANDROID-PERF.md).
- Timings in a Release APK and profiles with Perfetto or simpleperf: [BENCH.md](BENCH.md), "Layer 2 on Android".

## Screenshots

`scripts/capture-gallery-android.sh` captures the bench app's gallery on the emulator. `docs/screens/android/`
holds reference shots that compare page by page with the iOS ones in `docs/screens/`.

The script refuses a system font scale other than 1.0. `rem` follows the font scale on Android, as it follows the
text size on iOS, and NitroUI's own labels are sized in sp. At a scale of 0.94 every rem size and every line
height made from it is 6 % smaller, and a shot differs from the reference wherever Tailwind's rem sizes are used.

Two differences from the iOS shots are the platform's and not CSS: the window background is NitroUI's Material
one, and the text is set in Roboto, whose glyph widths and heights differ from SF's by a few percent.
