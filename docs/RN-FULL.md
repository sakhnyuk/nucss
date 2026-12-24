# React Native Fabric — full CSS (`@nucss/rn`)

`@nucss/rn` brings full CSS layout (Grid, Flex, Block, `calc()`, `@container`), native CSS painting (gradients, inset and multi-layer shadows, masks, `clip-path`, outlines), CSS motion, and Tailwind CSS 4 to stock React Native Fabric (`>=0.86.3 <0.90.0`) with no Rust toolchain required and no dependency on NitroUI or `@nucss/nitro-ui`.

## `@nucss/rn` vs `@nucss/rn-lite` vs `@nucss/nitro-ui`

| Dimension | `@nucss/rn` (`full`) | `@nucss/rn-lite` (`lite`) | `@nucss/nitro-ui` (NitroUI) |
|---|---|---|---|
| Host runtime | Stock React Native Fabric (`>=0.86.3 <0.90.0`) | Stock React Native Fabric (`>=0.86.3 <0.90.0`) | NitroUI (`~0.7.0`) |
| Layout engine | Rust Taffy on `<CssView>` islands, Yoga on foreign views | Stock React Native Yoga | Rust Taffy via NitroUI `Layout.h` |
| CSS Grid, Block, `order`, `calc()` mix, `@container`, `cq*` | Yes | Dropped with build warning | Yes |
| Native `CssPaint` (gradients, inset shadows, `mask-image`, `clip-path`, elliptical radii) | Yes (`clip-path` on iOS only) | Dropped with build warning (uses RN `BaseViewProps`) | Yes (`HybridCssView`) |
| Native `CssMotion` (`transition`, `@keyframes`, `@starting-style`, `-nuc-spring()`) | Yes | Yes | Yes |
| Minimum platforms | iOS `16.0+`, Android API `24+` | iOS `15.1+`, Android API `24+` | iOS `16.0+`, Android API `26+` |
| Web / SSR pass-through | Automatic (`@nucss/rn/web`) | Automatic (`@nucss/rn-lite/web`) | NitroUI only |
| Shared JS / Metro / compiler package | `@nucss/rn-shared` (`metro/nuc_css.wasm`) | `@nucss/rn-shared` (`metro/nuc_css.wasm`) | `@nucss/nitro-ui` (`bundler/nuc_css.wasm`) |

Choose `@nucss/rn` when a React Native Fabric app needs CSS Grid, Block layout, mixed `calc()`, `@container` queries, gradients, inset shadows, masks, or `clip-path` on iOS. Choose [`@nucss/rn-lite`](RN-LITE.md) when stock Yoga layout and React Native's built-in `ViewProps` are enough and a smaller native footprint or iOS `15.1` deployment target is required.

### Layout defaults: Full vs Lite

