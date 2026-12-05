# Layout provider conformance harness

Runs the same layout scenarios through several NitroUI layout providers on the host (macOS, no simulator) and
compares the frames and insets each one delivers. It compares nucss's engine with NitroUI's Yoga and Starlight
providers for views that use only NitroUI's `layout` prop. The comparison of CSS with Chrome is a separate harness:
[css/README.md](css/README.md).

A provider is any dynamic library that exports the C contract in
`third_party/nitro-ui/packages/nitro-ui-layout/include/NitroLayout/Layout.h`.

## Build

```sh
conformance/build-providers.sh   # from the repository root; needs clang, bun and NitroUI in third_party/nitro-ui
```

It writes these into `conformance/build/`, all built with `-O2`:

| Library | Built from |
|---|---|
| `libprovider-yoga.dylib` | NitroUI's Yoga provider, with the sources and flags of its `Package.swift` |
| `libprovider-starlight.dylib` | NitroUI's Starlight provider, with the sources and flags of its `Package.swift` Release configuration |
| `libprovider-css.dylib` | nucss's provider: the release static library of `crates/nucss-engine`, force-loaded into a dylib |
| `libnlshim.dylib` | a C shim (`native/nlshim.c`) for three calls `bun:ffi` cannot make, because they return structs by value |

Each provider library also contains NitroUI's `Handle.cpp` (`NLNodeFromHandle`, `NLNullNode`), as the app links it.
The script checks with `nm` that every function declared in `Layout.h` is exported. The providers' `CMakeLists.txt`
files are not used: they build static libraries, and Starlight's hides the `NL*` symbols.

## Run

```sh
cd conformance
bun compare.ts                                  # Yoga, Starlight and nucss at pixelsPerPoint 1
bun compare.ts --scale 1,3 --details            # both scales, with the first difference of each scenario
bun compare.ts --tolerance 0.01 --filter home/  # looser tolerance, a subset of the scenarios
bun compare.ts yoga=build/libprovider-yoga.dylib starlight=build/libprovider-starlight.dylib \
               taffy=/path/to/libprovider-taffy.dylib          # any number of providers
bun run.ts --provider build/libprovider-yoga.dylib --scale 1   # one provider, JSON only
```

`compare.ts` runs `run.ts` once per provider and scale, each in its own process, and prints:

- a table with one row per scenario and one column per pair of providers. A cell says `identical`,
  `same frames; deliveries differ`, or `differs` with the largest delta, the number of differing (node, pass) pairs
  and the first differing node with both values;
- a table of frame deliveries per pass, for the scenarios that change the tree;
- the row-pitch probes.

It writes `build/report.json`, and each provider's raw results to `build/results/<name>@<scale>.json`.

**The expected result.** Of 54 scenarios, nucss is identical to Yoga in 50 and to Starlight in 48. CI holds these
two counts (`scripts/ci/chrome.sh`), so a change of either is a deliberate edit there.

### Known differences

At scale 1. In each of Yoga's four rows nucss is identical to Starlight, and in each of Starlight's six it is
identical to Yoga.

| Scenario | Differs from | First difference |
|---|---|---|
| `x3/16` `flex: 1` child inside an auto-height parent | Yoga | the child's height: Yoga 272, nucss 0 |
| `x3/22` percent height inside an auto-height parent | Yoga | the height: Yoga 422, nucss 0 |
| `x3/31` padded row, child `minWidth: 50%` | Yoga | the child's width: Yoga 195, nucss 179 |
| `x3/40` image with `flexGrow: 1` and `aspectRatio` in a column | Yoga | the width: Yoga 1239, nucss 390 |
| `x3/09` absolute badge without insets inside a padded parent | Starlight | the badge's origin: Starlight 0, 0; nucss 16, 16 |
| `checklist/percent padding changes with the root width` | Starlight | the insets: Starlight 20, 19, 19, 20; nucss 19.5 each |
| `checklist/text change marks the label dirty and re-solves` | Starlight | the same frames; the deliveries differ |
| `home/example Home list, label height 61/3` | Starlight | the content's height: Starlight 910, nucss 901 |
| `home/same list, label height 20.5` | Starlight | the content's height: Starlight 910, nucss 903 |
| `home/list without the ScrollView, label height 61/3` | Starlight | the content's height: Starlight 778, nucss 901 |

## What is compared

For every pass and every mounted node: the last delivered frame and `NLGetInsets`, within the tolerance (0.001 pt by
default). The set of nodes that received a frame in each pass is compared separately, and so is the number of
redundant deliveries, where neither the frame nor the insets changed.

