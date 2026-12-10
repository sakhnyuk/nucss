# React Native Fabric (`@nucss/rn-lite`)

`@nucss/rn-lite` brings real CSS and Tailwind CSS 4 to stock React Native Fabric (`>= 0.82.0`) with no Rust toolchain required and no dependency on `@nucss/core`, `@nucss/layout`, or NitroUI.

## Architecture

```text
  global.css (+ @import / @nucss/tailwind)
        │
        ▼  build time (Metro + nuc_css.wasm, TargetProfile::RnLite)
  binary StyleSheet module (base64 + Hot CSS reload)
        │
        ▼  runtime (Hermes / JSI, global.__nucRn)
  JSX runtime / withCss() ──► B1 Fabric UIManager hook ──► C++20 CommitHook
                                                                 │
                                                                 ▼
                                                     Rust nucss-rn engine
                                                   (cascade, inheritance,
                                                    var(), :has(), states)
                                                                 │
                                                                 ▼
                                              cloned Fabric ShadowNode props
                                            (Yoga layout + native ViewProps)
```

1. **Build time:** `@nucss/rn-lite/metro` intercepts the single global `.css` entry, runs `@nucss/tailwind/metro` when Tailwind is installed, and compiles the CSS with `nuc_css.wasm` (`TargetProfile::RnLite`) into a compact binary stylesheet.
2. **Runtime metadata:** The automatic JSX runtime (`jsxImportSource: '@nucss/rn-lite'`) or `withCss()` normalizes `className`, `data-*`, `aria-*`, `dir`, `role`, `disabled`, `inert`, inline `--*` custom properties, composite props (`contentContainerClassName`, `columnWrapperClassName`), and explicit inline style keys without mutating `nativeID`.
3. **Fabric commit hook:** A C++20 `UIManagerCommitHook` walks only dirty subtrees, evaluates the cascade in Rust (`libnucss_rn.a`), and clones updated Fabric props directly onto `ShadowNode` instances. Unchanged commits take an early skip path.

## Compatibility

| Dimension | Support |
|---|---|
| React Native | `>= 0.82.0`, New Architecture (Fabric) required; tested on `0.88.2` |
| iOS | `15.1+`; prebuilt `NucssRnLite.xcframework` (`ios-arm64` + universal `ios-arm64_x86_64-simulator`) |
| Android | API `24+`, NDK `29` / C++20; prebuilt `libnucss_rn.a` for `arm64-v8a` and `x86_64` |
| Expo | Development Builds with React Native `0.82+` (`npx expo prebuild` / `expo run:*` / EAS Build); Expo Go is not supported |
| Web & SSR | Automatic zero-native pass-through via package conditional exports (`browser` / `default`) |
| Build runtime | Stock Node.js `>= 22.18.0` or Bun |

## Setup

### Bare React Native

```sh
npm install @nucss/rn-lite
cd ios && pod install
```

Optional Tailwind CSS 4 support:

```sh
npm install --save-exact @nucss/tailwind tailwindcss@4.3.5
```

Configure `babel.config.js` (React Native 0.88+):

```js
module.exports = {
  presets: [
    [
      'module:@react-native/babel-preset',
      {
        useTransformReactJSXExperimental: true,
      },
    ],
  ],
  plugins: [
    [
      '@babel/plugin-transform-react-jsx',
      {
        runtime: 'automatic',
        importSource: '@nucss/rn-lite',
      },
    ],
  ],
}
```

Configure `metro.config.js`:

```js
const { getDefaultConfig } = require('@react-native/metro-config')
const { withNucss } = require('@nucss/rn-lite/metro')

module.exports = withNucss(getDefaultConfig(__dirname), {
  input: './src/global.css',
})
```

### Expo Development Builds

Add `"@nucss/rn-lite"` to `plugins` in `app.json` or `app.config.js`:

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

Configure `babel.config.js` with `babel-preset-expo`:

```js
module.exports = function (api) {
  api.cache(true)
  return {
    presets: [['babel-preset-expo', { jsxImportSource: '@nucss/rn-lite' }]],
  }
}
```

