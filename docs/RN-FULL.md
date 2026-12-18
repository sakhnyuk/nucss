# React Native Fabric — full CSS (`@nucss/rn`)

`@nucss/rn` brings full CSS layout (Grid, Flex, Block, `calc()`, `@container`), native CSS painting (gradients, inset and multi-layer shadows, masks, `clip-path`, outlines), CSS motion, and Tailwind CSS 4 to stock React Native Fabric (`>=0.86.3 <0.89.0`) with no Rust toolchain required and no dependency on NitroUI or `@nucss/nitro-ui`.

## `@nucss/rn` vs `@nucss/rn-lite` vs `@nucss/nitro-ui`

| Dimension | `@nucss/rn` (`full`) | `@nucss/rn-lite` (`lite`) | `@nucss/nitro-ui` (NitroUI) |
|---|---|---|---|
| Host runtime | Stock React Native Fabric (`>=0.86.3 <0.89.0`) | Stock React Native Fabric (`>=0.86.3 <0.89.0`) | NitroUI (`~0.6.1`) |
| Layout engine | Rust Taffy (`css-layout` + `nucss-rn --features full`) on `<CssView>` islands, Yoga on foreign views | Stock React Native Yoga | Rust Taffy via NitroUI `Layout.h` |
| CSS Grid, Block, `order`, `calc()` mix, `@container`, `cq*` | Yes | Dropped with build warning | Yes |
| Native `CssPaint` (gradients, inset shadows, `mask-image`, `clip-path`, elliptical radii) | Yes (`clip-path` on iOS only) | Dropped with build warning (uses RN `BaseViewProps`) | Yes (`HybridCssView`) |
| Native `CssMotion` (`transition`, `@keyframes`, `@starting-style`, `-nuc-spring()`) | Yes | Yes | Yes |
| Minimum platforms | iOS `16.0+`, Android API `24+` | iOS `15.1+`, Android API `24+` | iOS `16.0+`, Android API `26+` |
| Web / SSR pass-through | Automatic (`@nucss/rn/web`) | Automatic (`@nucss/rn-lite/web`) | NitroUI only |
| Shared JS / Metro / compiler package | `@nucss/rn-shared` (`metro/nuc_css.wasm`) | `@nucss/rn-shared` (`metro/nuc_css.wasm`) | `@nucss/nitro-ui` (`bundler/nuc_css.wasm`) |

Choose `@nucss/rn` when a React Native Fabric app needs CSS Grid, Block layout, mixed `calc()`, `@container` queries, gradients, inset shadows, masks, or `clip-path` on iOS. Choose [`@nucss/rn-lite`](RN-LITE.md) when stock Yoga layout and React Native's built-in `ViewProps` are enough and a smaller native footprint or iOS `15.1` deployment target is required.