## How close it is to the app

`run.ts` drives a provider the way NitroUI does on iOS:

| Part | What the runner does |
|---|---|
| Bindings | `globalThis.nitroLayout` has the 35 functions and the enum constants of NitroUI's generated Static Hermes bindings. The runner reads NitroUI's lists at startup and refuses to run if they differ from its own |
| Layout props | NitroUI's own `applyLayoutProps` and `getViewLayoutNode`, imported unchanged. The view is a small fake with the fields they touch |
| Tree edits | as in `NitroRendererHostConfig.ts`: children are created before their parent, then appended; also `insertBefore`, `removeChild`, `hideInstance` and `commitUpdate` |
| Solving | after every commit, `NLSolve(root, width, height)`, then `NLApplyLayout(root)`, as `performLayout` does. A `NaN` viewport is solved like `performPortalLayout` |
| Scale | `NLCreate(scale)`, 1 by default: on iOS NitroUI creates every node with `NLCreate(1)`, so providers round to whole points; `--scale 3` shows rounding to physical pixels. On Android NitroUI passes the display density |
| Text | a leaf gets a measure callback at creation and `NLMarkDirty` twice when its text changes, as `HybridLabel` does |
| Recording | every frame callback, with `NLGetInsets` read inside it; after each pass, every mounted node's last delivered frame, `NLGetFrame` and `NLGetInsets` |

The text measure is a fake (`lib/text.ts`): `words` words of `wordWidth` points on lines of `lineHeight` points,
wrapping whole words to the available width. It applies `HybridLabel`'s constraint rules: an `Undefined` dimension
is unbounded, `Exactly` returns the given size, and `AtMost` clamps with `min`.

## Scenarios (`scenarios/`)

| File | What |
|---|---|
| `x3-idioms.ts` | 41 everyday React Native layout idioms in `layout` prop form, with 30 pt words and 18 pt lines ([their source](scenarios/x3-idioms/README.md)). None needs what the `layout` prop lacks: `display: 'none'`, `alignContent`, an explicit `flexBasis`, per-edge borders |
| `checklist.ts` | NitroUI's provider checklist (`docs/content/docs/layout-engine.mdx` in its repository), listed below |
| `home-list.ts` | the list of the Home screen of NitroUI's example app, with label heights 61/3, 20 and 20.5, and a variant without the `ScrollView`. A probe prints the row pitch |

The checklist covers: a measured text node; insertion, removal and reordering, with a new solve after each; one leaf
changed in a grid, with the deliveries per pass; a text change that marks the label dirty; an intrinsic portal root
(`NaN`, `NaN`); insets after a padding or border change, and percent padding across a root resize; hide and unhide;
removing layout props.

## Limits

- **Host only.** macOS arm64, built with Apple clang for the host, not with the iOS toolchain. Neither build uses
  `-ffast-math`, so float results should match a device for the same inputs; that is not checked on a device.
- **No UIKit.** The fake text measure reproduces `HybridLabel`'s clamping rules, not `UILabel`'s line breaking, font
  metrics or `sizeThatFits` rounding.
- **No React reconciler.** A scenario's steps are its commits. Layout-only native views (lists, navigation, the
  `NativeListCell` size overrides) are not modeled.
- **`NLDestroy` is never called.** Removed subtrees are dropped from the snapshot and leak until the process exits.
- **`NLParent`, `NLFirstChild` and `NLNextSibling` are bound but not exercised.** The renderer calls them only in
  `clearContainer`.

## Speed

```sh
bun bench-all.ts [--cards 100,1000] [--runs 15]
```

It lays out a list of cards (an avatar, a column with two texts, a badge on every third card) through each
provider's C contract, each provider in its own process; `bench.ts` is one run. Yoga, Starlight and nucss get the
tree through NitroUI's `layout` prop; nucss also gets it as classes and a stylesheet.

It reports medians in ms for building the tree, the first layout, an unchanged layout, one leaf's size changed, a
rotation, and for CSS a class change and a theme class. It also reports how many times each provider asked a text
for its size. The times include the FFI calls from Bun's JS, and the text measure is a cheap JS function. On a
device a measure is `UILabel`'s `sizeThatFits`, so the number of calls weighs more there.

`bun bench-all.ts --native` runs `build/bench-native` instead (`native/bench.c`, built by `build-providers.sh`): the
same tree and measure in C, so the times are the providers' alone. Run this once first, because it compiles the
benchmark's stylesheet:

```sh
bun bench.ts --provider build/libprovider-css.dylib --mode css --cards 1 --runs 1
```