| Behavior | Full (`@nucss/rn`) | Lite (`@nucss/rn-lite`) |
|---|---|---|
| `<View>` host | Substituted with `<CssView>` automatically by the JSX runtime | Stock React Native `<View>` |
| Default display | Supports CSS `block`, `flex`, and `grid` (unclassed `<View>` can enter block layout; set `display: flex` on parents of `ScrollView` — see [Sizing a ScrollView](#sizing-a-scrollview)) | Yoga flex container (`display: flex; flex-direction: column`); `display: block` is web-only and dropped on native |
| `display: flex` direction | CSS `row` when `display: flex` is declared in CSS | Yoga `column` unless `flex-direction` is set |
| Inline `gap` without explicit `display` | Effective inline `gap` can select flex layout (see [Inline gaps in Full](#inline-gaps-in-full)) | Always a Yoga flex container |
| Visual effects | Native `CssPaint` for gradients, inset shadows, masks, elliptical radii, and `clip-path` (iOS) | Stock React Native `ViewProps` (solid colors, outer shadows, standard radii) |

[Install and configure](#setup) · [Compatibility](#compatibility) · [Metro and Expo options](RN-SETUP-OPTIONS.md) · [Updating or switching profiles](RN-SETUP-OPTIONS.md#updating-and-switching-profiles)

## Architecture

Metro compiles all reachable app `.css` files at build time via WebAssembly (`TargetProfile::RnFull`) into one binary stylesheet. At runtime, the zero-Babel JSX runtime maps `<View>` to `<CssView>`, a Fabric commit hook evaluates the cascade in Rust, Yoga handles simple containers while Taffy lays out CSS Grid / `@container` / `calc()` subtrees, and shared Swift/Kotlin painters render custom CSS effects.

For the full C++20 `CommitHook`, `CssViewShadowNode`, Taffy island, `FormsView` flattening, and `CssViewState` internals, see [React Native Fabric internals](internals/RN-ARCHITECTURE.md#full-nucssrn).

## Compatibility

| Dimension | Support |
|---|---|
| React Native | Fabric (New Architecture), `>=0.86.3 <0.90.0` on iOS and Android |
| iOS | `16.0+`; prebuilt `NucssRn.xcframework` (`ios-arm64` + universal `ios-arm64_x86_64-simulator`) |
| Android | API 24+, C++20 and the app's NDK. Prebuilt archives cover only `arm64-v8a` and `x86_64`. |
| Expo | Native development or release build. Expo Go lacks the native module. |
| Web & SSR | Pass-through via package conditional exports (`browser` / `default`) |
| Metro | Node.js 22.18.0 or newer. Respect any higher requirement from your app's toolchain. |

The [release matrix](../scripts/ci/rn-install/README.md) targets 0.86.3, 0.87.0, 0.88.2 and 0.89.1.
CI builds both profiles on the minimum and runs [runtime smoke tests](internals/BENCH.md#react-native-runtime-smoke)
on 0.88.2. Individual patches between these versions may differ.

## Setup

Install one native runtime in your app. npm brings in `@nucss/rn-shared` at the same version,
including Metro's build-time compiler (`metro/nuc_css.wasm`). No direct Shared dependency, overrides,
NitroUI packages or Rust toolchain are needed.

```sh
npm install --save-exact @nucss/rn@0.6.0
```

For [Tailwind CSS 4](RN-TAILWIND.md), also run
`npm install --save-exact @nucss/tailwind@0.6.0 tailwindcss@4`. The profile and the Tailwind plugin
must have the same nucss version. With Expo, skip the manual native project edits and use the
[config plugin](#expo-development-builds).

### Bare React Native

- **Android** — In `android/gradle.properties` set `reactNativeArchitectures=arm64-v8a,x86_64`.
  Remove any 32-bit ABI overrides from your build commands.
- **iOS** — Set `IPHONEOS_DEPLOYMENT_TARGET` to at least 16.0 in Xcode. Keep any higher minimum
  required by the app or React Native. Check the [scene lifecycle](RN-SETUP-OPTIONS.md#ios-27-hosts).
  For CocoaPods, match the Podfile target and run `(cd ios && pod install)` from the app root.
  For SwiftPM, check the [package requirements](RN-SETUP-OPTIONS.md#ios-dependency-managers).

Keep the stock Babel preset. Wrap `metro.config.js` to compile imported styles and redirect JSX
in application files.

```js
const { getDefaultConfig } = require('@react-native/metro-config')
const { withNucss } = require('@nucss/rn/metro')

module.exports = withNucss(getDefaultConfig(__dirname))
```

See [`withNucss` options](RN-SETUP-OPTIONS.md#withnucss-options) for `input`, `jsxRuntime`, `jsxInclude`, warning controls, and Tailwind scanning details.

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

Use a native build with Expo SDK 58 (React Native 0.88.2) or SDK 59 (React Native 0.89.1).
On SDK 59, choose [SwiftPM or CocoaPods](RN-SETUP-OPTIONS.md#ios-dependency-managers) before prebuild.
Add `"@nucss/rn"` to `expo.plugins` in
`app.json`. For Tailwind use `["@nucss/rn", { "tailwind": true }]` instead. To follow the system
theme, install `expo-system-ui` with `npx expo install expo-system-ui` and set
`expo.userInterfaceStyle` to `"automatic"`.

Use the [same TypeScript settings and stylesheet](#typescript-and-a-first-stylesheet) and wrap Expo's
Metro config yourself. The plugin filters Android ABIs during prebuild and leaves Metro, Babel and the
[iOS dependency manager](RN-SETUP-OPTIONS.md#ios-dependency-managers) alone.

```js
const { getDefaultConfig } = require('expo/metro-config')
const { withNucss } = require('@nucss/rn/metro')

module.exports = withNucss(getDefaultConfig(__dirname))
```

`withNucss` inserts `@nucss/rn/bootstrap` immediately after React Native's setup module and before Expo's runtime modules, and wraps `serializer.customSerializer` while delegating to Expo's upstream serializer. Any wrapper applied after `withNucss` that replaces `serializer.getModulesRunBeforeMainModule` or `serializer.customSerializer` must preserve both.

See [Expo config plugin options](RN-SETUP-OPTIONS.md#expo-config-plugin-options) (`iosDeploymentTarget` defaults to `'16.0'`, `androidMinSdkVersion` defaults to `24`, `newArchEnabled: false` is rejected, and `reactNativeArchitectures` is restricted to `arm64-v8a` and `x86_64`).

Run `npx expo prebuild` followed by `npx expo run:ios` or `npx expo run:android`. See [`apps/rn-showcase`](../apps/rn-showcase/README.md) for a complete Expo Router + `NativeTabs` showcase app wired with `@nucss/rn` and `@nucss/tailwind`. For Web/SSR pass-through and Jest configuration, see [Web, Expo Web, Vite, SSR and Jest](RN-WEB-AND-TESTS.md).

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

- **CSS motion:** native `transition`, `@keyframes`, `@starting-style`, `transition-behavior: allow-discrete`, `prefers-reduced-motion`, `-nuc-spring()`, `resetMotion()`, and `onTransitionRun` / `onTransitionStart` / `onTransitionEnd` / `onTransitionCancel` / `onAnimationStart` / `onAnimationEnd` / `onAnimationIteration` / `onAnimationCancel`. See [Motion in React Native](RN-MOTION.md).
- **Inline style & `!important` cascade:** explicit inline `style` overrides normal CSS rules on both layout and visual channels; CSS `!important` overrides inline `style`. Removing an inline property restores the underlying stylesheet rule cleanly. See [Stylesheet loading and priority](RN-STYLING.md#stylesheet-loading-and-priority).
- **Selectors & inheritance:** full cascade, `@layer`, `:root`, `:is()`, `:where()`, `:not()`, `:has()`, `:active`, `:focus`, `:focus-within`, `:disabled`, `:enabled`, `:checked`, `:invalid`, `:hover`, `:dir(ltr|rtl)`, `:nth-child()`, attribute selectors, and inheritance of custom properties (`--*`) and text styles across `<View>` / `<CssView>` / `<Text>` trees. See [Styling React Native components](RN-STYLING.md#inheritance-and-selectors).
- **Targets & composite props:** `registerCssTarget`, composite `*ClassName` props, and `Modal` / `Touchable*` forwarding. See [Targets and composite props](RN-TARGETS.md).
- **JS values & theming:** `documentElement`, `setColorScheme`, `getColorSchemePreference`, `useColorScheme`, `getCSSVariable`, `useCSSVariable`, `subscribeCSSValues`, `<CSSScope>` (rendered as `<CssView>` so it stays inside the Taffy island), `setSafeAreaInsets`, and 26 semantic platform color roles (`var(--label)`, `var(--background)`, …). See [Hooks and theming](RN-HOOKS.md) and [Platform color roles](JS-VALUES.md#color-roles).

## Current boundaries

Shared Fabric limits (stock React Native `<Text>`, local fonts, CSS URL images, `interpolate-size: allow-keywords`, `resolution` queries, and one runtime per app) are documented in [Shared Fabric limits](RN-STYLING.md#shared-fabric-limits) and [Fonts and images](RN-STYLING.md#fonts-and-images).

Full-specific boundaries:

- **Animating a background:** Use `background-color` in [keyframes](RN-MOTION.md#limits). In an ordinary rule with an unsupported URL, an explicit background color can still apply.
- **Platform differences:** `clip-path` is drawn on iOS only (see [iOS and Android](PLATFORMS.md)). On Android, `nativeBackgroundAndroid` ripple feedback under `CssPaint` renders in the view's foreground slot above child views.

### Known issues on Android

- **Additive blending.** On Android 16 with React Native 0.88.2, an opaque blue layer over
  red with `mix-blend-mode: plus-lighter` produces magenta in both bare React Native and
  Expo 58.1.2. This applies to solid and gradient layers.
  When checking another device or version, switch the same layers to `normal` (blue) and
  `multiply` (black) to verify that the blend mode changes.
- See also [Shared Fabric limits](RN-STYLING.md#shared-fabric-limits) for Android 16 `text-shadow` radius `0` and `Animated.View` native-driver opacity behavior.

## Troubleshooting

- **iOS deployment target error:** Set the app target to at least iOS 16.0 in Xcode.
  For CocoaPods, match it in the Podfile. For SwiftPM, [sync dependencies](RN-SETUP-OPTIONS.md#ios-dependency-managers) after updating the target.
- **`global.__nucRn is not installed`:** Verify New Architecture (`RCT_NEW_ARCH_ENABLED=1` / `newArchEnabled=true`) is enabled and rebuild native targets (sync native dependencies on iOS, clean Gradle build on Android). Use an Expo Development Build rather than Expo Go.
- **Android 32-bit ABIs:** `@nucss/rn` ships 64-bit prebuilt archives (`arm64-v8a` and `x86_64`). Set `reactNativeArchitectures=arm64-v8a,x86_64` in `android/gradle.properties` (done automatically by the Expo Config Plugin).
- **`<View>` did not get Grid / `CssPaint` styling:** Confirm `metro.config.js` wraps the config with `withNucss` from `@nucss/rn/metro` (not `@nucss/rn-lite/metro`), `jsxRuntime` is not `false`, and any workspace/UI library under `node_modules/` is matched by `jsxInclude` — or render `<CssView>` from `@nucss/rn` explicitly.
- **Tailwind utilities overridden on Web:** Import `@import "@nucss/tailwind/react-native-web.css";` so utilities sit unlayered above `react-native-web`'s resets.
- **Jest `SyntaxError` or skipped bootstrap:** Configure `@nucss/rn/jest` (see [Tests (Jest)](RN-WEB-AND-TESTS.md#tests-jest)).

## Moved sections

- <a id="withnucss-options"></a>[`withNucss` options](RN-SETUP-OPTIONS.md#withnucss-options)
- <a id="web-expo-web-vite-and-ssr"></a>[Web, Expo Web, Vite, and SSR](RN-WEB-AND-TESTS.md#web-expo-web-vite-and-ssr)
- <a id="local-fonts"></a>[Local fonts](RN-STYLING.md#fonts-and-images)
- <a id="centering-modal-content"></a>[Centering modal content](RN-TARGETS.md#centering-modal-content)
- <a id="tests-jest"></a>[Tests (Jest)](RN-WEB-AND-TESTS.md#tests-jest)
