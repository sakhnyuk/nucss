# @nucss/rn-lite

Lite keeps React Native's Yoga layout and native views. Use CSS for flexbox, variables, selectors, themes and motion.
The native libraries are prebuilt. You need neither Rust nor NitroUI.

## Compatibility

| Target | Requirement |
|---|---|
| React Native | Fabric (New Architecture), `>=0.86.3 <0.90.0` on both iOS and Android |
| iOS | 15.1+ (arm64 device, arm64 or x86_64 simulator) |
| Android | API 24+, `arm64-v8a` and `x86_64` only |
| Metro | Node.js 22.18.0 or newer, subject to the app's own requirements |
| Expo | Native builds with SDK 58 (RN 0.88.2) or SDK 59 (RN 0.89.1). Expo Go lacks the native module. |
| Web / SSR | Browser and default exports pass CSS through to the web |

## Installation

Install one native runtime per app. Remove `@nucss/rn` or `@nucss/nitro-ui` before switching.
npm installs the matching `@nucss/rn-shared` automatically, including the CSS compiler that runs in Metro.
See [updating Lite or switching to Full](https://github.com/sakhnyuk/nucss/blob/main/docs/RN-SETUP-OPTIONS.md#updating-and-switching-profiles).

```sh
npm install --save-exact @nucss/rn-lite@0.6.0
```

### Bare React Native

- **Android** — Set `reactNativeArchitectures=arm64-v8a,x86_64` in `android/gradle.properties` before building.
- **iOS** — Set the deployment target to at least 15.1 in Xcode. Keep higher app minimums.
  With CocoaPods, match the Podfile target and run `(cd ios && pod install)` from the app root.
  In a React Native 0.89.1 app already using SwiftPM, run `npx react-native spm sync` instead.
  With the iOS 27 SDK on iOS 27, check the
  [host's scene lifecycle](https://github.com/sakhnyuk/nucss/blob/main/docs/RN-SETUP-OPTIONS.md#ios-27-hosts).

### Metro and TypeScript

Wrap the app's `metro.config.js`. In Expo use `expo/metro-config` for `getDefaultConfig`.

```js
const { getDefaultConfig } = require('@react-native/metro-config')
const { withNucss } = require('@nucss/rn-lite/metro')

module.exports = withNucss(getDefaultConfig(__dirname))
```

Keep the stock Babel preset. Lite uses Yoga. For Grid, block layout or gradients, choose [Full](https://github.com/sakhnyuk/nucss/blob/main/docs/RN-FULL.md).
Merge these options into `tsconfig.json`, keeping any other required types and the app's base config.

```json
{
  "compilerOptions": {
    "jsx": "react-jsx",
    "jsxImportSource": "@nucss/rn-lite",
    "types": ["react-native", "@nucss/rn-lite/css"]
  }
}
```

### Expo Development Builds

Add `"@nucss/rn-lite"` to `expo.plugins` in `app.json`. With Tailwind installed, use
`["@nucss/rn-lite", { "tailwind": true }]` instead. The plugin filters Android ABIs during prebuild.
Keep the app’s iOS dependency manager. The plugin leaves `ios.useCocoaPods` unchanged.
Configure Metro yourself, then run `npx expo prebuild` and `npx expo run:ios` or `npx expo run:android`.

## Quick start

Create `global.css` beside `App.tsx` and import it from the app. Restart Metro and rebuild the native app
after installing the package. The sample should render a blue rectangle.

```css
.base { width: 80px; height: 32px; background-color: blue; }
```

```tsx
import './global.css'
import { View } from 'react-native'

export default function App() {
  return <View className="base" />
}
```

### Adding Tailwind CSS 4 (optional)

Use the same nucss version as the profile. Add `@import "@nucss/tailwind";` at the top of `global.css`
and restart Metro to use utilities like these.

```sh
npm install --save-exact @nucss/tailwind@0.6.0 tailwindcss@4
```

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

With automatic JSX redirection disabled (`jsxRuntime: false`), wrap individual components with `withCss()`:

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

## Choosing a layout engine

Both profiles support the cascade, variables, selectors, interactive states and CSS motion.
Lite warns and drops unsupported declarations such as `display: grid`. Use `hidden md:flex` to
show an element at a breakpoint. Full adds Grid, block layout, container queries and native gradients.
Both use React Native text and require native registration for custom fonts. Neither bundles CSS asset URLs.

See the [Lite property matrix](https://github.com/sakhnyuk/nucss/blob/main/docs/RN-LITE.md)
and [Full layout and painting](https://github.com/sakhnyuk/nucss/blob/main/docs/RN-FULL.md).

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
