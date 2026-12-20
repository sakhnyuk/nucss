# Web, Expo Web, Vite, SSR and Jest

Both React Native profiles route Web and SSR builds to pure-ESM JavaScript modules automatically and ship a Jest helper for Node tests.

<!-- rn-imports -->

For Full, replace `@nucss/rn-lite` with `@nucss/rn` in the examples below.

<!-- /rn-imports -->

## Web, Expo Web, Vite, and SSR

No extra Web configuration is needed. Package conditional exports (plus a top-level `browser` field for Metro setups with `unstable_enablePackageExports: false`) route Web and SSR automatically to pure-ESM JavaScript modules under `@nucss/rn-lite/web`:

| Export | `react-native` | `browser` / `default` | `types` |
|---|---|---|---|
| `@nucss/rn-lite` | `./src/index.ts` | `./web/index.js` | `./types/src/index.d.ts` |
| `@nucss/rn-lite/jsx-runtime` | `./jsx-runtime.ts` | `./web/jsx-runtime.js` | `./types/jsx-runtime.d.ts` |
| `@nucss/rn-lite/jsx-dev-runtime` | `./jsx-dev-runtime.ts` | `./web/jsx-dev-runtime.js` | `./types/jsx-dev-runtime.d.ts` |
| `@nucss/rn-lite/bootstrap` | `./src/bootstrap.ts` | `./web/bootstrap.js` | `./types/src/bootstrap.d.ts` |
| `@nucss/rn-lite/sheet` | `./src/sheet.ts` | `./web/sheet.js` | `./types/src/sheet.d.ts` |
| `@nucss/rn-lite/web` | `./web/index.js` | `./web/index.js` | `./web/index.d.ts` |
| `@nucss/rn-lite/metro` | `./metro/index.js` | `./metro/index.js` | `./metro/index.d.ts` |
| `@nucss/rn-lite/plugin` | `./app.plugin.js` | `./app.plugin.js` | `./plugin/*.d.ts` |
| `@nucss/rn-lite/jest` | `./jest/index.cjs` | `./jest/index.cjs` | `./jest/index.d.cts` |

Metro bundles the TypeScript sources on iOS and Android; TypeScript in the app reads the declarations under `types/`, so the app's `tsconfig.json` needs no `allowImportingTsExtensions`.

On Web and SSR, zero native code is bundled and zero `__nuc*` props are emitted into DOM or SSR HTML:

- **Metro & Expo Web (`platform === 'web'`):** On `platform === 'web'`, `serializer.customSerializer` delegates untouched to the upstream serializer, `resolver.resolveRequest` routes `react/jsx-runtime` and `react/jsx-dev-runtime` to `@nucss/rn-lite/web/jsx-runtime`, and `.css` files run per-file Tailwind CSS 4 preprocessing + `@media (platform: ...)` evaluation before passing standard CSS directly into Expo's lightningcss / HMR Web CSS pipeline without dropping web-only properties. On native (`ios` / `android`), app `.css` files forward to one shared sheet module whose payload is compiled in DFS order by `customSerializer`.
- **JSX runtime (`react-native-web` compatibility):** Intrinsic DOM elements (`div`, `span`, etc.), `Fragment`, `<CSSScope>`, and ordinary user React/DOM components pass through untouched (`className` stays a string, `style` stays a plain object, `data-*` stays `data-*`). Real `react-native-web` host components (`View`, `Text`, `Pressable`, `ScrollView`, `TextInput`, `Image`, `ImageBackground`, `FlatList`, `SectionList`, `Switch`, `ActivityIndicator`, `Touchable*`, `SafeAreaView`, `Modal`, `KeyboardAvoidingView`, `RefreshControl`, and `Animated.*`) have `className` and composite `*ClassName` props (`contentContainerClassName`, `columnWrapperClassName`, `imageClassName`, `ListHeaderComponentClassName`, `ListFooterComponentClassName`) adapted into namespaced `{ $$css: true, '$$nuc:...': ... }` style entries prepended before inline `style`, and `data-*` props mapped to camelCase `dataSet` entries. In Full, `<CssView>` renders `react-native-web`'s `View` when `react-native` is available, or falls back to a plain DOM `'div'` with `className` pass-through in SSR and pure DOM environments. For third-party `react-native-web` wrappers that forward `style` and `dataSet` rather than raw `className` (such as `react-native-reanimated`'s `Animated.View`, `expo-image`, or `react-native-safe-area-context`'s `SafeAreaView`), register them in a Web-only file (`targets.web.ts`) via `import { registerCssTarget } from '@nucss/rn-lite/web'` and `registerCssTarget([Animated.View, Image, SafeAreaView])`.
- **`<CSSScope>` on Web:** Renders a DOM `<div>` with default `display: 'flex'` and `flexDirection: 'column'` (overridable via `style`) to preserve React Native flex chains without depending on `react-native`. Safe React Native props (`testID` → `data-testid`, `nativeID` → `id`, `accessibilityLabel` → `aria-label`, `accessibilityRole` → `role`, `accessibilityState`, CSS-valid `pointerEvents` values `'auto' | 'none'`, `paddingHorizontal`/`paddingVertical`/`marginHorizontal`/`marginVertical`) are mapped cleanly; React Native-only props (`onLayout`, `collapsable`, `accessibilityValue`, `accessibilityActions`, responder handlers, etc.), RN-only `pointerEvents` values (`'box-none'` / `'box-only'`), RN-only shadow/elevation style keys, and array `transform` values are stripped so React emits no DOM warnings.
- **Tailwind utilities on Web:** `react-native-web`'s own resets of `View` and `Text` are unlayered CSS, which beats Tailwind's `@layer utilities` in a browser. An app that runs on the web imports `@import "@nucss/tailwind/react-native-web.css";`: theme and preflight layered, utilities unlayered ([`@nucss/tailwind` README](../packages/tailwind/README.md#on-the-web-with-react-native-web)).
- **Root, theming, values, and color normalization:** `documentElement`, `setColorScheme`, `getColorSchemePreference`, `getCSSVariable`, `useCSSVariable`, `subscribeCSSValues`, and `useColorScheme` operate over standard browser APIs with SSR-safe fallbacks (`undefined` for variables, `'light'` for `useColorScheme`). `getCSSVariable` normalizes hex, `rgb()`/`rgba()`, `hsl()`/`hsla()`, `hwb()`, `oklch()`, `oklab()`, `light-dark()`, `color-mix()`, and named CSS colors to `#rrggbbaa`.

## Tests (Jest)

Tests run in Node, without Fabric, so nothing they render is styled. `@nucss/rn-lite/jest` maps the JSX runtime to React's own (so `className` reaches a component as a plain prop) and `@nucss/rn-lite` to an in-memory mock of its API (including `documentElement.classList`, root custom properties, `useColorScheme`, and `CssView` in Full):

```js
// jest.config.js
const { nucssJest } = require('@nucss/rn-lite/jest')

module.exports = {
  preset: 'jest-expo',
  moduleNameMapper: {
    ...nucssJest.moduleNameMapper,
    '\\.css$': nucssJest.emptyModule,
  },
}
```
