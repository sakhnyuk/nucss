# @nucss/rn-lite

Real CSS and Tailwind CSS 4 on stock React Native Fabric (0.82+): cascade, inheritance, CSS custom properties, `:has()`, interactive states, CSS motion, and Hot CSS reload — with zero Rust toolchain and zero dependency on `@nucss/core` or NitroUI.

```tsx
import './global.css'
import { Pressable, Text, View } from 'react-native'

export function Card() {
  return (
    <Pressable className="flex flex-row items-center gap-3 rounded-2xl bg-white p-4 shadow-sm active:scale-95 dark:bg-zinc-900 ios:pt-5">
      <View className="size-10 rounded-full bg-blue-500" />
      <Text className="text-base font-semibold text-zinc-900 dark:text-white">Hello Fabric</Text>
    </Pressable>
  )
}
```

## Compatibility

| Target | Requirement |
|---|---|
| React Native | `>= 0.82.0` with New Architecture (Fabric) enabled (verified on `0.88.2`) |
| iOS | `15.1+` (`ios-arm64` device + universal `ios-arm64_x86_64-simulator` xcframework) |
| Android | API `24+` (`arm64-v8a` and `x86_64` prebuilt static archives) |
| Expo | Development Builds with React Native `0.82+` (`npx expo prebuild` / `expo run:*` / EAS Build); not supported in Expo Go |
| Web / SSR | Expo Web, `react-native-web`, Vite, Next.js via automatic pass-through (`browser` / `default` exports) |
| Metro / Tooling | Node.js `>= 22.18.0` or Bun |

## Installation

### Bare React Native

```sh
npm install @nucss/rn-lite
cd ios && pod install
```

Autolinking (`NucssRnLite.podspec` and `react-native.config.cjs`) wires iOS and Android automatically without editing `AppDelegate.swift`, `MainApplication.kt`, or `index.js`.

### Adding Tailwind CSS 4 (optional)

Install `@nucss/tailwind` (optionally alongside `tailwindcss` `^4.0.0` for editor IntelliSense):

```sh
npm install @nucss/tailwind tailwindcss
```

### Expo Development Builds

Register the config plugin in `app.json` (or `app.config.js`) and generate native projects with `npx expo prebuild`:

```json
{
  "expo": {
    "plugins": [
      [
        "@nucss/rn-lite",
        {
          "tailwind": true,
          "cssInput": "./src/global.css"
        }
      ]
    ]
  }
}
```

The plugin validates prebuild configuration without rewriting `metro.config.js` or `babel.config.js`: it rejects `newArchEnabled: false`, checks iOS `deploymentTarget >= 15.1` and Android `minSdkVersion >= 24`, restricts Android `reactNativeArchitectures` to 64-bit ABIs, and uses `tailwind` and `cssInput` for prebuild setup diagnostics (missing or unwrapped Metro config and missing `@nucss/tailwind`).

## Configuration

### Metro (`metro.config.js`)

**Expo (`expo/metro-config`):**

```js
const { getDefaultConfig } = require('expo/metro-config')
const { withNucss } = require('@nucss/rn-lite/metro')

const config = getDefaultConfig(__dirname)

module.exports = withNucss(config)
```

**Bare React Native (`@react-native/metro-config`):**

```js
const { getDefaultConfig } = require('@react-native/metro-config')
const { withNucss } = require('@nucss/rn-lite/metro')

const config = getDefaultConfig(__dirname)

module.exports = withNucss(config)
```

`withNucss` redirects `react/jsx-runtime` and `react/jsx-dev-runtime` for app files automatically (`jsxRuntime: 'auto'`), so no edits to `babel.config.js` are required on Expo or bare React Native 0.82+. Pass `{ jsxRuntime: false }` to opt out and use `withCss()` or explicit `jsxImportSource: '@nucss/rn-lite'` instead.

### TypeScript (`tsconfig.json`)

Add `"@nucss/rn-lite/css"` to `compilerOptions.types` (or import `@nucss/rn-lite/css` in an ambient `.d.ts` file) and set `"jsxImportSource": "@nucss/rn-lite"` for `className`, `data-*`, `--*`, `contentContainerClassName`, `columnWrapperClassName`, `imageClassName`, `ListHeaderComponentClassName`, and `ListFooterComponentClassName` typings (and for non-Metro bundlers).

## Quick start

Import CSS from your root entry or directly from any component — Metro merges all imported app stylesheets into one stylesheet in module-graph order:

```css
/* src/global.css */
@import "@nucss/tailwind";

:root {
  --brand: #0a84ff;
}

.dark {
  --brand: #64d2ff;
}

.card {
  background-color: var(--brand);
  padding: 16px;
  border-radius: 12px;
}
```

```tsx
// src/App.tsx
import './global.css'
import { Text, View } from 'react-native'

export default function App() {
  return (
    <View className="card">
      <Text className="text-white font-semibold">Styled with real CSS</Text>
    </View>
  )
}
```

When `jsxImportSource` is not enabled globally, wrap individual components explicitly with `withCss()`:

```tsx
import { View } from 'react-native'
import { withCss } from '@nucss/rn-lite'

const StyledView = withCss(View)
```

## API overview