[Install and configure](#setup) · [Compatibility](#compatibility) · [Updating Lite or switching to Full](RN-LITE.md#updating-lite)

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
| React Native | Fabric (New Architecture), `>=0.86.3 <0.89.0` on iOS and Android |
| iOS | `16.0+`; prebuilt `NucssRn.xcframework` (`ios-arm64` + universal `ios-arm64_x86_64-simulator`) |
| Android | API 24+, C++20 and the app's NDK. Prebuilt archives cover only `arm64-v8a` and `x86_64`. |
| Expo | Native development or release build. Expo Go lacks the native module. |
| Web & SSR | Pass-through via package conditional exports (`browser` / `default`) |
| Metro | Node.js 22.18.0 or newer. Respect any higher requirement from your app's toolchain. |

The [release matrix](../scripts/ci/rn-install/README.md) targets 0.86.3, 0.87.0 and 0.88.2.
CI builds both profiles on the minimum and runs [runtime smoke tests](internals/BENCH.md#react-native-runtime-smoke)
on 0.88.2. Individual patches between these versions may differ.

## Setup

Install one native runtime in your app. npm brings in `@nucss/rn-shared` at the same version,
including Metro's build-time compiler (`metro/nuc_css.wasm`). No direct Shared dependency, overrides,
NitroUI packages or Rust toolchain are needed.

```sh
npm install --save-exact @nucss/rn@0.4.0
```

For [Tailwind CSS 4](../packages/tailwind/README.md#react-native-fabric), also run
`npm install --save-exact @nucss/tailwind@0.4.0 tailwindcss@4`. The profile and the Tailwind plugin
must have the same nucss version. With Expo, skip the manual native project edits and use the
[config plugin](#expo-development-builds).

### Bare React Native

- **Android** — In `android/gradle.properties` set `reactNativeArchitectures=arm64-v8a,x86_64`.
  Remove any 32-bit ABI overrides from your build commands.
- **iOS** — Use at least 16.0 for `platform :ios` in the Podfile and `IPHONEOS_DEPLOYMENT_TARGET`
  in Xcode. Keep any higher minimum required by the app or React Native. Check the
  [scene lifecycle](RN-LITE.md#ios-27-hosts) and run `(cd ios && pod install)` from the app root.

Keep the stock Babel preset. Wrap `metro.config.js` to compile imported styles and redirect JSX
in application files.

```js
const { getDefaultConfig } = require('@react-native/metro-config')
const { withNucss } = require('@nucss/rn/metro')

module.exports = withNucss(getDefaultConfig(__dirname))
```

### TypeScript and a first stylesheet

Merge the following into `tsconfig.json`, preserving other type entries. Expo projects extend
`expo/tsconfig.base` instead.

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

Create `styles.css` beside `App.tsx`. With Tailwind, put `@import "@nucss/tailwind";` first.

```css
.base { width: 80px; height: 32px; background-color: blue; }
```

```tsx
import './styles.css'
import { View } from 'react-native'

export default function App() {
  return <View className="base" />
}
```

Run `npx tsc --noEmit`, restart Metro and rebuild the native app. Look for a blue rectangle.
The JSX runtime handles `className` automatically. For explicit wrappers, `withCss(View)` from
`@nucss/rn` accepts an object or callback ref to `React.ElementRef<typeof View>`.
A wrapped function component must accept or forward a ref to expose one.

### Expo Development Builds

For example, use Expo SDK 58 with React Native 0.88.2. Add `"@nucss/rn"` to `expo.plugins` in
`app.json`. For Tailwind use `["@nucss/rn", { "tailwind": true }]` instead. To follow the system
theme, install `expo-system-ui` with `npx expo install expo-system-ui` and set
`expo.userInterfaceStyle` to `"automatic"`.

Use the [same TypeScript settings and stylesheet](#typescript-and-a-first-stylesheet) and wrap Expo's
Metro config yourself. The plugin filters Android ABIs during prebuild and leaves Metro and Babel alone.

```js
const { getDefaultConfig } = require('expo/metro-config')
const { withNucss } = require('@nucss/rn/metro')

module.exports = withNucss(getDefaultConfig(__dirname))
```

`withNucss` inserts `@nucss/rn/bootstrap` immediately after React Native's setup module and before Expo's runtime modules, and wraps `serializer.customSerializer` while delegating to Expo's upstream serializer. Any wrapper applied after `withNucss` that replaces `serializer.getModulesRunBeforeMainModule` or `serializer.customSerializer` must preserve both.

The Expo Config Plugin accepts the same options as [`@nucss/rn-lite`](RN-LITE.md#config-plugin-options), with `iosDeploymentTarget` defaulting to `'16.0'` (warning if an explicit option or project deployment target is lower than `16.0`), `androidMinSdkVersion` defaulting to `24`, `newArchEnabled: false` rejected, and Android `reactNativeArchitectures` restricted to `arm64-v8a` and `x86_64`.

Run `npx expo prebuild` followed by `npx expo run:ios` or `npx expo run:android`. See [`apps/rn-showcase`](../apps/rn-showcase/README.md) for a complete Expo Router + `NativeTabs` showcase app wired with `@nucss/rn` and `@nucss/tailwind`.

#### `withNucss` options

`@nucss/rn/metro` exposes the same `withNucss(config, options)` options as [`@nucss/rn-lite/metro`](RN-LITE.md#withnucss-options) (`input`, `jsxRuntime`, `jsxInclude`, `tailwind`, `checkTailwindVersions`, `silentWarnings`, `verboseWarnings`, `watch`, `warn`), compiling every stylesheet with `TargetProfile::RnFull` (mode `4`).

For Tailwind stylesheets, Metro uses source maps to point to your CSS, including imported
rules and `@utility` definitions. For generated utilities it names the class and up to three
files where Tailwind found it. Metro lists app code first and favors matches in `className`,
`cn()` and `cva()` over plain words. A location marked `generated Tailwind CSS` refers to
the preprocessor output when Metro cannot verify the original location.

The summary groups `file:` utilities on one line because React Native has no file input.
Warnings for utilities found only in tests, mocks or files outside JS/TS appear with
`verboseWarnings: true` and remain in the result. Invalid classes left out of the build
still appear in the summary.

Metro scans shared files, `*.native.*` and the target platform’s sources. An iOS scan skips
`*.web.*` and `*.android.*`, and an Android scan skips `*.web.*` and `*.ios.*`. Web scans
the full source set. Hot CSS keeps separate modules and hashes for iOS and Android.

The native compiler checks CSS syntax even in platform queries that cannot match the target.
It omits those rules and selectors that can never match, including the web-only Preflight
in `@nucss/tailwind/react-native-web.css`. If you import Preflight for native too, Metro
groups its warnings on one line. Your `@layer base` rules and local reset files still get
individual diagnostics.
Use `verboseWarnings: true` for every warning with its source or `silentWarnings: true`
to suppress printing. Both modes retain the full `warnings` array and report build errors.

When Metro reports an unknown element, check the spelling and case of the type selector.
It matches a React Native host type (`View`, `Text`, `ScrollView`, `Image` or `TextInput`).
For a custom component, pass a class to its host view.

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

## Local fonts

Full and Lite can load static TTF and OTF files from your app's CSS. Resolve each URL relative to
the stylesheet that declares the face, including a stylesheet loaded through `@import`.

```css
@font-face {
  font-family: Brand;
  src: url("./fonts/Brand-Regular.ttf");
  font-weight: 400;
}

@font-face {
  font-family: Brand;
  src: url("./fonts/Brand-Bold.ttf");
  font-weight: 700;
}

.title {
  font-family: Brand;
  font-weight: 700;
}
```

Import the stylesheet at startup, before rendering `<Text className="title">`. Metro includes the
font data in the app bundle. Each file adds to the bundle size and the work done at startup.
Use static regular and bold faces (400 and 700), upright or italic. The compiler warns about
unsupported sources such as WOFF2 and keeps a supported fallback in the same `src` list.

If the app already links a font through native resources or the `expo-font` config plugin, use its
registered name in `font-family` directly. Declaring the same file in CSS also puts it in the JS
bundle. If you use Expo's `useFonts`, wait for the fonts before rendering the text that needs them.
Your app controls the splash screen. Use one loader for each font.

On iOS, choose files from the same native family for all weights and styles of a CSS family.
If another font already has the same PostScript name, the app keeps the registered font. Restart
the app after changing a file in place under the same PostScript name during development.

## Supported CSS (`TargetProfile::RnFull`)

Invalid CSS syntax or unknown properties fail compilation with a build error. Valid CSS not supported by the target emits a warning and is dropped cleanly.

Metro omits rules whose `@media (platform: …)` condition cannot match the target, including Tailwind's
`ios:`, `android:`, `native:` (iOS or Android) and `web:` variants. The native engine evaluates the remaining
conditions. On web, Metro resolves the queries before the CSS reaches the browser.

### Layout (Taffy via `css-layout`)

- **Calculated sizes** such as `height: calc-size(auto, size / 2)` use the space a stretched item would occupy in its flex line or grid area, after margins. In a 160-point flex row with no margins, the item is 80 points high. With `align-self: flex-start` and 40 points of content, it is 20 points high.
- **Display modes:** `display: grid`, `inline-grid`, `flex`, `inline-flex`, `block`, `flow-root`, `contents`, `none` (dynamically switchable on the same `<CssView>` without unmounting).
- **CSS Grid:** `grid-template-columns`, `grid-template-rows`, `grid-template-areas`, `grid-auto-columns`, `grid-auto-rows`, `grid-auto-flow`, `grid-column-*`, `grid-row-*`, `repeat()`, `auto-fill`, `auto-fit`, `minmax()`, `fr`, `justify-items`, `justify-self`, `gap` / `row-gap` / `column-gap`, `order`.
- **Block & Flexbox:** margin collapse, `flex-*`, `justify-content`, `align-items`, `align-self`, `align-content`, `aspect-ratio`, `box-sizing`, `position` (`relative`, `absolute`, `static`), `overflow` (`visible`, `hidden`, `clip`, `scroll`), `z-index`, `direction`, RTL logical properties (`ps-*`, `pe-*`, `ms-*`, `me-*`, `start-*`, `end-*`, `border-inline-*`, `border-start-*`).
- **Sizing & math:** `calc()`, `min()`, `max()`, `clamp()` (including mixed `%` and lengths), `min-content`, `max-content`, `fit-content`, `fit-content(...)`, `vw`/`vh`/`dvw`/`dvh`, `rem`, `em`, `env(safe-area-inset-*)`.
- **Container queries:** `container-type` (`inline-size`, `size`, `normal`), `container-name`, `@container` size and style queries (unnamed, named `@container/card`, and nested containers), and container-relative units (`cqw`, `cqh`, `cqi`, `cqb`, `cqmin`, `cqmax`).

### Sizing a ScrollView

Full's JSX runtime replaces a React Native `View` with `CssView` even when it has no class.
A width and height alone can leave that parent in block layout, where a stock `ScrollView`
can grow to the height of its content. Give the parent a height and make it a flex column
so the scroll viewport fits the parent. Lite keeps the stock Yoga parent.

```css
.viewport { display: flex; flex-direction: column; }
```

```tsx
<View className="viewport" style={{ width: 210, height: 70 }}>
  <ScrollView>
    <View style={{ height: 130 }}>
      <Text>Scroll me</Text>
    </View>
  </ScrollView>
</View>
```

### Inline gaps in Full

With no explicit `display`, an effective inline `gap`, `rowGap` or `columnGap` can select flex layout.
For example, on a parent with CSS `flex-direction: row`, changing inline `gap` from 9 to 0 removes
the space but keeps the row. Removing the property can return the container to block layout.
Set `display: block` to keep block layout or `display: flex` to keep the row after removing the gap.
This rule applies only to Full and only to inline gaps.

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

On native, `className` on `TouchableOpacity`, `TouchableHighlight` and `Modal` styles the animated view,
the underlay container and the modal content view respectively. For `TouchableWithoutFeedback` and
`TouchableNativeFeedback`, put the class on their single child. See the
[composite component examples and forwarding limits](RN-LITE.md#composite-components-and-classname-props).

On Android 16 with RN 0.88.2, a stock `Animated.View` can retain its last opacity when switching
from `Animated.timing` with `useNativeDriver: true` to a number, even without nucss.
Use one source for opacity on that element. A CSS `!important` rule cannot prevent a later native driver write.

### Centering modal content

React Native gives the modal content view `flex: 1`. With Tailwind, put the alignment classes
directly on `Modal` to center a button in the available content area. System bars and the
presentation style can change the size of that area. Padding on the parent that opens the
modal stays outside the modal window.

```tsx
<Modal visible={open} transparent onRequestClose={close} className="items-center justify-center">
  <Pressable onPress={close}>
    <Text>Close</Text>
  </Pressable>
</Modal>
```

## Current boundaries

Both native Fabric profiles use React Native text. Both apply `resolution` queries using the
device pixel ratio. For example, `@import "./hi.css" supports(display: grid) (min-resolution: 2dppx);`
applies on Full at 2x and above. Lite skips that import because Yoga lacks Grid.

- **Selection and shadows:** `user-select: all` cannot guarantee atomic selection. Use one `text-shadow`.
  If a later declaration lists multiple shadows, the earlier supported shadow still applies.
  Some unsupported values can be detected only after `var()` substitution on an element, so build warnings
  cannot cover every dynamic value.
- **Animating a background:** Use `background-color` in [keyframes](MOTION.md#react-native-fabric).
  In an ordinary rule with an unsupported URL, an explicit background color can still apply.

- **Text rendering:** `<Text>` uses stock React Native Fabric `ParagraphProps` (standard color, font family/size/weight/style, line height, letter spacing, decoration, single text shadow, `line-clamp`, `text-overflow`); advanced typography properties that require a custom text host (`text-decoration-style: wavy`, multiple `text-shadow` layers, `font-variation-settings`, `hyphens`) are dropped with a warning.
- **CSS images:** Metro does not package image URLs from CSS. Use React Native `<Image>` or CSS gradients for backgrounds. For font files, see [Local fonts](#local-fonts).
- **Keyword size interpolation:** `interpolate-size: allow-keywords` (animating `height: 0` to `height: auto`) is unsupported in `@nucss/rn` and is dropped with a warning.
- **Platform differences:** `clip-path` is drawn on iOS only (see [PLATFORMS.md](PLATFORMS.md)). On Android, `nativeBackgroundAndroid` ripple feedback under `CssPaint` renders in the view's foreground slot above child views.
- **One runtime per app:** `@nucss/rn`, `@nucss/rn-lite`, and `@nucss/nitro-ui` are mutually exclusive in a single native application (`@nucss/rn` and `@nucss/nitro-ui` both ship the `com.nucss.paint` / `com.nucss.motion` Android classes and Swift `CssPaint` sources).

### Known issues on Android

- **Text shadows.** On Android 16 with React Native 0.88.2, `text-shadow: 4px 5px 0 blue`
  produces no visible shadow. Plain React Native shows the same behavior with
  `textShadowRadius: 0`. For a soft edge, try `text-shadow: 4px 5px 3px blue`. For a sharp
  offset, draw a second copy of the text behind the first and hide it from accessibility.
- **Additive blending.** On Android 16 with React Native 0.88.2, an opaque blue layer over
  red with `mix-blend-mode: plus-lighter` produces magenta in both bare React Native and
  Expo 58.1.2. This applies to solid and gradient layers.
  When checking another device or version, switch the same layers to `normal` (blue) and
  `multiply` (black) to verify that the blend mode changes.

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