Configure `metro.config.js` with `expo/metro-config`:

```js
const { getDefaultConfig } = require('expo/metro-config')
const { withNucss } = require('@nucss/rn-lite/metro')

const config = getDefaultConfig(__dirname)

module.exports = withNucss(config, {
  input: './src/global.css',
})
```

`withNucss` runs `@nucss/rn-lite/bootstrap` right after React Native's setup, before the modules Expo runs ahead of
the app. The bootstrap wraps Fabric's node functions, and React Native's renderer keeps the functions it finds when it
loads, so nothing may load the renderer first: Expo's `@expo/metro-runtime` does, through `expo-asset` and
`Image`. A wrapper applied after `withNucss` that replaces `serializer.getModulesRunBeforeMainModule` has to keep that
order. In development the bootstrap reports a renderer that loaded first with a console error; `className` then styles
nothing.

Then run `npx expo prebuild` followed by `npx expo run:ios` or `npx expo run:android`.

#### `withNucss` options

| Option | Default | Purpose |
|---|---|---|
| `input` | — | The global stylesheet, relative to the project root |
| `tailwind` | `'auto'` | Tailwind CSS 4 through `@nucss/tailwind` (`'auto'`: when it is installed) |
| `checkTailwindVersions` | `true` | Fails the build when `tailwindcss` and `@nucss/tailwind` disagree on the version |
| `silentWarnings` | `false` | Prints no compiler warnings |
| `verboseWarnings` | `false` | Prints each compiler warning with its source, instead of one summary |
| `watch` | `true` (`false` in production and on CI) | Recompiles the stylesheet on save, for Hot CSS reload |
| `warn` | `console.warn` | Where warnings go |

