# @nucss/rn

Full uses Taffy for Grid, block and flex layout on JSX views. It draws gradients, inset shadows and masks natively.
The native libraries are prebuilt. You need neither Rust nor NitroUI.

## Compatibility

| Target | Requirement |
|---|---|
| React Native | Fabric (New Architecture), `>=0.86.3 <0.90.0` on both iOS and Android |
| iOS | 16.0+ (arm64 device, arm64 or x86_64 simulator) |
| Android | API 24+, `arm64-v8a` and `x86_64` only |
| Metro | Node.js 22.18.0 or newer, subject to the app's own requirements |
| Expo | Native builds with SDK 58 (RN 0.88.2) or SDK 59 (RN 0.89.1). Expo Go lacks the native module. |
| Web / SSR | Browser and default exports pass CSS through to the web |

## Installation

Install one native runtime per app. Remove `@nucss/rn-lite` or `@nucss/nitro-ui` before switching.
npm installs the matching `@nucss/rn-shared` automatically, including the CSS compiler that runs in Metro.
See [updating Lite or switching to Full](https://github.com/sakhnyuk/nucss/blob/main/docs/RN-SETUP-OPTIONS.md#updating-and-switching-profiles).

```sh
npm install --save-exact @nucss/rn@0.6.0
```

### Bare React Native

- **Android** — Set `reactNativeArchitectures=arm64-v8a,x86_64` in `android/gradle.properties` before building.
- **iOS** — Set the deployment target to at least 16.0 in Xcode. Keep higher app minimums.
  With CocoaPods, match the Podfile target and run `(cd ios && pod install)` from the app root.
  In a React Native 0.89.1 app already using SwiftPM, run `npx react-native spm sync` instead.
  With the iOS 27 SDK on iOS 27, check the
  [host's scene lifecycle](https://github.com/sakhnyuk/nucss/blob/main/docs/RN-SETUP-OPTIONS.md#ios-27-hosts).

### Metro and TypeScript

Wrap the app's `metro.config.js`. In Expo use `expo/metro-config` for `getDefaultConfig`.

```js
const { getDefaultConfig } = require('@react-native/metro-config')
const { withNucss } = require('@nucss/rn/metro')

module.exports = withNucss(getDefaultConfig(__dirname))
```

Keep the stock Babel preset. Full substitutes `CssView` for React Native's `View` in app JSX, even without
a class. Use a flex column for a height-constrained `ScrollView` parent.
Merge these options into `tsconfig.json`, keeping any other required types and the app's base config.

```json
{
  "compilerOptions": {
    "jsx": "react-jsx",
    "jsxImportSource": "@nucss/rn",
    "types": ["react-native", "@nucss/rn/css"]
  }
}
```

### Expo Development Builds

Add `"@nucss/rn"` to `expo.plugins` in `app.json`. With Tailwind installed, use
`["@nucss/rn", { "tailwind": true }]` instead. The plugin filters Android ABIs during prebuild.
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
import { Text, View } from 'react-native'

export function DashboardCard() {
  return (
    <View className="@container grid grid-cols-2 gap-3 rounded-2xl p-4 bg-linear-to-br from-blue-600 to-indigo-700 shadow-lg">
      <View className="col-span-2 rounded-xl bg-white/15 p-3">
        <Text className="text-base font-semibold text-white">CSS Grid + Gradients on Fabric</Text>
      </View>
      <View className="rounded-xl bg-white/10 p-3">
        <Text className="text-sm text-white">Taffy island</Text>
      </View>
      <View className="rounded-xl bg-white/10 p-3">
        <Text className="text-sm text-white">Native CssPaint</Text>
      </View>
    </View>
  )
}
```

## Key capabilities

Use `background-color` to animate a color in `@keyframes`. The `background` shorthand also sets
`background-image`, which can cause the compiler to drop the whole declaration. Use React Native's
`Image` for image files. Both native profiles support local TTF and OTF files in `@font-face`.

- **Taffy layout islands:** CSS Grid (`grid-cols-*`, `auto-fill`/`minmax()`, `col-span-*`, `row-span-*`, explicit lines, `gap`, `order`), Block layout with margin collapse, Flexbox, mixed `%` + length `calc()`, `display: contents`, RTL logical properties, and `@container` size/style queries with `cq*` units.
- **Native `CssPaint`:** `linear-gradient`, `radial-gradient`, `conic-gradient`, multi-layer and `inset` `box-shadow`, `mask-image`, `clip-path` (iOS), `%` and elliptical `border-radius`, `outline` + `outline-offset`, `filter`, `mix-blend-mode`, and `pointer-events`.
- **Native `CssMotion`:** `transition`, `@keyframes`, `@starting-style`, `transition-behavior: allow-discrete`, `prefers-reduced-motion`, `-nuc-spring()`, and standard `onTransition*` / `onAnimation*` event handlers.
- **Zero-rerender theming & JS API:** `documentElement`, `setColorScheme`, `useColorScheme`, `getCSSVariable`, `useCSSVariable`, `<CSSScope>`, `registerCssTarget`, composite `*ClassName` props, and 26 platform color roles.
- **Automatic Web & Jest support:** `@nucss/rn/web` pass-through renders `react-native-web`'s `View` (or `'div'` in SSR) with zero native code; `@nucss/rn/jest` provides in-memory mocks for Jest.

## Documentation and license

- [Full `@nucss/rn` guide](https://github.com/sakhnyuk/nucss/blob/main/docs/RN-FULL.md)
- [Comparison with `@nucss/rn-lite`](https://github.com/sakhnyuk/nucss/blob/main/docs/RN-LITE.md)
- [JS values, theming, and platform colors](https://github.com/sakhnyuk/nucss/blob/main/docs/JS-VALUES.md)
- [Tailwind CSS guide](https://github.com/sakhnyuk/nucss/blob/main/docs/TAILWIND.md)
- [CSS motion guide](https://github.com/sakhnyuk/nucss/blob/main/docs/MOTION.md)

MIT — see [LICENSE](https://github.com/sakhnyuk/nucss/blob/main/packages/rn/LICENSE) and [THIRD-PARTY-NOTICES.md](https://github.com/sakhnyuk/nucss/blob/main/packages/rn/THIRD-PARTY-NOTICES.md).
