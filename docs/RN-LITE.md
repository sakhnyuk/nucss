# React Native Fabric (`@nucss/rn-lite`)

`@nucss/rn-lite` brings real CSS and Tailwind CSS 4 to stock React Native Fabric (`>=0.86.3 <0.90.0`) with no Rust toolchain required and no dependency on NitroUI or `@nucss/nitro-ui`.

[Install and configure](#setup) · [Compatibility](#compatibility) · [Metro and Expo options](RN-SETUP-OPTIONS.md) · [Updating Lite or switching to Full](RN-SETUP-OPTIONS.md#updating-and-switching-profiles)

### Layout defaults: Lite vs Full

| Behavior | Lite (`@nucss/rn-lite`) | Full (`@nucss/rn`) |
|---|---|---|
| `<View>` host | Stock React Native `<View>` (Yoga) | Substituted with `<CssView>` (Yoga + Taffy islands) |
| Default display | Always a Yoga flex container (`display: flex; flex-direction: column`); `display: block` is web-only and dropped on native — write `hidden md:flex` | Supports CSS `block`, `flex`, and `grid` |
| Grid, `@container`, mixed `calc()` | Dropped with a build warning | Supported via Taffy |
| Painting | Stock React Native `ViewProps` (solid backgrounds, outer `box-shadow`, standard `border-radius`) | Adds `CssPaint` (gradients, inset shadows, masks, elliptical radii, `clip-path` on iOS) |
| Minimum iOS target | `15.1+` | `16.0+` |

Choose [`@nucss/rn`](RN-FULL.md) when you need CSS Grid, Block layout, `@container` queries, gradients, inset shadows, or masks.

## Architecture

Metro compiles all reachable app `.css` files at build time via WebAssembly (`TargetProfile::RnLite`) into one binary stylesheet. At runtime, the zero-Babel JSX runtime attaches normalized CSS metadata to stock React Native Fabric elements without mutating `nativeID`, and a C++20 Fabric commit hook evaluates the cascade in Rust and clones updated Yoga and visual props onto dirty `ShadowNode` instances.

For the full C++20 `UIManagerCommitHook` pipeline and release benchmark numbers, see [React Native Fabric internals](internals/RN-ARCHITECTURE.md#lite-nucssrn-lite).

## Compatibility

| Dimension | Support |
|---|---|
| React Native | Fabric (New Architecture), `>=0.86.3 <0.90.0` on iOS and Android |
| iOS | `15.1+`; prebuilt `NucssRnLite.xcframework` (`ios-arm64` + universal `ios-arm64_x86_64-simulator`) |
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
npm install --save-exact @nucss/rn-lite@0.6.0
```

For [Tailwind CSS 4](RN-TAILWIND.md), also run
`npm install --save-exact @nucss/tailwind@0.6.0 tailwindcss@4`. The profile and the Tailwind plugin
must have the same nucss version. With Expo, skip the manual native project edits and use the
[config plugin](#expo-development-builds).

### Bare React Native

- **Android** — In `android/gradle.properties` set `reactNativeArchitectures=arm64-v8a,x86_64`.
  Remove any 32-bit ABI overrides from your build commands.
- **iOS** — Set `IPHONEOS_DEPLOYMENT_TARGET` to at least 15.1 in Xcode. Keep any higher minimum
  required by the app or React Native. Check the [scene lifecycle](RN-SETUP-OPTIONS.md#ios-27-hosts).
  For CocoaPods, match the Podfile target and run `(cd ios && pod install)` from the app root.
  For SwiftPM, check the [package requirements](RN-SETUP-OPTIONS.md#ios-dependency-managers).

Keep the stock Babel preset. Wrap `metro.config.js` to compile imported styles and redirect JSX
in application files.

```js
const { getDefaultConfig } = require('@react-native/metro-config')
const { withNucss } = require('@nucss/rn-lite/metro')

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
    "jsxImportSource": "@nucss/rn-lite",
    "types": ["react-native", "@nucss/rn-lite/css"]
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
`@nucss/rn-lite` accepts an object or callback ref to `React.ElementRef<typeof View>`.
A wrapped function component must accept or forward a ref to expose one.

### Expo Development Builds

Use a native build with Expo SDK 58 (React Native 0.88.2) or SDK 59 (React Native 0.89.1).
On SDK 59, choose [SwiftPM or CocoaPods](RN-SETUP-OPTIONS.md#ios-dependency-managers) before prebuild.
Add `"@nucss/rn-lite"` to `expo.plugins` in
`app.json`. For Tailwind use `["@nucss/rn-lite", { "tailwind": true }]` instead. To follow the system
theme, install `expo-system-ui` with `npx expo install expo-system-ui` and set
`expo.userInterfaceStyle` to `"automatic"`.

Use the [same TypeScript settings and stylesheet](#typescript-and-a-first-stylesheet) and wrap Expo's
Metro config yourself. The plugin filters Android ABIs during prebuild and leaves Metro, Babel and the
[iOS dependency manager](RN-SETUP-OPTIONS.md#ios-dependency-managers) alone.

```js
const { getDefaultConfig } = require('expo/metro-config')
const { withNucss } = require('@nucss/rn-lite/metro')

module.exports = withNucss(getDefaultConfig(__dirname))
```

`withNucss` runs `@nucss/rn-lite/bootstrap` right after React Native's setup, before the modules Expo runs ahead of
the app, and wraps `serializer.customSerializer` while delegating to Expo's upstream serializer. The bootstrap wraps
Fabric's node functions, and React Native's renderer keeps the functions it finds when it loads, so nothing may load
the renderer first: Expo's `@expo/metro-runtime` does, through `expo-asset` and `Image`. A wrapper applied after
`withNucss` that replaces `serializer.getModulesRunBeforeMainModule` or `serializer.customSerializer` has to preserve
both. In development the bootstrap reports a renderer that loaded first with a console error; `className` then styles
nothing.

See [Expo config plugin options](RN-SETUP-OPTIONS.md#expo-config-plugin-options) (`iosDeploymentTarget` defaults to `'15.1'`, `androidMinSdkVersion` defaults to `24`, `newArchEnabled: false` is rejected, and `reactNativeArchitectures` is restricted to `arm64-v8a` and `x86_64`).

Then run `npx expo prebuild` followed by `npx expo run:ios` or `npx expo run:android`. For Web/SSR pass-through and Jest configuration, see [Web, Expo Web, Vite, SSR and Jest](RN-WEB-AND-TESTS.md).

## Shared React Native guides

Both Fabric profiles share the same styling, target, theming, and motion guides:

- [Styling React Native components](RN-STYLING.md) — `.css` loading, Hot CSS reload, inline priority, inheritance, interactive states (`:active`, `:focus`, `:checked`, `:invalid`), local fonts, and shared Fabric limits
- [Targets and composite props](RN-TARGETS.md) — built-in Fabric targets, `registerCssTarget`, composite `*ClassName` props, and `Modal` centering
- [Hooks and theming](RN-HOOKS.md) & [Platform color roles](JS-VALUES.md#color-roles) — `setColorScheme`, `useColorScheme`, `documentElement`, `useCSSVariable`, `<CSSScope>`, `setSafeAreaInsets`, and 26 semantic platform color roles (`var(--label)`, `var(--background)`, …)
- [Motion in React Native](RN-MOTION.md) — `transition`, `@keyframes`, `@starting-style`, `-nuc-spring()`, and motion events

## Supported and dropped CSS (`TargetProfile::RnLite`)

Invalid CSS syntax or unknown properties in the app's CSS fail compilation with an error. Unsupported valid CSS produces a warning and the compiler drops the unsupported declaration.
Full adds Grid, container queries and custom paint. See [Shared Fabric limits](RN-STYLING.md#shared-fabric-limits) for limits shared by both profiles and [Fonts and images](RN-STYLING.md#fonts-and-images) for static TTF and OTF files.
Use `@supports (display: grid)` to guard Full-only rules in a shared stylesheet. Lite skips the same
condition on `@import`, including on high-density screens.

A Tailwind class whose CSS is not CSS is a warning when the class brings that CSS itself (an arbitrary value, property or variant: `w-[12ppx]`, `bg-[--x]`) and Tailwind found it in a scanned file. The warning names the class and the file, line and column it was found at, and the class is left out of the stylesheet; Tailwind runs again without it. A class from an `@utility` or the theme, an `@apply`, and any other CSS the app writes stay errors. To keep notes and fixtures out of the scan, use `source()` on the import or `@source not` (see the [Tailwind README](../packages/tailwind/README.md#which-files-are-scanned)).

### Supported

| Category | Properties & values |
|---|---|
| Layout (Yoga) | `display` (`flex`, `none`, `contents`; `block` and the other flow values are web-only, see below), `position` (`relative`, `absolute`, `static`), `flex-*`, `justify-content`, `align-items`, `align-self`, `align-content`, `gap`, `row-gap`, `column-gap`, `width`, `height`, `min-*`, `max-*`, `aspect-ratio`, `padding*`, `margin*`, `top`/`right`/`bottom`/`left`, logical `*-inline-*` / `*-block-*`, `overflow` (`visible`, `hidden`, `scroll`), `direction`, `z-index`, `box-sizing` |
| Visuals | `background-color`, `opacity`, `border-*-width`, `border-*-color`, `border-*-style` (`solid`, `dotted`, `dashed`, `none`), `border-*-radius` (single length, `%`, or a calculation yielding one non-negative absolute length per corner, including Tailwind’s `rounded-full`), `outline-width`, `outline-style` (`solid`, `dotted`, `dashed`, `none`), `outline-color`, `outline-offset`, outer `box-shadow`, `visibility`, `pointer-events`, `color-scheme`, `accent-color` |
| Transforms & compositing | `transform`, `translate`, `rotate`, `scale`, `transform-origin`, `perspective`, `backface-visibility`, `filter` (standard CSS filter functions), `mix-blend-mode` |
| Typography | `color`, `font-family`, `font-size`, `font-weight`, `font-style`, `line-height`, `letter-spacing`, `text-align`, `text-transform`, `text-decoration-line` (`none`, `underline`, `line-through`), `text-decoration-color`, `text-decoration-style` (`solid`, `double`, `dotted`, `dashed`), `font-variant-numeric`, `font-variant-caps`, `line-clamp`, `text-overflow`, `text-wrap`, single `text-shadow`, `user-select` |
| Images | `object-fit` (`cover`, `contain`, `fill`, `none`) |
| Motion | `transition-*`, `animation-*` (`animation-timeline: auto`), `@keyframes`, `@starting-style`, `-nuc-spring()` |
| `@media` | `width`, `height`, `aspect-ratio`, `orientation`, `prefers-color-scheme`, `prefers-contrast`, `prefers-reduced-motion`, `platform`, and `resolution` / `min-resolution` / `max-resolution` (`dppx`, `x`, `dpi`, `dpcm`) from the device pixel ratio, followed live |

`@nucss/rn-lite` lays out with Yoga, where a native view is always a flex container. `display: block`, `flow-root`,
`inline`, `inline-block` and `inline-flex` are web-only: the web keeps them, and iOS and Android drop them with a
warning. To show a view hidden with `hidden`, use `flex`: `hidden md:flex`, not `hidden md:block`. For native block layout, use [Full](RN-FULL.md#layout-taffy-via-css-layout).

React Native draws a `dashed` or `dotted` border only when the four sides have one color: with different colors per
side, iOS draws no such border and Android draws it solid. `@nucss/rn-lite` gives the sides without a width the color
of the others, so `border-t-2 border-dashed` is dashed on iOS. On Android, a `dashed` or `dotted` border with rounded
corners also needs one width for the four sides (`border-2 border-dashed rounded-lg`); with different widths per side,
it is drawn solid.

### Known issues on Android

- **Border direction.** CSS left and right borders stay on their physical sides. In RTL,
  start moves to the right and end to the left. This also applies to hairlines. Inline-only
  borders follow React Native’s RTL settings. Test asymmetric borders separately if you
  enable experimental Fabric modes that accumulate or bypass raw props.
- **Changing border colors.** On Android 16 with React Native 0.86.3, 0.87.0 and 0.88.2,
  switching a rectangular view from one border color to different colors per side can
  make the borders look thicker than their layout insets. This also happens with inline
  styles in plain React Native. To check for this behavior, compare the updated view
  with a newly mounted view that has the same final styles.
- See also [Shared Fabric limits](RN-STYLING.md#shared-fabric-limits) for Android 16 `text-shadow` radius `0` and `Animated.View` native-driver opacity behavior.

### Dropped with a build warning

| Category | Dropped properties / values |
|---|---|
| Grid & order | `display: grid` / `inline-grid`, `grid-*`, `justify-items`, `justify-self`, `order` |
| Flow layout (web-only) | `display: block` / `flow-root` / `inline` / `inline-block` / `inline-flex` |
| Positioning & sizing | `position: fixed` / `sticky`, `overflow: clip`, `min-content`, `max-content`, `fit-content`, `stretch`, `calc-size()`, mixed `%` + length `calc()` on Yoga dimensions, `interpolate-size: allow-keywords` |
| Container queries | `container-type`, `container-name`, `cqw` / `cqh` / `cqi` / `cqb` / `cqmin` / `cqmax` units |
| Custom paint & masks | `background-image` (except `none`), `background-size/position/repeat/origin/clip/blend-mode/attachment`, `mask-*`, `clip-path`, `corner-shape`, `backdrop-filter`, `filter: -nuc-material(...)`, inset `box-shadow`, elliptical `border-radius`, radius calculations with percentages or relative units, `double`/`groove`/`ridge`/`inset`/`outset` borders |
| 3D / compositing | `transform-box`, `transform-style`, `perspective-origin`, `isolation` |
| Advanced typography & media | `text-decoration-line: overline`, `text-decoration-style: wavy`, multiple `text-shadow` layers, `text-underline-offset`, `text-decoration-thickness`, `hyphens`, `word-break`, `text-indent`, `font-variation-settings`, `font-feature-settings`, `font-kerning`, `word-spacing`, `tab-size`, `overflow-wrap`, `object-position`, `object-fit: scale-down` |
| Scroll timelines & snapping | `scroll-timeline-*`, `view-timeline-*`, `animation-range-*`, `timeline-scope`, `view-transition-name`, `scroll-snap-*`, `scroll-padding-*`, `scroll-margin-*`, `overscroll-behavior-*`, `cursor`, `appearance` |

## Troubleshooting

- **`global.__nucRn is not installed`:** Confirm New Architecture (`RCT_NEW_ARCH_ENABLED=1` / `newArchEnabled=true`) is enabled and native dependencies were rebuilt (sync native dependencies on iOS, clean Gradle build on Android). Expo Go does not include custom native modules; use an Expo Development Build.
- **`… is foreign CSS (dependency stylesheet or CSS module)`:** A dependency under `node_modules/` or a CSS module (`*.module.css`) imports CSS that only a browser can use; the native bundle gets an empty module in its place.
- **`SyntaxError: Cannot use import statement outside a module` in Jest, or `B1 runtime bootstrap skipped` in tests:** Use `@nucss/rn-lite/jest` (see [Tests (Jest)](RN-WEB-AND-TESTS.md#tests-jest)).
- **Android 32-bit ABIs:** `@nucss/rn-lite` ships 64-bit prebuilt archives (`arm64-v8a` and `x86_64`). In an Expo prebuild the config plugin sets `reactNativeArchitectures` to them. In a bare app, set `reactNativeArchitectures=arm64-v8a,x86_64` in `android/gradle.properties`: the library's `build.gradle` builds only the 64-bit ABIs and warns about the others, and fails when none of the listed ABIs is supported.
- **`display: block` is web-only in `@nucss/rn-lite`** (or `inline-block`, `inline-flex`, `inline`, `flow-root`): a native view is always a flex container, so iOS and Android drop the value. A view hidden with `hidden` and shown with `md:block` stays hidden on a native tablet: write `hidden md:flex`. The web keeps `block`.
- **Tailwind version mismatch:** `@nucss/tailwind` supports Tailwind v4 (`^4.3.5`) and resolves Tailwind's CSS from `@tailwindcss/node` automatically. A minor/patch skew with an app-installed `tailwindcss` emits a one-time warning (`npm update @tailwindcss/node @tailwindcss/oxide` aligns them); non-v4 majors fail the build.
- **JSX `className` props ignored:** Verify `metro.config.js` wraps the config with `withNucss(...)`, `jsxRuntime` is not set to `false`, any internal UI package installed under `node_modules/` is matched by `jsxInclude`, and restart Metro with `--reset-cache`.

## Moved sections

- <a id="ios-27-hosts"></a>[iOS 27 hosts](RN-SETUP-OPTIONS.md#ios-27-hosts)
- <a id="updating-lite"></a>[Updating Lite](RN-SETUP-OPTIONS.md#updating-lite)
- <a id="switching-from-lite-to-full"></a>[Switching from Lite to Full](RN-SETUP-OPTIONS.md#switching-from-lite-to-full)
- <a id="withnucss-options"></a>[`withNucss` options](RN-SETUP-OPTIONS.md#withnucss-options)
- <a id="config-plugin-options"></a>[Expo config plugin options](RN-SETUP-OPTIONS.md#expo-config-plugin-options)
- <a id="web-expo-web-vite-and-ssr"></a>[Web, Expo Web, Vite, and SSR](RN-WEB-AND-TESTS.md#web-expo-web-vite-and-ssr)
- <a id="styling-model"></a>[Stylesheet loading and priority](RN-STYLING.md#stylesheet-loading-and-priority)
- <a id="inheritance-selectors-and-interactive-states"></a>[Inheritance and selectors](RN-STYLING.md#inheritance-and-selectors)
- <a id="targets-and-composite-props"></a>[Targets and composite props](RN-TARGETS.md#built-in-and-custom-targets-registercsstarget)
- <a id="built-in-and-custom-targets-registercsstarget"></a>[Built-in and custom targets](RN-TARGETS.md#built-in-and-custom-targets-registercsstarget)
- <a id="composite-components-and-classname-props"></a>[Composite components and `*ClassName` props](RN-TARGETS.md#composite-components-and-classname-props)
- <a id="js-values-theming-and-platform-color-roles"></a>[Hooks and theming](RN-HOOKS.md)
- <a id="css-motion"></a>[Motion in React Native](RN-MOTION.md)
- <span id="measured-release-metrics">Measured release metrics</span>: see [React Native Fabric internals](internals/RN-ARCHITECTURE.md#measured-release-metrics)
- <a id="tests-jest"></a>[Tests (Jest)](RN-WEB-AND-TESTS.md#tests-jest)