- **Multi-file CSS, Tailwind CSS 4, and Hot CSS reload:** `@nucss/rn-lite/metro` collects all imported app `.css` files in deterministic DFS module-graph order (including `@import` chains and `@nucss/tailwind`) and compiles them into one binary stylesheet via `nuc_css.wasm`. In development, edits that change compiled CSS hot-swap the active stylesheet without resetting React state; edits that leave the stylesheet unchanged are skipped.
- **Root, theming, and JS values:** `documentElement` (`classList`, `className`, `dir`, `style.setProperty('--*', ...)`, `setAttribute` for `data-*` / `aria-*` / `role` / `dir`), `setColorScheme('light' | 'dark' | 'system')`, `getColorSchemePreference()`, `useColorScheme()`, `getCSSVariable(name, target?)`, `useCSSVariable(name, target?)`, `subscribeCSSValues(listener)`, `<CSSScope>`, and `setSafeAreaInsets(insets)`.
- **Third-party Fabric targets:** `registerCssTarget(componentNames, config)` maps CSS channels (`color`, `tintColor`, `backgroundColor`, `borderColor`, `opacity`, `fontSize`, `objectFit`) to native Fabric props on third-party views (such as SVG, symbol, or liquid-glass components).
- **Composite component props:** `contentContainerClassName` (`ScrollView`, `KeyboardAvoidingView`, `FlatList`, `SectionList`), `columnWrapperClassName` (`FlatList` with `numColumns > 1`), `imageClassName` (`ImageBackground`), `ListHeaderComponentClassName`, and `ListFooterComponentClassName` preserve inline style priority over stylesheet rules.
- **CSS motion:** Native-driven `transition`, `@keyframes`, `@starting-style`, `-nuc-spring()`, and `onTransitionRun` / `onTransitionStart` / `onTransitionEnd` / `onTransitionCancel` / `onAnimationStart` / `onAnimationEnd` / `onAnimationIteration` / `onAnimationCancel` handlers.
- **Web pass-through:** On Web and SSR (`browser` and `default` package export conditions), `@nucss/rn-lite` resolves to a zero-native pure-ESM pass-through (`@nucss/rn-lite/web`) that lets the browser evaluate CSS directly, forwards DOM JSX props untouched, adapts `className` and `data-*` for `react-native-web` components (`$$css` / `dataSet`), passes standard CSS through Metro Web (`platform: 'web'`), and implements `documentElement`, `getCSSVariable`, `useCSSVariable`, `<CSSScope>`, and `useColorScheme` over DOM APIs.

## Scope compared with full CSS (`@nucss/core` / planned `@nucss/rn`)

`@nucss/rn-lite` targets stock React Native Fabric (Yoga layout and native `BaseViewProps` / `ParagraphProps`). Valid CSS that requires Taffy or a custom painter emits a build-time compiler warning and is dropped cleanly:

| Capability | `@nucss/rn-lite` (stock Fabric) | `@nucss/core` (NitroUI) / planned `@nucss/rn` |
|---|---|---|
| Flexbox, logical properties, `gap`, `aspect-ratio`, `z-index` | Yes | Yes |
| Cascade, specificity, `@layer`, `:has()`, `:is()`, `:where()`, states | Yes | Yes |
| Custom properties (`--*`), `var()`, `calc()`, `light-dark()`, 26 platform color roles | Yes | Yes |
| `outline`, `box-shadow` (outer), `filter`, `mix-blend-mode`, `transform` | Yes | Yes |
| CSS `transition`, `@keyframes`, `@starting-style`, `-nuc-spring()` | Yes | Yes |
| CSS Grid, `order`, `position: fixed/sticky`, intrinsic `min/max/fit-content` | Dropped with warning | Yes |
| `display: block`, `inline-block`, `inline-flex`, `inline`, `flow-root` | Web only: a native view is always a flex container, so write `hidden md:flex`, not `hidden md:block` | Yes |
| `@container` queries and `cq*` units | Dropped with warning | Yes |
| `background-image` gradients, `mask-*`, `clip-path`, `backdrop-filter`, inset shadows | Dropped with warning | Yes |

See the complete guide and property matrix in [docs/RN-LITE.md](https://github.com/sakhnyuk/nucss/blob/main/docs/RN-LITE.md).

## Measured release performance

Measured in Release builds of `apps/rn-lite-bench` (1,032 styled Fabric nodes, React Native `0.88.2`):

| Metric | iOS | Android |
|---|---|---|
| Full theme switch (1,032 nodes) | `1.74–1.80 ms` | `2.49–2.72 ms` |
| C++ fast-path prop clones / layout passes | `99.9%` fast-path, `0` layout | `99.9%` fast-path, `0` layout |
| Steady-state commit skip | `11.2 µs` | `33.2 µs` |
| Native Fabric shared library (`libnucss_rn_lite_fabric.so`, gzipped) | — | `901.6 KB` |

## Documentation and license

- [Full `@nucss/rn-lite` guide](https://github.com/sakhnyuk/nucss/blob/main/docs/RN-LITE.md)
- [JS values, theming, and platform colors](https://github.com/sakhnyuk/nucss/blob/main/docs/JS-VALUES.md)
- [Tailwind CSS guide](https://github.com/sakhnyuk/nucss/blob/main/docs/TAILWIND.md)
- [CSS motion guide](https://github.com/sakhnyuk/nucss/blob/main/docs/MOTION.md)

MIT — see [LICENSE](https://github.com/sakhnyuk/nucss/blob/main/packages/rn-lite/LICENSE) and [THIRD-PARTY-NOTICES.md](https://github.com/sakhnyuk/nucss/blob/main/packages/rn-lite/THIRD-PARTY-NOTICES.md).
