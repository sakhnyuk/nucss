# Android: what a mount and a frame cost

How long the cards bench takes on Android devices with nucss's classes and with NitroUI's `layout` prop, where the
time of a mount goes, what a moving shadow costs, and what keeps the two paths close. For contributors who work on
the Android host.

In short: mounting 1000 cards takes about the same time both ways, 1.3 s on a low-end phone. Most of it is
NitroUI's view creation. nucss's own share is the painter, and the engine is 1–2 % of the samples. An outer
`box-shadow` is blurred once and cached, so a scrolling Dashboard takes 12 ms a frame instead of 65; a
`drop-shadow()` over an animating subtree still blurs it at every frame.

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

## A moving shadow

An outer `box-shadow` is blurred once into a mask and cached ([Android.md](ANDROID.md)); a `filter: drop-shadow()` is
a render effect on the view and is blurred again whenever the view changes.

Measured on the phone (Galaxy A23 5G, Android 14), NitroUI `2d2f0b0d660b`, before and after the cache at nucss
`df785c76`:

| Scenario | Before | After |
|---|---|---|
| Dashboard, a scroll | 568 frames, 65 ms | 1,539 frames, 12 ms, 7 janky |
| Wallet, card transitions | 147 frames | 259 frames, 7 % janky |
| Boarding pass, at rest | 41 frames a second | 110 frames a second, 2 janky |

The Wallet's scroll is smooth, and its card transitions are 7 % janky after the materials below. The pass was the
worst: its `filter: drop-shadow()` and `mask-image` sat over a subtree
whose arm never stops, and Android ran the blur and the mask at every frame. The showcase's pass now draws a
`box-shadow` (which is cached) and leaves out the ticket's notches, which were the mask: 41 → 110 frames a second,
a pass switch 422 → 969 frames, opening a pass 321 → 737. Chrome 158 on the same phone draws the old CSS at 53.1
frames a second (56.5 without one 718 ms stall), so the CSS and the phone were not the limit.

On the tablet (Lenovo TB321FU, Android 16) the cache draws 1,330 frames for the Dashboard's scroll, 10 ms at the
median, and 159 for the Wallet's transitions.

A screen that keeps a `drop-shadow()` over an animation still pays for it at every frame, and so does a
`mask-image` around one. The engine's fix is after 0.1.0 ([roadmap](../../ROADMAP.md)).

## The Wallet's materials

The cards' repeating textures — the titanium's fan (720 bands of a `repeating-conic-gradient`), the weave's two
hatchings and the guilloche's two rings, blended with `soft-light` — are drawn again at every frame. The showcase
now draws one gradient a material: the Wallet's scroll went from 861 frames (43 % over 16 ms) to 1,312 (2.0 %), and
its card transitions from 171 (47 %) to 259 (7.3 %). A repeating gradient drawn once is
[on the roadmap](../../ROADMAP.md).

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
