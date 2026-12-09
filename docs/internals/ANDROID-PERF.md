# Android: what a mount and a frame cost

How long the cards bench takes on Android devices with nucss's classes and with NitroUI's `layout` prop, where the
time of a mount goes, what a moving shadow costs, and what keeps the two paths close. For contributors who work on
the Android host.

In short: mounting 1000 cards takes about the same time both ways, 1.3 s on a low-end phone. Most of it is
NitroUI's view creation. nucss's own share is the painter, and the engine is 1–2 % of the samples. An outer
`box-shadow`, a `mask-image` layer stack, a repeating gradient stack and an invariant `filter: drop-shadow()`
silhouette are rasterized once and cached, and a dynamic `drop-shadow()` blurs at downscaled resolution, so the
Dashboard, Wallet and Boarding pass stay smooth on a low-end phone with their full CSS.

## How to measure

```sh
scripts/nuc-bench app-android <serial> --no-values --save-apk <file>   # build, run, keep the APK
scripts/nuc-bench app-android <serial> --no-values --apk <file>        # run a saved APK again
scripts/android-profile.sh <serial> <out dir> --apk <file> --only classes/1000
scripts/android-frames.sh <serial> --save-apk <file>                   # build, run FramesBench, keep APK
scripts/android-frames.sh <serial> --apk <file>                        # run a saved FramesBench APK again
```

- The mount bench is the cards screen of the bench app: 200 and 1000 cards, mounted and changed by script, each step
  timed from React's render to its layout effect, median of 7 runs ([BENCH.md](BENCH.md), "Layer 2 on Android").
- The frame bench (`NucFrames`, `bench/src/bench/FramesBench.tsx`) drives repeating gradients, a composited
  `mask-image` over an animation, a 3-card `drop-shadow()` stack over masked cards, and a dynamic `drop-shadow()`
  whose child moves, collecting `dumpsys gfxinfo ... framestats` (frame p50/p90, GPU command-issue p50/p90 and janky %).
- The APK is a Release build with R8, installed fresh for every run, so ART's state is `verify`: no ahead-of-time
  compilation, as right after an install.
- For an A/B, save both APKs and run them interleaved, three rounds, 30–45 s apart. The scripts print the digests of
  the installed library and dex (or device thermal status) each time.
- Use the emulator for shares only. Its times follow the Mac's load.

## Results

Release, 1000 cards, ms.

- Phone: Samsung Galaxy A23 5G (Snapdragon 695, Android 14), NitroUI `de71d9d594c8`. The median of three rounds of 7
  runs, with the range of the rounds.
- Tablet: Lenovo TB321FU (Snapdragon 8 Gen 3, Android 16), NitroUI `15814d51d052`. The range of two runs.

| Device | Step | `layout` prop | Classes |
|---|---|---|---|
| Phone | mount | 1326 (1319–1330) | 1284 (1279–1285) |
| Phone | relayout all | 248 (243–251) | 157 (153–160) |
| Phone | one card | 51.1 (50.6–51.6) | 69.1 (67.9–69.8) |
| Phone | all cards' padding | 292 (287–295) | 160 (160–166) |
| Phone | unmount | 14.4 (13.6–14.7) | 17.0 (16.2–17.4) |
| Tablet | mount | 249–292 | 259–292 |

At 200 cards the phone's two mounts are 242 and 251 ms.

The prop path is NitroUI's own code, so its mount is the floor for nucss. The same 1000 cards mount in 173 ms with
the prop and 197 ms with classes on the iOS simulator (iPhone 16 Pro Max, iOS 27.0, on an Apple M4 Pro). On Android
most of the time is view creation (`ViewState`, the C++ `LayoutNode`, Nitro's
hybrid objects) and the text measure function.

## Where a mount's time goes

Samples on the main thread inside 7 mounts of 1000 cards on the phone, Perfetto with call stacks at 1 kHz. The
profile is of a build at NitroUI `15814d51d052`, whose untraced mounts were 1235–1262 ms with the prop and
1224–1233 ms with classes:

| Owner | `layout` prop | Classes |
|---|---|---|
| NitroUI and Nitro: view creation, the measure function, frames | 1,488 | 1,405 |
| Hermes and JS | 515 | 557 |
| nucss's Kotlin: the painter | | 347 |
| The engine (Rust) | | 21 |

- **The painter is what classes add.** Per painted view it makes a `ViewPaint`, installs a box drawable as the
  view's background, sets a label's text styles and reads the records from the wire. It also leaves garbage: ART's
  collector ran about 135 ms per traced mount on its own threads with classes, and about 0 with the prop.
- **NitroUI's share is smaller with classes.** A text laid out by CSS is measured once, a text under the `layout`
  prop four times ([TAFFY-PERF.md](TAFFY-PERF.md)).
- **The engine's trace sections look long** (`solve`, `frame delivery`) only because they include the host's
  callbacks: NitroUI's text measure and its frame application.

## Shadows, masks and repeating gradients

Every repeating paint effect on Android is kept off the per-frame path ([ANDROID.md](ANDROID.md)):

