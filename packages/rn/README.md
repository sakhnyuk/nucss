# @nucss/rn

Full CSS and Tailwind CSS 4 for stock React Native Fabric (`0.82+`): Rust Taffy layout (CSS Grid, Flex, Block, `calc()`, `@container`), native `CssPaint` (gradients, inset and multi-layer shadows, masks, `clip-path`), native `CssMotion`, cascade, inheritance, custom properties, and Hot CSS reload — with zero Rust toolchain and zero dependency on `@nucss/core` or NitroUI.

```tsx
import './global.css'
import { Text, View } from 'react-native'

export function DashboardCard() {
  return (
    <View className="@container grid grid-cols-2 gap-3 rounded-2xl p-4 bg-gradient-to-br from-blue-600 to-indigo-700 shadow-lg">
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

## Compatibility

| Target | Requirement |
|---|---|
| React Native | `>= 0.82.0` peer range with New Architecture (Fabric) enabled; native iOS/Android verified on `0.88.2` (`0.82`–`0.87` native compilation is not yet CI-verified) |
| iOS | `16.0+` (`ios-arm64` device + universal `ios-arm64_x86_64-simulator` xcframework) |
| Android | API `24+` (`arm64-v8a` and `x86_64` prebuilt static archives) |
| Expo | Development Builds with React Native `0.82+` (`npx expo prebuild` / `expo run:*` / EAS Build); not supported in Expo Go |
| Web / SSR | Expo Web, `react-native-web`, Vite, Next.js via automatic pass-through (`browser` / `default` exports) |
| Metro / Tooling | Node.js `>= 22.18.0` or Bun |

## Installation

### Bare React Native

```sh
npm install @nucss/rn
cd ios && pod install
```

Set `platform :ios, '16.0'` in `ios/Podfile` and `IPHONEOS_DEPLOYMENT_TARGET = 16.0` in Xcode. Autolinking (`NucssRn.podspec` and `react-native.config.cjs`) wires iOS and Android automatically without editing `AppDelegate.swift`, `MainApplication.kt`, or `index.js`.

### Adding Tailwind CSS 4 (optional)

```sh
npm install @nucss/tailwind tailwindcss
```

### Expo Development Builds

Register `"@nucss/rn"` in `app.json` (or `app.config.js`) and run `npx expo prebuild`:

```json
{
  "expo": {
    "plugins": [
      [
        "@nucss/rn",
        {
          "tailwind": true
        }
      ]
    ]
  }
}
```

## Configuration

### Metro (`metro.config.js`)

```js
const { getDefaultConfig } = require('@react-native/metro-config')
const { withNucss } = require('@nucss/rn/metro')

module.exports = withNucss(getDefaultConfig(__dirname))
```

For Expo, import `getDefaultConfig` from `'expo/metro-config'`. `withNucss` redirects `react/jsx-runtime` and `react/jsx-dev-runtime` automatically (`jsxRuntime: 'auto'`), transparently rendering `<View>` as `<CssView>` (`NucCssView`) so nested views form a single Taffy layout island with zero Babel edits.

### TypeScript (`tsconfig.json`)

```json
{
  "extends": "@react-native/typescript-config",
  "compilerOptions": {
    "jsx": "react-jsx",
    "jsxImportSource": "@nucss/rn",
    "types": ["react-native", "@nucss/rn/css"]
  }
}
```

## Key capabilities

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
