# Android: what a mount costs

How long the cards bench takes on Android devices with nucss's classes and with NitroUI's `layout` prop, where the
time of a mount goes, and what keeps the two paths close. For contributors who work on the Android host.

In short: mounting 1000 cards takes about the same time both ways, 1.3 s on a low-end phone. Most of it is
NitroUI's view creation. nucss's own share is the painter, and the engine is 1–2 % of the samples.

## How to measure

```sh
scripts/nuc-bench app-android <serial> --no-values --save-apk <file>   # build, run, keep the APK
scripts/nuc-bench app-android <serial> --no-values --apk <file>        # run a saved APK again
scripts/android-profile.sh <serial> <out dir> --apk <file> --only classes/1000
```

- The bench is the cards screen of the bench app: 200 and 1000 cards, mounted and changed by script, each step
  timed from React's render to its layout effect, median of 7 runs ([BENCH.md](BENCH.md), "Layer 2 on Android").
- The APK is a Release build with R8, installed fresh for every run, so ART's state is `verify`: no ahead-of-time
  compilation, as right after an install.
- For an A/B, save both APKs and run them interleaved, three rounds, 45 s apart. The script prints the digests of
  the installed library and dex each time.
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

## Reading a trace

The painter's trace sections (`nucss paint`, `resized`) cost a flag check when nothing records. While Perfetto
records, each section writes to the kernel's trace buffer, roughly 40 µs a section on the phone. A mount of 1000
cards makes about 8,700 of them, so its window in a trace is about 0.4 s longer than an untraced mount, and about
half of the painter's samples are the sections themselves. Compare the windows of a trace with each other, not
with untraced times.

## What keeps the class path close to the prop path

Two rules. Breaking either makes a mount grow faster than the number of views.

- **Only a view whose rules read a state gets a touch observer.** `Sheet::states_of` in `crates/css-match` tells
  the JS layer which states the rules read on a view. The classes inside `:is()` and `:where()` count: Tailwind
  writes `group-active:` as `:is(:where(.group):active *)`, and a rule like that must not make every view of the
  app read `:active`. The test is `a_state_beside_is_or_where_needs_the_classes_inside`.
- **Tracking a view is constant time.** `WeakRegistry` holds the tracked views by identity with weak keys and drops
  cleared entries through a reference queue. A list whose cards a rule reads `:active` on tracks every card, so a
  search of the list per view would make a mount quadratic. The test is `WeakRegistryTests.addingManyIsLinear`.

## Measured and not taken

- **A plain box through NitroUI's own background drawable**, to save one drawable per view (about 1.4 % of a
  mount's samples). It is not pixel-equal: NitroUI's `GradientDrawable` and nucss's path anti-alias the arcs of a
  rounded box differently.