- **Outer `box-shadow`**: blurred once into a cached `ALPHA_8` bitmap (9-patch when the box exceeds the blur margin).
- **`mask-image`**: once stable (`CacheStabilityGate`), composited once into a shared 4 MB `ALPHA_8` LRU cache
  (`MaskBitmapCache`) keyed by mask spec, box size and image-load generation, then applied with one `DST_IN` draw per
  frame (hardware-bitmap masks and animating keys draw directly via `saveLayer`).
- **`filter: drop-shadow()`**: when a `CssViewGroup`'s silhouette is invariant to inner subtree animation (an opaque
  rounded card, or a transparent wrapper over masked opaque children that clip descendants, recognizing NitroUI's empty
  `GradientDrawable`), `DropShadowDrawer` rasterizes the analytical silhouette at downscaled resolution once
  `CacheStabilityGate` settles, blurs it once into an `ALPHA_8` LRU bitmap and reuses it across frames (0 blurs/frame
  while inner content animates). When descendants can change the silhouette or a key is animating/warming up,
  `DropShadowDrawer` records the subtree into a `1/k`-scale `RenderNode` (`k = 1` for `σ < 4`, `k = 2..4` for larger
  radii) and blurs that node on GPU; leaf views and views with `alpha < 1` or `clipToOutline` keep
  `view.setRenderEffect(...)`.
- **Repeating gradients**: equal-color Oklab/OKLCH stops are not densified into 16 segments; `repeating-conic-gradient`
  renders in one GPU pass via a cached AGSL `RuntimeShader` (`ConicRepeatShader`, API 33+, 4-sample angular AA);
  multi-layer repeating or blended background stacks (such as titanium, weave and guilloche with `soft-light`) and API
  26–32 repeating conics bake once after `CacheStabilityGate` settles into a display-scaled LRU cache (`GradientCache`,
  8–24 MB, single-entry cap `budget / 4`).

### Micro-bench (`FramesBench`)

Release runs on the phone (Samsung Galaxy A23 5G, Android 14, 1080×2408, `Thermal Status: 0`, NitroUI `2d2f0b0d660b`),
comparing `398f0d1` against the cached painter with analytical Subcase B active, 6 s per scenario:

| Scenario | Before (p50 / cmd p50 / janky) | After (p50 / cmd p50 / janky) |
|---|---|---|
| `conic-fan` (720-band titanium) | 15.2 ms / 5.01 ms / 0.14 % (122 fps) | 11.7 ms / 1.09 ms / 0.00 % (122 fps) |
| `wallet-textures` (3 cards + `soft-light`) | 59.5 ms / 9.35 ms / 71.8 % (38.8 fps) | 14.2 ms / 2.07 ms / 9.09 % (71.5 fps) |
| `mask-anim` (2-layer `intersect` over anim) | 13.7 ms / 2.27 ms / 0.00 % (122 fps) | 12.7 ms / 1.88 ms / 0.00 % (122 fps) |
| `drop-shadow-static` (3 masked cards + anim) | 63.6 ms / 5.30 ms / 84.4 % (57.8 fps) | 14.4 ms / 1.98 ms / 0.00 % (122 fps) |
| `drop-shadow-dynamic` (moving child) | 14.7 ms / 2.24 ms / 0.00 % (122 fps) | 12.3 ms / 1.93 ms / 0.00 % (122 fps) |

### Showcase A/B (full CSS restored)

Release rounds comparing the simplified-CSS showcase (`398f0d1`, `box-shadow` without notches and
single-gradient Wallet cards) against the full-CSS showcase (Boarding pass `mask-image` notches + `filter:
drop-shadow()` on the analytical `ALPHA_8` path, Wallet 720-band titanium fan, weave hatchings and `soft-light`
guilloche rings) with the cached painter, NitroUI `2d2f0b0d660b`, all at `Thermal Status: 0`:

Phone (Galaxy A23 5G, Android 14, 1080×2408 — median and range of 3 rounds):

| Scenario | Simplified CSS (`398f0d1`) | Full CSS + cache |
|---|---|---|
| `pass-open` | 108.7 fps (107.8–108.7), cmd 4.45 ms, 0.39 % janky | 106.5 fps (106.4–106.6), cmd 3.47 ms, 0.31 % janky |
| `pass-switch` | 108.3 fps (108.1–111.0), cmd 6.17 ms, 10.34 % janky | 120.1 fps (119.9–120.4), cmd 3.37 ms, 0.83 % janky |
| `pass-scroll` | 121.4 fps (120.8–122.5), cmd 4.10 ms, 0.21 % janky | 121.7 fps (121.5–121.8), cmd 2.69 ms, 0.00 % janky |
| `wallet-cards` | p50 23.5 ms, cmd 4.93 ms, 3.87 % janky | p50 16.7 ms, cmd 4.36 ms, 4.95 % janky |
| `wallet-scroll` | 104.3 fps, p50 16.5 ms, cmd 3.58 ms, 2.37 % janky | 118.2 fps, p50 15.0 ms, cmd 3.13 ms, 0.39 % janky |
| `dash-scroll` | 105.2 fps, p50 12.1 ms, cmd 3.23 ms, 0.86 % janky | 106.3 fps, p50 12.2 ms, cmd 3.30 ms, 0.63 % janky |

