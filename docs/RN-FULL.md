# React Native Fabric — full CSS (`@nucss/rn`)

`@nucss/rn` brings full CSS layout (Grid, Flex, Block, `calc()`, `@container`), native CSS painting (gradients, inset and multi-layer shadows, masks, `clip-path`, outlines), CSS motion, and Tailwind CSS 4 to stock React Native Fabric (`>= 0.82.0`) with no Rust toolchain required and no dependency on `@nucss/core`, `@nucss/layout`, or NitroUI.

## `@nucss/rn` vs `@nucss/rn-lite` vs `@nucss/core`

| Dimension | `@nucss/rn` (`full`) | `@nucss/rn-lite` (`lite`) | `@nucss/core` (NitroUI) |
|---|---|---|---|
| Host runtime | Stock React Native Fabric (`>= 0.82.0`) | Stock React Native Fabric (`>= 0.82.0`) | NitroUI (`~0.5.0`) |
| Layout engine | Rust Taffy (`css-layout` + `nucss-rn --features full`) on `<CssView>` islands, Yoga on foreign views | Stock React Native Yoga | Rust Taffy via NitroUI `Layout.h` |
| CSS Grid, Block, `order`, `calc()` mix, `@container`, `cq*` | Yes | Dropped with build warning | Yes |
| Native `CssPaint` (gradients, inset shadows, `mask-image`, `clip-path`, elliptical radii) | Yes (`CssViewComponentView` / `CssViewGroup`) | Dropped with build warning (uses RN `BaseViewProps`) | Yes (`HybridCssView`) |
| Native `CssMotion` (`transition`, `@keyframes`, `@starting-style`, `-nuc-spring()`) | Yes | Yes | Yes |
| Minimum platforms | iOS `16.0+`, Android API `24+` | iOS `15.1+`, Android API `24+` | iOS `16.0+`, Android API `26+` |
| Web / SSR pass-through | Automatic (`@nucss/rn/web`) | Automatic (`@nucss/rn-lite/web`) | NitroUI only |
| Shared JS / Metro / compiler package | `@nucss/rn-shared` (`metro/nuc_css.wasm`) | `@nucss/rn-shared` (`metro/nuc_css.wasm`) | `@nucss/core` (`bundler/nuc_css.wasm`) |

Choose `@nucss/rn` when a React Native Fabric app needs CSS Grid, Block layout, mixed `calc()`, `@container` queries, gradients, inset shadows, masks, or `clip-path`. Choose [`@nucss/rn-lite`](RN-LITE.md) when stock Yoga layout and React Native's built-in `ViewProps` are enough and a smaller native footprint or iOS `15.1` deployment target is required.

## Architecture

```text
  *.css (+ @import / @nucss/tailwind)
        │
        ▼  build time (Metro DFS serializer + @nucss/rn-shared/metro nuc_css.wasm, TargetProfile::RnFull)
  single binary StyleSheet module (base64 + Hot CSS reload)
        │
        ▼  runtime (Hermes / JSI, global.__nucRn)
  zero-Babel JSX runtime (<View> → <CssView>) / withCss()
        │
        ▼  Fabric UIManager hook ──► C++20 CommitHook
        │                                     │
        │                                     ▼
        │                       Rust nucss-rn (--features full)
        │                     (cascade, var(), :has(), @container,
        │                      Taffy islands, CssPaint & CssMotion wire)
        │                                     │
        ▼                                     ▼
  CssViewShadowNode (YogaPassthrough by default; dynamic LeafYogaNode/MeasurableYogaNode for Taffy islands + dynamic FormsView)
        │
        ▼  lazy ConcreteState<CssViewState> (nullptr on YogaPassthrough + NativePaint; allocated on Taffy / CssPaint / CssMotion)
  iOS CssViewComponentView (Swift CssPaint/Motion) / Android CssViewGroup (Kotlin com.nucss.{paint,motion})
```

