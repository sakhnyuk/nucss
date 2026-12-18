# NuCSS

NuCSS (Native Universal CSS) runs CSS in React Native Fabric and [NitroUI](https://github.com/margelo/nitro-ui) apps on iOS and Android.
Import a stylesheet and put `className` on views. A native engine handles selectors, the cascade and custom properties.

Choose one integration per app.

| App | Install and set up | Layout and rendering | iOS | Android |
|---|---|---|---|---|
| React Native Full | [`@nucss/rn`](docs/RN-FULL.md#setup) | Grid, block layout, container queries, gradients and masks | 16.0+ | API 24+ |
| React Native Lite | [`@nucss/rn-lite`](docs/RN-LITE.md#setup) | Yoga and stock React Native views | 15.1+ | API 24+ |
| NitroUI | [`@nucss/nitro-ui`](#install) | CSS components and a bundled native layout engine | 16.0+ | API 26+ |

**Tailwind CSS 4** is optional with all three. Add [`@nucss/tailwind`](packages/tailwind/README.md) at the
same version as your integration. React Native uses Metro. NitroUI uses the bundler plugin.

All three ship Android libraries for `arm64-v8a` and `x86_64`. Full and Lite require React Native Fabric
`>=0.86.3 <0.89.0`. Both install Shared automatically and work without NitroUI. Expo needs a native build. See [updating Lite or switching to Full](docs/RN-LITE.md#updating-lite).

Already using `@nucss/core` and `@nucss/layout`? [Migrate your NitroUI app](docs/MIGRATING-NITRO-UI.md).

The packages are `0.x`: APIs and behavior may change between minor versions. What works: [CSS support](docs/CSS-SUPPORT.md).
What does not yet: the [roadmap](ROADMAP.md).

**NitroUI examples.** The screens, components and performance measurements below use NitroUI.

<p>
  <img src="docs/screens/showcase-weather.png" width="30%" alt="A weather screen, light: a blue sky of gradients with a sun and a cloud over the temperature, a row of hours and the ten-day forecast's temperature bars">
  <img src="docs/screens/showcase-boarding-pass.png" width="30%" alt="A boarding pass, dark: a photo of Lisbon on top, flight fields in a grid, round notches cut into both edges, a dashed perforation and a barcode">
  <img src="docs/screens/showcase-training.png" width="30%" alt="A training summary, dark: three rings of conic arcs with round caps around a score of 72, a legend, and bars for the week's effort">
</p>

Three screens of the [showcase app](showcase/README.md), drawn in CSS: Weather and Boarding pass on an iOS simulator,
Training on an Android emulator. The boarding pass's barcode is three repeating gradients of different periods drawn
over each other:

```css
.bp-barcode {
  flex: 1;
  background-image:
    repeating-linear-gradient(90deg, oklch(0.18 0 0) 0 2px, transparent 2px 9px),
    repeating-linear-gradient(90deg, oklch(0.18 0 0) 0 1px, transparent 1px 5px),
    repeating-linear-gradient(90deg, oklch(0.18 0 0) 0 3px, transparent 3px 13px);
  background-position: 0 0, 2px 0, 5px 0;
}
```

## Themes without a React re-render

```css
:root { --surface: light-dark(white, #1c1c1e); --accent: #2563eb; }
:root[data-theme='violet'] { --accent: #7c3aed; }
.card { background: var(--surface); color: var(--accent); }
```

```ts
documentElement.setAttribute('data-theme', 'violet') // the engine restyles; React does not render
```

In React Native, a theme is usually a context or a store that every styled component re-renders from. Dark mode
needs no code: `light-dark()` and `@media (prefers-color-scheme: dark)` follow the system. Pass dynamic values into CSS
with inline custom properties (`style={{ '--progress': 0.72 }}`), scope subtrees with `<CSSScope>`, and read computed
variables per node with `useCSSVariable('--accent', ref)`.
[Values in JS and theming](docs/JS-VALUES.md).

## Elements that react to each other, without JS state

```css
.card:has(.badge) { border-color: var(--accent); }
.group:active .title { opacity: 0.6; }
.row:nth-child(even) { background: color-mix(in oklab, var(--accent) 8%, transparent); }
.row[data-state='open'] .chevron { rotate: 90deg; }
.button:disabled { opacity: 0.4; }
.field:focus-within { border-color: var(--accent); }
```

In React Native, each of these is `Pressable` or component state, an index, or props passed down to the child.
[Selectors and states](docs/SELECTORS.md).

## Animations in CSS, run natively

```css
.panel { height: 0; overflow: hidden; interpolate-size: allow-keywords; transition: height 250ms; }
.panel[data-state='open'] { height: auto; }  /* an accordion */
.toast { transition: opacity 200ms; @starting-style { opacity: 0; } }  /* fades in when it appears */
@keyframes pulse { 50% { opacity: 0.5; } }
.dot { animation: pulse 1s infinite; }
```

In React Native, this is `Animated` or an animation library, and animating to the content's height usually means
measuring it first. [Motion](docs/MOTION.md); [iOS and Android differences](docs/PLATFORMS.md).

## React Native and NitroUI styles

| Stock React Native | NuCSS in NitroUI |
|---|---|
| Text styles are set on each `Text`: only a nested `Text` inherits them | Inheritance and the cascade: set them on a parent, or write `.card .title`; specificity, `@layer`, `!important` |
| Flexbox; screen size read with `useWindowDimensions` | Block, flexbox and grid layout, with `@container`, `@media`, RTL (`dir`, `direction`, logical properties, `:dir()`) |
| Numbers in points; math in JS | `calc()`, `min()`, `max()`, `clamp()`, `%`, viewport units, `rem` that follows the system's text size, `env(safe-area-inset-*)` |
| Shadows and gradients in part; masks and color math through libraries or JS | Linear, radial and conic gradients, several and inset shadows, `mask-image`, `color-mix()`, `oklch()`, CSS system colors |
| A nested `Text` takes a `style` object | Nested `Text` styled by the cascade, through any component, with `onPress` and `:active` ([nested text](docs/TEXT.md)) |
| Platform accessibility props | Web `role`, `aria-*` and `inert` bridged to VoiceOver and TalkBack, and usable in selectors ([accessibility](docs/COMPONENTS.md#accessibility)) |
| Fonts are linked into the native projects or loaded by a library | `@font-face` in CSS ships `.ttf` / `.otf` files with the app, variable fonts too ([images and fonts](docs/FONTS-AND-IMAGES.md)) |

The defaults are CSS's: a box is `display: block`, and a flex container is a `row`. Every difference:
[From React Native](docs/FROM-REACT-NATIVE.md).

## Tailwind CSS 4

Tailwind's own compiler writes the CSS of your classes, and nucss runs it as CSS: arbitrary values (`w-[42%]`),
`group-*`, `has-[…]`, `data-[…]`, `aria-[…]`, `rtl:`, `dark:`, plus `ios:` and `android:`. The
[parity table](docs/TAILWIND-PARITY.md) compares Tailwind 4.3.5 classes on the NitroUI engine with Chrome.
[Setup and variants](packages/tailwind/README.md).

## How it is built

- **A native engine computes the styles.**
  In the NitroUI benchmark on a Galaxy A23 5G (Android 14), mounting 1000 cards in a release build takes 1.21 s with CSS classes and 1.20 s
  with NitroUI's `layout` prop, both on nucss's engine: classes cost about 1 % more on mount and are 14–20 % faster
  on relayout and padding updates.
  On an iPad Pro 11-inch (M2, iPadOS 27.2.1), under the same conditions, mounting takes 198 ms against 200 ms:
  classes match the `layout` prop on mount and are 11–32 % faster on relayout and padding updates
  ([how it is measured](docs/internals/BENCH.md)).
- **CSS is compiled at build time:** a mistake is a build error with its file and line.
- **Saving a `.css` file changes the running app** without a React render, with the dev server running.

See the [architecture](docs/internals/ARCHITECTURE.md).

## A whole component

This NitroUI component uses Grid, `:has()` and a press state.

```css
/* app.css */
:root { --accent: #5b5bd6; }
.grid { display: grid; grid-template-columns: repeat(2, 1fr); gap: 12px; padding: 16px; }
.card {
  padding: 16px;
  border: 1px solid rgb(0 0 0 / 0.1);
  border-radius: 16px;
  transition: transform 150ms;
}
.card:active { transform: scale(0.97); }
.card:has(.badge) { border-color: var(--accent); }
.title { color: var(--accent); font-weight: 600; }

@media (prefers-color-scheme: dark) {
  .card { background: #1c1c1e; color: white; }
}
```

```tsx
import { Text, View } from '@nucss/nitro-ui'
import './app.css'

export function Cards() {
  return (
    <View className="grid">
      <View className="card">
        <Text className="title">Grid</Text>
        <Text>Two equal columns</Text>
      </View>
      <View className="card">
        <Text className="title">Press me</Text>
        <Text className="badge">New</Text>
      </View>
    </View>
  )
}
```

Two cards side by side. Each shrinks while pressed, the one with a badge gets an accent border, and both follow
dark mode. No state, no event handlers, no React re-render.

## Cost

The repository pinned NitroUI 0.4.0 (`2d2f0b0d660b`) when these measurements were published.
They cover the NitroUI bench and showcase. For React Native, see [how to run the Fabric benchmark](docs/internals/BENCH.md#react-native-fabric-1000-card-benchmark).

**App size** over NitroUI's default layout engine: +3.2 MB in the iPhone binary, +3.3 MB of code in the arm64
Android APK ([how it is measured](docs/internals/SIZE.md)).

**Speed** beside NitroUI's own layout engines: 1000 cards, ms, on an iPad Pro 11-inch (M2, iPadOS 27.2.1), release
builds.

| 1000 cards | nucss, CSS classes | nucss, `layout` prop | Yoga | Starlight |
|---|---:|---:|---:|---:|
| mount | 198 | 200 | 196 | 192 |
| relayout all | 14.3 | 16.1 | 20.4 | 16.4 |
| one card changes | 13.3 | 11.3 | 15.3 | 13.3 |
| every card's padding changes | 17.4 | 25.5 | 28.9 | 24.8 |
| unmount | 8.9 | 8.3 | 8.3 | 8.3 |

On mount nucss is within 1–3 % of NitroUI's Yoga and Starlight providers with CSS classes and within 2–4 % with the
`layout` prop. On updates, nucss with CSS classes is faster than both Yoga and Starlight on `relayout all` and
`every card's padding changes` and matches Starlight on `one card changes`, while with the `layout` prop it is faster
than both on `relayout all` and `one card changes`. The columns are not the same work: the CSS classes column includes
selector matching and the cascade, and the other three render NitroUI's components with the `layout` prop.

**A theme switch:** a React render that adds the class `dark` to a dashboard screen takes 5 ms on the iOS simulator
(iPhone 16 Pro Max, iOS 27.0, on an Apple M4 Pro), in a release build with the system in light appearance, from the
render to the layout effect.

## Install

For React Native, follow the [Full](docs/RN-FULL.md#setup) or [Lite](docs/RN-LITE.md#setup) instructions.

You need what a [NitroUI app](https://github.com/margelo/nitro-ui/blob/main/packages/create-nitro-ui/README.md)
needs: Bun, Xcode for iOS, a JDK and the Android SDK with `adb` on `PATH` for Android. nucss is built for NitroUI
`~0.6.1`; apps run on iOS 16.0 and Android API 26 and up. No Rust toolchain: the CSS compiler ships as WebAssembly and
the engine prebuilt.

A new app:

```sh
bunx create-nitro-ui@0.6.1 MyApp --no-install
cd MyApp
bun add @nucss/nitro-ui
```

Merge these entries into `app.json`. Preserve the app name, other modules, settings and plugins.
The `/layout` path selects the provider bundled with `@nucss/nitro-ui`.

```json
{
  "layoutEngine": "@nucss/nitro-ui/layout",
  "modules": ["Modules/*", "node_modules/@nucss/nitro-ui"],
  "bundler": { "plugins": ["@nucss/nitro-ui/bundler"] }
}
```

Write a stylesheet, `src/app.css`:

```css
.screen { padding: calc(env(safe-area-inset-top) + 24px) 24px; }
.title { color: #5b5bd6; font-size: 28px; font-weight: 600; }
```

Use it in `src/App.tsx`:

```tsx
import { Text, View } from '@nucss/nitro-ui'
import './app.css'

export function App() {
  return (
    <View className="screen">
      <Text className="title">Hello, CSS</Text>
    </View>
  )
}
```

```sh
bun run nitro-ui prepare
bun run start               # then press i for an iOS simulator, a for Android
```

Save `src/app.css` with another color: the running app changes without a reload.

If you already use NitroUI `~0.6.1`, start at `bun add`. If you have the separate NuCSS packages,
follow the [migration guide](docs/MIGRATING-NITRO-UI.md) first.

For Tailwind CSS 4, add `@import "@nucss/tailwind";` at the top of `src/app.css` and list `"@nucss/tailwind/bundler"` as the plugin in place of
`"@nucss/nitro-ui/bundler"` ([setup](packages/tailwind/README.md)):

```sh
bun add @nucss/tailwind tailwindcss@4
```

Restart the dev server after changing the plugin.

- npm as the package manager: `npm install @nucss/nitro-ui`, then `npx nitro-ui prepare` and
  `npm run start`. With Tailwind: `npm install @nucss/tailwind tailwindcss@4` (any Tailwind v4 `^4.0.0`, or omit
  `tailwindcss` and use the version `@nucss/tailwind` resolves). NitroUI's own
  tools run in Bun under either.
- `i` builds for a booted iPhone simulator, or boots one; `a` builds for the first device `adb devices` lists. To
  choose the device, leave the dev server running and build from another terminal:
  `bun run nitro-ui ios --device <simulator UDID>` or `bun run nitro-ui android --device <adb serial>`.
- A build that stops says what to change: [troubleshooting](docs/TROUBLESHOOTING.md#the-app-does-not-build).

Next: [getting started](docs/GETTING-STARTED.md).

## Status

The packages are `0.x`: APIs and behavior may change between minor versions.

- Valid CSS that is not supported is dropped with a warning in the dev server's terminal. Text that is not CSS is a
  build error.
- Main limits: no `position: sticky` or scroll snapping; no `float`, table or multi-column layout; `clip-path` and
  `mix-blend-mode` are iOS only. See the [roadmap](ROADMAP.md).
- [All documentation](docs/README.md).
- [Report a bug or ask for CSS](https://github.com/sakhnyuk/nucss/issues/new/choose).

## How it relates to NitroUI

NitroUI renders, and owns the components and their behavior: scrolling, text input, gestures. nucss replaces its
layout engine through the layout provider contract and adds `View`, `Text`, `ScrollView`, `Image` and `TextInput`
that take `className`. NitroUI's own components keep their `layout` prop, and CSS rules that match them apply on top.
[Which component to import, and why nucss has its own](docs/COMPONENTS.md).
[What nucss uses from NitroUI](docs/internals/NITRO-UI.md).

nucss is not made or endorsed by the NitroUI team.

## Contributing

[CONTRIBUTING.md](CONTRIBUTING.md).

## Thanks

[NitroUI](https://github.com/margelo/nitro-ui) by Margelo, the layout engine
[Taffy](https://github.com/DioxusLabs/taffy), Servo's [rust-cssparser](https://github.com/servo/rust-cssparser) and
[Tailwind CSS](https://github.com/tailwindlabs/tailwindcss). The CSS names the compiler knows come from MDN's data.

## Licence

MIT.