Tablet (Lenovo TB321FU, Android 16, 1600×2560 — range of 2 interleaved rounds):

| Scenario | Simplified CSS (`398f0d1`) | Full CSS + cache (`00258f3`) |
|---|---|---|
| `pass-open` | 62.7–63.0 fps, cmd 6.06–6.61 ms, 0.23 % janky | 63.2–63.3 fps, cmd 5.45 ms, 0.22–0.23 % janky |
| `pass-switch` | cmd 7.15–7.54 ms, 0.62–0.95 % janky | cmd 4.96–5.42 ms, 0.95–1.54 % janky |
| `pass-scroll` | cmd 3.39–6.45 ms, 0.00–0.22 % janky | cmd 2.72–2.77 ms, 0.00 % janky |
| `wallet-cards` | p90 21.6–39.6 ms, cmd 4.60–6.62 ms, 3.24–3.95 % janky | p90 20.4–22.1 ms, cmd 4.04–5.08 ms, 3.91–4.17 % janky |
| `wallet-scroll` | p50 13.7–15.3 ms, cmd 2.92–3.36 ms, 0.71–0.73 % janky | p50 12.6–13.6 ms, cmd 2.72–3.28 ms, 0.72–0.86 % janky |
| `dash-scroll` | cmd 2.63–2.66 ms, 0.12–0.60 % janky | cmd 2.71–2.75 ms, 0.57–0.59 % janky |

## Reading a trace

Batched deliveries wrap each paint/resize flush in one `nucss paint` trace section (`NucNative.paintBatch`); per-node
fallback deliveries (such as motion-interleaved updates) emit per-view `nucss paint` / `nucss resized` sections. Each
section costs a flag check when nothing records. While Perfetto records, each section writes to the kernel's trace
buffer, roughly 40 µs a section on the phone. Compare the windows of a trace with each other, not with untraced times.

## What keeps the class path close to the prop path

Four rules keep mount and restyle overhead linear and allocation-light:

- **Only a view whose rules read a state gets a touch observer.** `Sheet::states_of` in `crates/css-match` tells
  the JS layer and native view initializers which states the rules read on a view. The classes inside `:is()` and
  `:where()` count: Tailwind writes `group-active:` as `:is(:where(.group):active *)`, and a rule like that must not
  make every view of the app read `:active`. The test is `a_state_beside_is_or_where_needs_the_classes_inside`.
- **Tracking a view is constant time.** `WeakRegistry` holds the tracked views by identity with weak keys and drops
  cleared entries through a reference queue. A list whose cards a rule reads `:active` on tracks every card, so a
  search of the list per view would make a mount quadratic. The test is `WeakRegistryTests.addingManyIsLinear`.
- **Skia and painter state stay lazy until drawn or needed.** `BoxDrawable` allocates `Path`, shadow/layer/border lists,
  and cache stability gates lazily in `build()` and shares main-thread `Paint` instances. `ViewPaint` lives directly on
  `CssViewGroup` and `CssTextView`, registers in `dynamicPaints` only when values or motion depend on theme traits, and
  streams primitive wire records directly into primitive fields in `BoxStyle` and `LabelText` without intermediate
  `StyleRecord` or `HashMap` allocations.
- **Node lookup and font styling avoid boxing and repeated work.** `NodeViews` stores nodes in `LongSparseArray`,
  `CssFonts.styled()` caches styled `Typeface` instances, and `Colors.traits()` skips the ancestor walk when no view
  declares an explicit `color-scheme`.

## Measured and not taken

- **A plain box through NitroUI's own background drawable**, to save one drawable per view (about 1.4 % of a
  mount's samples). It is not pixel-equal: NitroUI's `GradientDrawable` and nucss's path anti-alias the arcs of a
  rounded box differently.
- **Caching `drop-shadow()` in a `RenderNode` with `setUseCompositingLayer(true)` + `RenderEffect`**. HWUI on Adreno
  619 (Galaxy A23 5G) still re-evaluates the blur on every frame of an animating sibling (`drop-shadow-static`: 68.5
  fps, 53.8 ms p50, 62.8 % jank), whereas the cached downscaled `ALPHA_8` bitmap reaches 122 fps and 0 % jank.
- **Drawing `drop-shadow()` in `CssViewGroup.draw` when `view.alpha < 1` or `clipToOutline` is set**. Android's
  implicit compositing layer for `alpha < 1` clips pixels drawn outside the view's own bounds even with
  `hasOverlappingRendering = false`, so those views stay on `view.setRenderEffect(...)`.
- **A fixed 8 MB `GradientCache` budget across all screens**. On a 1600×2560 tablet, three full-width Wallet cards
  occupy ~17.5 MB, thrashing an 8 MB cache on every card transition (130.5 ms p90, 29.7 % jank); scaling the budget to
  display area (8–24 MB) keeps all three cards resident (20.4–22.1 ms p90, 3.9–4.2 % jank).