1. **Build time:** `@nucss/rn/metro` delegates to `@nucss/rn-shared/metro` with `TargetProfile::RnFull` (wire mode `4`). Every non-foreign app `.css` file compiles into one deterministic post-order DFS stylesheet (`@nucss/tailwind` runs only on files using Tailwind features), with Hot CSS reload in development.
2. **Transparent `<View>` substitution and batched JSI metadata:** `@nucss/rn/jsx-runtime` and `@nucss/rn/jsx-dev-runtime` transparently replace React Native's stock `<View>` with `<CssView>` (`NucCssView`) while leaving `<Text>`, `<ScrollView>`, `<Image>`, `<Pressable>`, third-party components, `Fragment`, and intrinsic DOM elements untouched. `<CssView>` mirrors React Native `View.js`'s `aria-*`, `id`, and `tabIndex` prop mapping and resets `unstable_TextAncestorContext` when rendered inside `<Text>`. Pure `className` metadata from `createNode` is buffered in JS with interned `classId`s and flushed in a single `setNodeMetaBatch` JSI call before Fabric `completeRoot` (with a safety-flush Proxy for synchronous native reads).
3. **Hybrid Yoga passthrough and continuous Taffy islands:** `CssViewShadowNode` starts as a standard Yoga container (`BaseTraits()` leaves `LeafYogaNode` and `MeasurableYogaNode` unset) with `createInitialState()` returning `nullptr`. Simple `display: flex` views and strictly guarded `display: block` / `flow-root` containers (`YogaBlock`, mapped to Yoga column with direct-child flex-item suppression and full baseline restoration) run directly through stock Yoga with zero Taffy crossings. When a `<CssView>` needs CSS Grid, `calc()`, `@container`, margin collapsing, intrinsic sizing, or any other feature Yoga cannot reproduce identically, `CssViewShadowNode::initialize()` enables `LeafYogaNode` and `MeasurableYogaNode` so Yoga treats the outermost Taffy `<CssView>` as a measurable leaf and every nested `<CssView>` inside it stays inside one contiguous Rust Taffy island. Foreign Fabric views (`<Text>`, `<Image>`, `<LiquidGlassView>`, `<RNSVGSvgView>`, `<Switch>`) inside a Taffy island are measured through a persistent cross-commit `ShadowNode*` cache (skipping `measure` calls completely when explicit `width`/`height` are declared).
4. **View Flattening (`FormsView`):** `CssViewShadowNode::initialize()` dynamically sets or clears `ShadowNodeTraits::Trait::FormsView` and `FormsStackingContext` in both constructors. Layout-only `<CssView>` containers with no painted background, border, shadow, mask, clip, effect, transform, or interaction handlers flatten in Fabric just like stock `<View>`.
5. **Lazy `CssViewState`, `NativePaint`, and `CssPaint`/`CssMotion`:** Views that use only stock RN visual properties stay in `NativePaint` mode and keep `state_ == nullptr` (allocating no `ConcreteState<CssViewState>`). When a view requires `CssPaint`, `CssMotion`, or Taffy layout, `NucRnCommitHook` lazily materializes `ConcreteState<CssViewState>` with the encoded `css-paint` and `css-motion` wire buffers from Rust (reconciling against `mostRecentState` across main-thread interactive commits). iOS (`CssViewComponentView` + `NucRnCssPaintBridge.swift`) and Android (`CssViewManager` + `CssViewGroup`) handle `null` state safely, decode wire bytes with the shared NitroUI-free painters from `native/paint/` (`com.nucss.paint` / `com.nucss.motion` on Android, `Paint/` / `Motion/` on iOS), and reset all auxiliary layers, paint revisions, and in-flight animations on `null` state transitions and `prepareForRecycle`.

## Compatibility

