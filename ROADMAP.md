# Roadmap

The lists below have no delivery dates or priority order. Scrolling, text, painting and CSS describe
NitroUI unless a React Native profile is named.

For one property, selector or function, see [CSS support](docs/CSS-SUPPORT.md). If something is missing,
[open an issue](https://github.com/sakhnyuk/nucss/issues/new/choose) with the CSS you wanted to write.

## React Native Fabric

These limits affect the choice of package. They do not imply that Lite will adopt Full's layout engine or painter.

| Profile | Current limit | What to use |
|---|---|---|
| Both | Metro does not package image and font files from CSS | React Native `Image` and platform or Expo font linking |
| Both | Native text supports one text shadow | Use a single shadow and check [Android rendering](docs/RN-FULL.md#known-issues-on-android) |
| Full | `interpolate-size: allow-keywords` is dropped | Transition between explicit lengths |
| Lite | Yoga and stock views lack CSS Grid, container queries and gradient painting | Use Flexbox or [switch to Full](docs/RN-LITE.md#updating-lite) |

See [Full's current boundaries](docs/RN-FULL.md#current-boundaries) and the [Lite guide](docs/RN-LITE.md).

## Scrolling

Scrolling belongs to NitroUI; nucss styles its `ScrollView` ([scrolling](docs/SCROLL.md)).

| Planned | Current behavior |
|---|---|
| `position: sticky` | Warns; the box stays in flow |
| Scroll snapping, `overscroll-behavior` | Warn |
| Scrolling a `ScrollView` from code | None. `onScroll` reports the offset |
| `overflow: auto` that scrolls a plain `View` | Clips. Use `ScrollView` |
| `pointer-events: none` on a `ScrollView` | It still takes presses on its own area |

Also planned: panning both axes at once on Android, scroll chaining by CSS's rule.

## Text

| Planned | Current behavior |
|---|---|
| Views and images inside a text, `inline-block` | A `View` or `Image` inside a `Text` is an error |
| `::first-line`, `::first-letter` | Warn |
| `white-space-collapse` | White space stays as written, as in React Native |
| One native class for every `Text` | NitroUI's `Label` without nested texts, nucss's own label with them |
| Nested text: its own `line-height` on iOS | The line grows to the larger font's natural height |
| Nested text: decoration thickness and offset, overline | Not drawn; a debug build reports it |
| Nested text: transitions, animations, `:hover`, `:focus` | Values apply at once; the pseudo-classes do not match |

Also planned: text selection. More in [nested text](docs/TEXT.md).

## Fonts and painting

| Planned | Current behavior |
|---|---|
| Remote and `data:` font URLs, `.woff`, `.woff2` | The `src` entry is skipped, without a warning when another entry loads. When none loads: a warning, and the rule is dropped. Ship `.ttf` or `.otf` |
| `@font-face` under `@media` or `@supports`; `unicode-range`, `size-adjust`, metric overrides | Warn; dropped |
| iOS, dev server: a new font in the `font` prop of a text with nested texts | The system font until the app is rebuilt |
| `filter: blur()`, color filter functions, `backdrop-filter` | Warn. `opacity()` and `drop-shadow()` are drawn |
| `text-shadow`, `background-clip: text` | Not drawn |
| Wavy decorations | Warn; the line is drawn solid |
| `clip-path` on Android | Not drawn; a debug build reports it |

## CSS

| Planned | Current behavior |
|---|---|
| Math functions (`abs()`, `round()`, `mod()`, `sin()`, `pow()`, …), `if()`, `attr()`, `sibling-index()` | Warn; the declaration is dropped |
| `min-content`, `max-content`, `fit-content` in `min-*` and `max-*` | Warn. They work in `width`, `height`, `flex-basis` |
| `calc-size(auto)` on a stretched flex or grid item | Resolves against the content size, not the stretched size |
| Exit animations | A removed node disappears at once |
| iOS: a transition in flight in a `List` cell that is reused | The view shows the transition's end value at once. Keyframe animations keep running |
| Scroll-driven timelines | Warn; the animation does not run |
| Keeping CSS off the views of another package's component | Matching rules apply ([views of other packages](docs/THIRD-PARTY-VIEWS.md)) |

Also planned: an `<Svg>` component styled by CSS; a package of native controls, with `accent-color` and `appearance`.

Lower priority: `::before`, `::after`, `caret-color`, `user-select`, `touch-action`, `object-position`, remote
`url()` images.

Not planned: `float`, table layout, multi-column layout, `writing-mode`, anchor positioning.

## Packaging and tools

| Planned | Current behavior |
|---|---|
| The layout provider inside `@nucss/core` | The app installs `@nucss/layout` beside `@nucss/core` |
| An `armeabi-v7a` engine | `arm64-v8a` and `x86_64` |
| `armeabi-v7a` in `@nucss/rn-lite` | `arm64-v8a` and `x86_64`; the config plugin sets `reactNativeArchitectures` to them |
| Local Android setup on Linux and Windows | The installer targets Apple silicon. [CI](docs/internals/RELEASE.md) builds and tests Android on Linux |

`armeabi-v7a` in `@nucss/rn-lite` takes: the Rust target `armv7-linux-androideabi` in
`scripts/build-rn-lite-android.sh` and `scripts/install-android-tools.sh`; a `prebuilt/armeabi-v7a` archive in the
package; the ABI lists in `packages/rn-lite/android/build.gradle` and the config plugin; and a test run on a real
32-bit device or in a device farm. 32-bit `x86` is not planned.

For contributors: motion test vectors independent of the platform's math
library; a Chrome comparison of nested text that needs no device; unattended Yoga and Starlight bench builds on
Android.

## What depends on NitroUI

The full list: [NitroUI](docs/internals/NITRO-UI.md).

| In NitroUI | Effect in nucss | Upstream |
|---|---|---|
| No paging or snapping; no method that scrolls | `scroll-snap-*` warn; a `ScrollView` cannot be scrolled from code | [#741](https://github.com/margelo/nitro-ui/issues/741), [#992](https://github.com/margelo/nitro-ui/issues/992) |
| `Label` takes no nested texts | A `Text` with nested texts is nucss's own label class | [#1029](https://github.com/margelo/nitro-ui/issues/1029), drafts [#1034](https://github.com/margelo/nitro-ui/pull/1034), [#634](https://github.com/margelo/nitro-ui/pull/634) |
| Views have no accessibility props | nucss bridges `role`, `aria-*`, `disabled`, `readOnly`, and `inert` directly to UIKit and Android `ViewCompat` / `AccessibilityDelegateCompat` | [#838](https://github.com/margelo/nitro-ui/issues/838); pull requests #861, #864, #866, #874 |
| Android gestures choose no winner between a view and a view around it | A press on a nested text also runs the outer view's tap recognizer | [#813](https://github.com/margelo/nitro-ui/issues/813) |
| `View` and `TextInput` have no `disabled` or read-only props; `TextInput` has no focus events | nucss's components add `disabled` and `readOnly` and watch focus themselves | draft [#924](https://github.com/margelo/nitro-ui/pull/924) |
| The measure callback cannot ask a view for its smallest content width | The engine measures a text's widest word itself | |
| The image loader does not report a picture's size | An `Image` has no intrinsic size: set `width`, `height` or `aspect-ratio` | |