The compiler warns about CSS that iOS and Android cannot apply (see [Supported and dropped
CSS](#supported-and-dropped-css-targetprofilernlite)). A Metro process prints each warning once, whichever platform
or recompile finds it: by default one summary per stylesheet, with a line per message, its count and where the first
ones are.

#### Config plugin options

Plugin options configure prebuild validation and setup diagnostics. The plugin does not rewrite `metro.config.js` or `babel.config.js`. It sets one value: `reactNativeArchitectures` in `android/gradle.properties`, to the ABIs `@nucss/rn-lite` ships native code for (`arm64-v8a` and `x86_64`), with a warning naming those it leaves out. Expo's template lists the 32-bit ABIs too, and an APK with them installs on a 32-bit device and fails there when it loads the library.

| Option | Type | Default | Purpose |
|---|---|---|---|
| `tailwind` | `boolean` | `undefined` | When `true`, validates during prebuild that `@nucss/tailwind` is installed in the project |
| `cssInput` | `string` | `'./src/global.css'` | Entry path suggested in prebuild Metro setup hints |
| `iosDeploymentTarget` | `string` | `'15.1'` | Minimum iOS deployment target checked against `ios.deploymentTarget` and `expo-build-properties` |
| `androidMinSdkVersion` | `number` | `24` | Minimum Android SDK checked against `android.minSdkVersion` and `expo-build-properties` |
| `silent` | `boolean` | `false` | Suppresses non-fatal configuration warnings |

The plugin throws if `newArchEnabled: false` is set at the top level, under `ios`, or under `android`.

### Web, Expo Web, Vite, and SSR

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
| `@nucss/rn-lite/plugin` | `./app.plugin.js` | `./app.plugin.js` | `./plugin/withNucssRnLite.d.ts` |
| `@nucss/rn-lite/jest` | — | `./jest/index.cjs` | `./jest/index.d.cts` |

Metro bundles the TypeScript sources on iOS and Android; TypeScript in the app reads the declarations under
`types/`, so the app's `tsconfig.json` needs no `allowImportingTsExtensions`.

On Web and SSR, zero native code is bundled and zero `__nuc*` props are emitted into DOM or SSR HTML:

- **Metro & Expo Web (`platform === 'web'`):** When wrapping `expo/metro-config`, `@nucss/rn-lite/metro` wraps top-level `transformerPath` so `.css` files are intercepted before Expo's built-in transform worker: native builds compile global CSS to `registerEncodedStyles()` bytecode (and skip persisting stale native CSS bytecode in `cacheStores` on production exports), while Web builds preprocess Tailwind CSS 4 when enabled and pass standard CSS directly into Expo's lightningcss / HMR Web CSS pipeline without dropping web-only properties. On bare `@react-native/metro-config`, `withNucss()` wraps `transformer.babelTransformerPath` identically (pass `--reset-cache` on bare production bundles if Metro's default cache store is enabled without explicit `cacheStores`).
- **JSX runtime (`react-native-web` compatibility):** Intrinsic DOM elements (`div`, `span`, etc.), `Fragment`, `<CSSScope>`, and ordinary user React/DOM components pass through untouched (`className` stays a string, `style` stays a plain object, `data-*` stays `data-*`). Real `react-native-web` host components (`View`, `Text`, `Pressable`, `ScrollView`, `TextInput`, `Image`, `ImageBackground`, `FlatList`, `SectionList`, `Switch`, `ActivityIndicator`, `Touchable*`, `SafeAreaView`, `Modal`, `KeyboardAvoidingView`, and `Animated.*`) have `className` (plus `contentContainerClassName` / `columnWrapperClassName`) adapted into namespaced `{ $$css: true, '$$nuc:...': ... }` style entries prepended before inline `style`, and `data-*` props mapped to camelCase `dataSet` entries. For third-party `react-native-web` wrappers that forward `style` and `dataSet` rather than raw `className` (such as `react-native-reanimated`'s `Animated.View`, `expo-image`, or `react-native-safe-area-context`'s `SafeAreaView`), register them in a Web-only file (`targets.web.ts`) via `import { registerCssTarget } from '@nucss/rn-lite/web'` and `registerCssTarget([Animated.View, Image, SafeAreaView])`.
- **`<CSSScope>` on Web:** Renders a DOM `<div>` with default `display: 'flex'` and `flexDirection: 'column'` (overridable via `style`) to preserve React Native flex chains without depending on `react-native`. Safe React Native props (`testID` → `data-testid`, `nativeID` → `id`, `accessibilityLabel` → `aria-label`, `accessibilityRole` → `role`, `accessibilityState`, CSS-valid `pointerEvents` values `'auto' | 'none'`, `paddingHorizontal`/`paddingVertical`/`marginHorizontal`/`marginVertical`) are mapped cleanly; React Native-only props (`onLayout`, `collapsable`, `accessibilityValue`, `accessibilityActions`, responder handlers, etc.), RN-only `pointerEvents` values (`'box-none'` / `'box-only'`), RN-only shadow/elevation style keys, and array `transform` values are stripped so React emits no DOM warnings.
- **Tailwind utilities on Web:** `react-native-web`'s own resets of `View` and `Text` are unlayered CSS, which beats Tailwind's `@layer utilities` in a browser. An app that runs on the web imports `@import "@nucss/tailwind/react-native-web.css";`: theme and preflight layered, utilities unlayered ([`@nucss/tailwind` README](../packages/tailwind/README.md#on-the-web-with-react-native-web)).
- **Root, values, and color normalization:** `documentElement`, `getCSSVariable`, `useCSSVariable`, `subscribeCSSValues`, and `useColorScheme` operate over standard browser APIs with SSR-safe fallbacks (`undefined` for variables, `'light'` for `useColorScheme`). `getCSSVariable` normalizes hex, `rgb()`/`rgba()`, `hsl()`/`hsla()`, `hwb()`, `oklch()`, `oklab()`, `light-dark()`, `color-mix()`, and named CSS colors to `#rrggbbaa`.

## Styling model

- **Single global stylesheet:** Import one `global.css` file once at app startup. Split styles into multiple files with `@import "./tokens.css";` inside `global.css`. Importing a second independent `.css` file from the app's own code is rejected at build time to preserve deterministic cascade order. On iOS and Android, CSS that a dependency imports (a file under `node_modules`, such as the CSS modules of Expo's `'use dom'` components) and CSS modules (`*.module.css`) style nothing: they are bundled as the empty module Expo gives them on native, with a warning once per file. On web they go to the browser unchanged.
- **`jsxImportSource` vs `withCss()`:** Setting `jsxImportSource: '@nucss/rn-lite'` enables CSS props on every JSX element automatically. Projects that prefer opt-in per component can wrap individual components with `withCss(Component)`.
- **Inline style priority:** Explicit inline `style` properties and direct JSX props (`color`, `tintColor`, `placeholderTextColor`, `resizeMode`, `trackColor`, `thumbColor`) override normal stylesheet rules, while CSS `!important` declarations override inline styles. This holds for elements created by code that the JSX runtime does not compile, such as a library built with React's own JSX runtime: the runtime reads their inline style from the props React hands Fabric, so a rule that reaches every element (Tailwind's preflight sets `border-width`, `margin` and `padding` to `0`) does not replace a library's inline `borderWidth` or `padding`.
- **Tailwind CSS 4:** Write `@import "@nucss/tailwind";` inside `global.css`, or `@import "@nucss/tailwind/react-native-web.css";` when the app also runs on the web (see Web below). `@nucss/rn-lite/metro` automatically detects `@nucss/tailwind`, runs Tailwind's oxide scanner over the project, and enables the `ios:`, `android:`, `native:` (iOS or Android) and `web:` variants alongside standard Tailwind CSS 4 utilities. They are `@media (platform: …)` queries: the compiler evaluates them on iOS and Android, and on web the Metro plugin does before the CSS reaches the browser, so `web:` needs no class on the page. See [TAILWIND.md](TAILWIND.md) for details.

## Inheritance, selectors, and interactive states

`@nucss/rn-lite` evaluates standard CSS inheritance (`color`, `font-*`, `line-height`, `letter-spacing`, `text-align`, `text-transform`, `visibility`, `pointer-events`, `direction`, and all `--*` custom properties) down the Fabric tree, including across `<Text>` spans and `<ActivityIndicator>` / SVG components.

Supported interactive and structural selectors:

- `:active` (native press tracking on touchable/pressable views)
- `:focus` and `:focus-within` (`TextInput` focus tracking propagated up ancestors)
- `:disabled` and `:enabled` (`disabled`, `aria-disabled`, `accessibilityState.disabled`)
- `:checked` (`Switch` `value`, `aria-checked`, `accessibilityState.checked`)
- `:invalid` (`aria-invalid="true" | "grammar" | "spelling"`)
- `:hover` (pointer hover on supported platforms / external pointer devices)
- `:root`, `:dir(ltr|rtl)`, `:is()`, `:where()`, `:not()`, `:has()`, `:first-child`, `:last-child`, `:nth-child()`, attribute selectors (`[data-*]`, `[aria-*]`, `[role]`), and combinators (` `, `>`, `+`, `~`).

## Targets and composite props

### Built-in and custom targets (`registerCssTarget`)

Every Fabric component takes `className` with no registration: a component that is not a target is styled as a
`View` (layout, background, border, radius, opacity, transform, shadow). This covers native views of libraries, such
as `react-native-safe-area-context`'s `SafeAreaView` and `expo-image`'s `Image`. Built-in targets add what a component
does with CSS beyond that: React Native's core Fabric components (`View`, `Text`, `TextInput`, `Image`, `ScrollView`,
`Switch`, `ActivityIndicator`), `RNSVGSvgView` (`color` for `currentColor`, `opacity`; its `width`, `height` and
`opacity` attributes give way to CSS, as on an `<svg>` in a browser) and `LiquidGlassView`.

Register a third-party Fabric component, before or after startup, to map CSS onto its own props or to leave channels
alone:

```ts
import { registerCssTarget } from '@nucss/rn-lite'

registerCssTarget(['MyIconView', 'MySymbolView'], {
  componentKind: 'symbol',
  props: {
    color: { prop: 'tintColor', respectInlineProp: true },
    fontSize: 'pointSize',
  },
  skipBackgroundColor: true,
})
```

Registrations made before native initialization are buffered and flushed automatically during bootstrap.

### Composite components

`className` styles the element React Native gives `style` to. `ActivityIndicator` and `ImageBackground` give `style`
to an outer `View` and their other props to an inner indicator or `Image`, so on native the JSX runtime and `withCss()`
pass their `className` inside `style` to that `View`, as `react-native-web` does. The indicator inherits `color` from
it: `<ActivityIndicator className="absolute inset-0 text-white" />` covers its containing block, and the indicator
is centered and white.

### Composite list props

- `contentContainerClassName` on `ScrollView`, `FlatList`, and `SectionList` styles the inner scroll content container while keeping `contentContainerStyle` inline priority intact.
- `columnWrapperClassName` on `FlatList` (when `numColumns > 1`) styles each row wrapper while preserving `columnWrapperStyle` inline priority.

## JS values, theming, and platform color roles

- **`documentElement`:** Mutate root classes (`documentElement.classList.add('dark')`), attributes (`documentElement.setAttribute('data-theme', 'ocean')`), writing direction (`documentElement.dir = 'rtl'`), or root custom properties (`documentElement.style.setProperty('--brand', '#0a84ff')`).
- **Reading CSS values in JS:** `getCSSVariable('--brand', target?)` and `useCSSVariable('--brand', target?)` return normalized `#rrggbbaa` strings for colors, numbers in pt/dp for lengths and numbers, computed text for other values, or `undefined` when unset. Wrap subtrees in `<CSSScope>` to scope descendant `useCSSVariable()` calls without passing refs.
- **Environment hooks:** `useColorScheme()` tracks the active light/dark scheme; `setSafeAreaInsets(insets)` syncs `env(safe-area-inset-*)` from JS alongside native observers.
- **26 semantic platform color roles:** System roles (`label`, `secondary-label`, `tertiary-label`, `quaternary-label`, `placeholder`, `separator`, `opaque-separator`, `link`, `background`, `secondary-background`, `tertiary-background`, `grouped-background`, `secondary-grouped-background`, `tertiary-grouped-background`, `fill`, `secondary-fill`, `tertiary-fill`, `quaternary-fill`, `accent`, `red`, `orange`, `yellow`, `green`, `mint`, `teal`, `blue` — accessed via `-nuc-color(...)` and Tailwind role utilities) follow iOS dynamic system colors and Android Material / platform roles live across theme switches. See [JS-VALUES.md](JS-VALUES.md).

## CSS motion

`@nucss/rn-lite` supports CSS `transition`, `@keyframes`, `@starting-style`, and `-nuc-spring()` driven natively on iOS (`CADisplayLink`) and Android (`Choreographer`), plus standard React event handlers (`onTransitionRun`, `onTransitionStart`, `onTransitionEnd`, `onTransitionCancel`, `onAnimationStart`, `onAnimationEnd`, `onAnimationIteration`, `onAnimationCancel`). See [MOTION.md](MOTION.md) for syntax and physics details.

## Supported and dropped CSS (`TargetProfile::RnLite`)

Invalid CSS syntax or unknown properties in the app's CSS fail compilation with an error. Valid CSS outside stock Fabric's capabilities emits a warning pointing to `@nucss/rn` (full profile) and is dropped cleanly.

A Tailwind class whose CSS is not CSS is a warning when the class brings that CSS itself (an arbitrary value, property or variant: `w-[12ppx]`, `bg-[--x]`) and Tailwind found it in a scanned file. The warning names the class and the file, line and column it was found at, and the class is left out of the stylesheet; Tailwind runs again without it. A class from an `@utility` or the theme, an `@apply`, and any other CSS the app writes stay errors. To keep notes and fixtures out of the scan, use `source()` on the import or `@source not` (see the [Tailwind README](../packages/tailwind/README.md#which-files-are-scanned)).

### Supported

| Category | Properties & values |
|---|---|
| Layout (Yoga) | `display` (`flex`, `none`, `contents`; `block` and the other flow values are web-only, see below), `position` (`relative`, `absolute`, `static`), `flex-*`, `justify-content`, `align-items`, `align-self`, `align-content`, `gap`, `row-gap`, `column-gap`, `width`, `height`, `min-*`, `max-*`, `aspect-ratio`, `padding*`, `margin*`, `top`/`right`/`bottom`/`left`, logical `*-inline-*` / `*-block-*`, `overflow` (`visible`, `hidden`, `scroll`), `direction`, `z-index`, `box-sizing` |
| Visuals | `background-color`, `opacity`, `border-*-width`, `border-*-color`, `border-*-style` (`solid`, `dotted`, `dashed`, `none`), `border-*-radius` (single length or `%`), `outline-width`, `outline-style` (`solid`, `dotted`, `dashed`, `none`), `outline-color`, `outline-offset`, outer `box-shadow`, `visibility`, `pointer-events`, `color-scheme`, `accent-color` |
| Transforms & compositing | `transform`, `translate`, `rotate`, `scale`, `transform-origin`, `perspective`, `backface-visibility`, `filter` (standard CSS filter functions), `mix-blend-mode` |
| Typography | `color`, `font-family`, `font-size`, `font-weight`, `font-style`, `line-height`, `letter-spacing`, `text-align`, `text-transform`, `text-decoration-line` (`none`, `underline`, `line-through`), `text-decoration-color`, `text-decoration-style` (`solid`, `double`, `dotted`, `dashed`), `font-variant-numeric`, `font-variant-caps`, `line-clamp`, `text-overflow`, `text-wrap`, single `text-shadow`, `user-select` |
| Images | `object-fit` (`cover`, `contain`, `fill`, `none`) |
| Motion | `transition-*`, `animation-*` (`animation-timeline: auto`), `@keyframes`, `@starting-style`, `-nuc-spring()` |
| `@media` | `width`, `height`, `aspect-ratio`, `orientation`, `prefers-color-scheme`, `prefers-contrast`, `prefers-reduced-motion`, `platform`, and `resolution` / `min-resolution` / `max-resolution` (`dppx`, `x`, `dpi`, `dpcm`) from the device pixel ratio, followed live |

`@nucss/rn-lite` lays out with Yoga, where a native view is always a flex container. `display: block`, `flow-root`,
`inline`, `inline-block` and `inline-flex` are web-only: the web keeps them, and iOS and Android drop them with a
warning. To show a view hidden with `hidden`, use `flex`: `hidden md:flex`, not `hidden md:block`. Flow layout is
planned for a separate library, not for `@nucss/rn-lite`.

React Native draws a `dashed` or `dotted` border only when the four sides have one color: with different colors per
side, iOS draws no such border and Android draws it solid. `@nucss/rn-lite` gives the sides without a width the color
of the others, so `border-t-2 border-dashed` is dashed on iOS. On Android, a `dashed` or `dotted` border with rounded
corners also needs one width for the four sides (`border-2 border-dashed rounded-lg`); with different widths per side,
it is drawn solid.

### Dropped with a build warning (requires `@nucss/rn`)

| Category | Dropped properties / values |
|---|---|
| Grid & order | `display: grid` / `inline-grid`, `grid-*`, `justify-items`, `justify-self`, `order` |
| Flow layout (web-only) | `display: block` / `flow-root` / `inline` / `inline-block` / `inline-flex` |
| Positioning & sizing | `position: fixed` / `sticky`, `overflow: clip`, `min-content`, `max-content`, `fit-content`, `stretch`, `calc-size()`, mixed `%` + length `calc()` on Yoga dimensions, `interpolate-size: allow-keywords` |
| Container queries | `container-type`, `container-name`, `cqw` / `cqh` / `cqi` / `cqb` / `cqmin` / `cqmax` units |
| Custom paint & masks | `background-image` (except `none`), `background-size/position/repeat/origin/clip/blend-mode/attachment`, `mask-*`, `clip-path`, `corner-shape`, `backdrop-filter`, `filter: -nuc-material(...)`, inset `box-shadow`, elliptical `border-radius`, `calc()` in `border-radius`, `double`/`groove`/`ridge`/`inset`/`outset` borders |
| 3D / compositing | `transform-box`, `transform-style`, `perspective-origin`, `isolation` |
| Advanced typography & media | `text-decoration-line: overline`, `text-decoration-style: wavy`, multiple `text-shadow` layers, `text-underline-offset`, `text-decoration-thickness`, `hyphens`, `word-break`, `text-indent`, `font-variation-settings`, `font-feature-settings`, `font-kerning`, `word-spacing`, `tab-size`, `overflow-wrap`, `object-position`, `object-fit: scale-down` |
| Scroll timelines & snapping | `scroll-timeline-*`, `view-timeline-*`, `animation-range-*`, `timeline-scope`, `view-transition-name`, `scroll-snap-*`, `scroll-padding-*`, `scroll-margin-*`, `overscroll-behavior-*`, `cursor`, `appearance` |

## Measured release metrics

Measured on Release builds of `apps/rn-lite-bench` (1,032 Fabric nodes, React Native `0.88.2`):

| Benchmark | iOS | Android |
|---|---|---|
| Full theme toggle (1,032 nodes) | `1.74–1.80 ms` | `2.49–2.72 ms` |
| C++ fast-path prop clones | `99.9%` (`0` Yoga layout passes) | `99.9%` (`0` Yoga layout passes) |
| Steady-state commit skip | `11.2 µs` | `33.2 µs` |
| `libnucss_rn_lite_fabric.so` size (gzipped) | — | `901.6 KB` |

## Tests (Jest)

Tests run in Node, without Fabric, so nothing they render is styled. `@nucss/rn-lite/jest` maps the JSX runtime to
React's own (so `className` reaches a component as a plain prop) and `@nucss/rn-lite` to an in-memory mock of its API:
`documentElement.classList`, root custom properties and `useColorScheme` keep their state, and the rest does nothing.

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

## Troubleshooting

- **`global.__nucRn is not installed`:** Confirm New Architecture (`RCT_NEW_ARCH_ENABLED=1` / `newArchEnabled=true`) is enabled and native dependencies were rebuilt (`pod install` on iOS, clean Gradle build on Android). Expo Go does not include custom native modules; use an Expo Development Build.
- **`Only one global CSS file is supported`:** Remove additional `import './other.css'` statements from the app's JS/TSX and combine stylesheets with `@import "./other.css";` inside the single entry configured in `withNucss(config, { input: './src/global.css' })`. CSS imported by a dependency does not raise it.
- **`… is not the global stylesheet: on iOS and Android it styles nothing`:** A dependency or a CSS module imports CSS that only a browser can use; the native bundle gets an empty module in its place.
- **`SyntaxError: Cannot use import statement outside a module` in Jest, or `B1 runtime bootstrap skipped` in tests:** Use `@nucss/rn-lite/jest` (see [Tests](#tests-jest)).
- **Android 32-bit ABIs:** `@nucss/rn-lite` ships 64-bit prebuilt archives (`arm64-v8a` and `x86_64`). In an Expo prebuild the config plugin sets `reactNativeArchitectures` to them. In a bare app, set `reactNativeArchitectures=arm64-v8a,x86_64` in `android/gradle.properties`: the library's `build.gradle` builds only the 64-bit ABIs and warns about the others, and fails when none of the listed ABIs is supported.
- **`display: block` is web-only in `@nucss/rn-lite`** (or `inline-block`, `inline-flex`, `inline`, `flow-root`): a native view is always a flex container, so iOS and Android drop the value. A view hidden with `hidden` and shown with `md:block` stays hidden on a native tablet: write `hidden md:flex`. The web keeps `block`.
- **Tailwind version mismatch:** `@nucss/tailwind` pins `@tailwindcss/node` and `@tailwindcss/oxide` to `4.3.5`. Install `tailwindcss@4.3.5` in the app so the compiler and CSS files match.
- **JSX props ignored on React Native 0.88+:** Ensure `@react-native/babel-preset` has `useTransformReactJSXExperimental: true` alongside `@babel/plugin-transform-react-jsx` (`runtime: 'automatic'`, `importSource: '@nucss/rn-lite'`), and clear Metro's cache (`--reset-cache`) after changing `babel.config.js`.