| Dimension | Support |
|---|---|
| React Native | `>= 0.82.0` peer range, New Architecture (Fabric) required; CI builds the iOS and Android apps Release on `0.88.2` and runs a runtime smoke on them ([BENCH.md](internals/BENCH.md#react-native-runtime-smoke)); `0.82`–`0.87` are not built in CI |
| iOS | `16.0+`; prebuilt `NucssRn.xcframework` (`ios-arm64` + universal `ios-arm64_x86_64-simulator`) |
| Android | API `24+`, NDK `29` / C++20; prebuilt `libnucss_rn.a` for `arm64-v8a` and `x86_64` |
| Expo | Development Builds with React Native `0.82+` (`npx expo prebuild` / `expo run:*` / EAS Build); Expo Go is not supported |
| Web & SSR | Automatic zero-native pass-through via package conditional exports (`browser` / `default`) |
| Build runtime | Stock Node.js `>= 22.18.0` or Bun |

## Setup

### Bare React Native

```sh
npm install @nucss/rn
cd ios && pod install
```

Set the iOS deployment target to `16.0` or newer in `ios/Podfile` and the Xcode project (`NucssRn.podspec` enforces iOS `16.0+`). Autolinking (`NucssRn.podspec` and `react-native.config.cjs`) wires iOS and Android without editing `AppDelegate.swift`, `MainApplication.kt`, or `index.js`.

Optional Tailwind CSS 4 support (`@nucss/tailwind` ships `@tailwindcss/node` and `@tailwindcss/oxide` `^4.3.5`; installing `tailwindcss` v4 directly in the app is optional):

```sh
npm install @nucss/tailwind tailwindcss
```

Keep the stock `babel.config.js` — no Babel plugin is required under Metro:

```js
module.exports = {
  presets: ['module:@react-native/babel-preset'],
}
```

Configure `metro.config.js`:

```js
const { getDefaultConfig } = require('@react-native/metro-config')
const { withNucss } = require('@nucss/rn/metro')

module.exports = withNucss(getDefaultConfig(__dirname))
```

In `tsconfig.json`, enable `@nucss/rn`'s React Native JSX prop augmentations and `*.css` module types (or import `@nucss/rn/css` in an ambient `.d.ts` file; `"jsxImportSource": "@nucss/rn"` is also used for non-Metro bundlers):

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

### Expo Development Builds

Add `"@nucss/rn"` to `plugins` in `app.json` or `app.config.js`:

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

Configure `metro.config.js` with `expo/metro-config`:

```js
const { getDefaultConfig } = require('expo/metro-config')
const { withNucss } = require('@nucss/rn/metro')

const config = getDefaultConfig(__dirname)

module.exports = withNucss(config)
```

`withNucss` inserts `@nucss/rn/bootstrap` immediately after React Native's setup module and before Expo's runtime modules, and wraps `serializer.customSerializer` while delegating to Expo's upstream serializer. Any wrapper applied after `withNucss` that replaces `serializer.getModulesRunBeforeMainModule` or `serializer.customSerializer` must preserve both.

The Expo Config Plugin accepts the same options as [`@nucss/rn-lite`](RN-LITE.md#config-plugin-options), with `iosDeploymentTarget` defaulting to `'16.0'` (warning if an explicit option or project deployment target is lower than `16.0`), `androidMinSdkVersion` defaulting to `24`, `newArchEnabled: false` rejected, and Android `reactNativeArchitectures` restricted to `arm64-v8a` and `x86_64`.

Run `npx expo prebuild` followed by `npx expo run:ios` or `npx expo run:android`. See [`apps/rn-showcase`](../apps/rn-showcase/README.md) for a complete Expo Router + `NativeTabs` showcase app wired with `@nucss/rn` and `@nucss/tailwind`.

#### `withNucss` options

`@nucss/rn/metro` exposes the same `withNucss(config, options)` options as [`@nucss/rn-lite/metro`](RN-LITE.md#withnucss-options) (`input`, `jsxRuntime`, `jsxInclude`, `tailwind`, `checkTailwindVersions`, `silentWarnings`, `verboseWarnings`, `watch`, `warn`), compiling every stylesheet with `TargetProfile::RnFull` (mode `4`).

### Web, Expo Web, Vite, and SSR

No extra Web configuration is needed. Package conditional exports (plus a top-level `browser` field) route Web and SSR automatically to pure-ESM JavaScript modules under `@nucss/rn/web`:

| Export | `react-native` | `browser` / `default` | `types` |
|---|---|---|---|
| `@nucss/rn` | `./src/index.ts` | `./web/index.js` | `./types/src/index.d.ts` |
| `@nucss/rn/jsx-runtime` | `./jsx-runtime.ts` | `./web/jsx-runtime.js` | `./types/jsx-runtime.d.ts` |
| `@nucss/rn/jsx-dev-runtime` | `./jsx-dev-runtime.ts` | `./web/jsx-dev-runtime.js` | `./types/jsx-dev-runtime.d.ts` |
| `@nucss/rn/bootstrap` | `./src/bootstrap.ts` | `./web/bootstrap.js` | `./types/src/bootstrap.d.ts` |
| `@nucss/rn/sheet` | `./src/sheet.ts` | `./web/sheet.js` | `./types/src/sheet.d.ts` |
| `@nucss/rn/web` | `./web/index.js` | `./web/index.js` | `./web/index.d.ts` |
| `@nucss/rn/metro` | `./metro/index.js` | `./metro/index.js` | `./metro/index.d.ts` |
| `@nucss/rn/plugin` | `./app.plugin.js` | `./app.plugin.js` | `./plugin/withNucssRn.d.ts` |
| `@nucss/rn/jest` | `./jest/index.cjs` | `./jest/index.cjs` | `./jest/index.d.cts` |

On Web, `<CssView>` renders `react-native-web`'s `View` (adapting `className` and `data-*` into `$$css` / `dataSet`) when `react-native` is available, or falls back to a plain DOM `'div'` with `className` pass-through in SSR and pure DOM environments without re-attempting `require('react-native')` after a miss. For Tailwind on `react-native-web`, import `@import "@nucss/tailwind/react-native-web.css";` ([`@nucss/tailwind` README](../packages/tailwind/README.md#on-the-web-with-react-native-web)).

## Supported CSS (`TargetProfile::RnFull`)

Invalid CSS syntax or unknown properties fail compilation with a build error. Valid CSS not supported by the target emits a warning and is dropped cleanly.

### Layout (Taffy via `css-layout`)

- **Display modes:** `display: grid`, `inline-grid`, `flex`, `inline-flex`, `block`, `flow-root`, `contents`, `none` (dynamically switchable on the same `<CssView>` without unmounting).
- **CSS Grid:** `grid-template-columns`, `grid-template-rows`, `grid-template-areas`, `grid-auto-columns`, `grid-auto-rows`, `grid-auto-flow`, `grid-column-*`, `grid-row-*`, `repeat()`, `auto-fill`, `auto-fit`, `minmax()`, `fr`, `justify-items`, `justify-self`, `gap` / `row-gap` / `column-gap`, `order`.
- **Block & Flexbox:** margin collapse, `flex-*`, `justify-content`, `align-items`, `align-self`, `align-content`, `aspect-ratio`, `box-sizing`, `position` (`relative`, `absolute`, `static`), `overflow` (`visible`, `hidden`, `clip`, `scroll`), `z-index`, `direction`, RTL logical properties (`ps-*`, `pe-*`, `ms-*`, `me-*`, `start-*`, `end-*`, `border-inline-*`, `border-start-*`).
- **Sizing & math:** `calc()`, `min()`, `max()`, `clamp()` (including mixed `%` and lengths), `min-content`, `max-content`, `fit-content`, `fit-content(...)`, `vw`/`vh`/`dvw`/`dvh`, `rem`, `em`, `env(safe-area-inset-*)`.
- **Container queries:** `container-type` (`inline-size`, `size`, `normal`), `container-name`, `@container` size and style queries (unnamed, named `@container/card`, and nested containers), and container-relative units (`cqw`, `cqh`, `cqi`, `cqb`, `cqmin`, `cqmax`).

### Painting (`CssPaint` on `<CssView>`)

- **Backgrounds & gradients:** `background-color`, `background-image` (`linear-gradient`, `radial-gradient`, `conic-gradient`, `repeating-*-gradient`, multi-layer stacks), `background-size`, `background-position`, `background-repeat`, `background-origin`, `background-clip`, `background-blend-mode`.
- **Borders, radii & outlines:** per-side `border-*-width` / `color` / `style` (`solid`, `dashed`, `dotted`, `double`, `groove`, `ridge`, `inset`, `outset`, `none`), percentage, elliptical, and `calc()` `border-radius`, `corner-shape`, `outline`, `outline-offset`.
- **Shadows, masks & clipping:** multi-layer outer and `inset` `box-shadow`, `mask-image` / `mask-mode` / `mask-composite` / `mask-size` / `mask-position` / `mask-repeat`, `clip-path` (iOS).
- **Transforms, effects & compositing:** `transform`, `translate`, `rotate`, `scale`, `transform-origin`, `perspective`, `perspective-origin`, `backface-visibility`, `opacity`, `filter`, `mix-blend-mode`, `visibility`, `pointer-events` (`auto`, `none`, including `pointer-events: auto` descendants inside a `pointer-events: none` container, alongside React Native's `pointerEvents` prop).

### Motion, selectors, cascade & JS API

- **CSS motion:** native `transition`, `@keyframes`, `@starting-style`, `transition-behavior: allow-discrete`, `prefers-reduced-motion`, `-nuc-spring()`, `resetMotion()`, and `onTransitionRun` / `onTransitionStart` / `onTransitionEnd` / `onTransitionCancel` / `onAnimationStart` / `onAnimationEnd` / `onAnimationIteration` / `onAnimationCancel`. See [MOTION.md](MOTION.md).
- **Inline style & `!important` cascade:** explicit inline `style` overrides normal CSS rules on both layout and visual channels; CSS `!important` overrides inline `style`. Removing an inline property restores the underlying stylesheet rule cleanly.
- **Selectors & inheritance:** full cascade, `@layer`, `:root`, `:is()`, `:where()`, `:not()`, `:has()`, `:active`, `:focus`, `:focus-within`, `:disabled`, `:enabled`, `:checked`, `:invalid`, `:hover`, `:dir(ltr|rtl)`, `:nth-child()`, attribute selectors, and inheritance of custom properties (`--*`) and text styles across `<View>` / `<CssView>` / `<Text>` trees.
- **JS values & theming:** `documentElement`, `setColorScheme`, `getColorSchemePreference`, `useColorScheme`, `getCSSVariable`, `useCSSVariable`, `subscribeCSSValues`, `<CSSScope>` (rendered as `<CssView>` so it stays inside the Taffy island), `setSafeAreaInsets`, `registerCssTarget`, composite `*ClassName` props, and 26 semantic platform color roles (`-nuc-color(...)`). See [JS-VALUES.md](JS-VALUES.md).

## Current boundaries

- **Text rendering:** `<Text>` uses stock React Native Fabric `ParagraphProps` (standard color, font family/size/weight/style, line height, letter spacing, decoration, single text shadow, `line-clamp`, `text-overflow`); advanced typography properties that require a custom text host (`text-decoration-style: wavy`, multiple `text-shadow` layers, `font-variation-settings`, `hyphens`) are dropped with a warning.
- **CSS asset bundling:** `url(...)` images and `@font-face` files referenced directly from `.css` are not packaged through Metro's asset pipeline. Use React Native `<Image>` or CSS gradients for backgrounds and standard platform or Expo font linking for custom fonts.
- **Keyword size interpolation:** `interpolate-size: allow-keywords` (animating `height: 0` to `height: auto`) is unsupported in `@nucss/rn` and is dropped with a warning.
- **Platform differences:** `clip-path` is drawn on iOS only (see [PLATFORMS.md](PLATFORMS.md)). On Android, `nativeBackgroundAndroid` ripple feedback under `CssPaint` renders in the view's foreground slot above child views.
- **One runtime per app:** `@nucss/rn`, `@nucss/rn-lite`, and `@nucss/core` are mutually exclusive in a single native application (`@nucss/rn` and `@nucss/core` both ship the `com.nucss.paint` / `com.nucss.motion` Android classes and Swift `CssPaint` sources).

## Tests (Jest)

`@nucss/rn/jest` maps the JSX runtimes to React's own and `@nucss/rn` to an in-memory mock (including `CssView`, `documentElement`, `useColorScheme`, and root custom properties):

```js
// jest.config.js
const { nucssJest } = require('@nucss/rn/jest')

module.exports = {
  preset: 'jest-expo',
  moduleNameMapper: {
    ...nucssJest.moduleNameMapper,
    '\\.css$': nucssJest.emptyModule,
  },
}
```

## Troubleshooting

- **`NucssRn` pod install fails with deployment target error:** Raise `platform :ios, '16.0'` in `ios/Podfile` and `IPHONEOS_DEPLOYMENT_TARGET = 16.0` in the Xcode project.
- **`global.__nucRn is not installed`:** Verify New Architecture (`RCT_NEW_ARCH_ENABLED=1` / `newArchEnabled=true`) is enabled and rebuild native targets (`pod install` on iOS, clean Gradle build on Android). Use an Expo Development Build rather than Expo Go.
- **Android 32-bit ABIs:** `@nucss/rn` ships 64-bit prebuilt archives (`arm64-v8a` and `x86_64`). Set `reactNativeArchitectures=arm64-v8a,x86_64` in `android/gradle.properties` (done automatically by the Expo Config Plugin).
- **`<View>` did not get Grid / `CssPaint` styling:** Confirm `metro.config.js` wraps the config with `withNucss` from `@nucss/rn/metro` (not `@nucss/rn-lite/metro`), `jsxRuntime` is not `false`, and any workspace/UI library under `node_modules/` is matched by `jsxInclude` — or render `<CssView>` from `@nucss/rn` explicitly.
- **Tailwind utilities overridden on Web:** Import `@import "@nucss/tailwind/react-native-web.css";` so utilities sit unlayered above `react-native-web`'s resets.
