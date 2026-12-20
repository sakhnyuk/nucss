# React Native Fabric (`@nucss/rn-lite`)

`@nucss/rn-lite` brings real CSS and Tailwind CSS 4 to stock React Native Fabric (`>=0.86.3 <0.89.0`) with no Rust toolchain required and no dependency on NitroUI or `@nucss/nitro-ui`.

[Install and configure](#setup) · [Compatibility](#compatibility) · [Updating Lite or switching to Full](#updating-lite)

## Architecture

```text
  *.css (+ @import / @nucss/tailwind)
        │
        ▼  build time (Metro DFS serializer + nuc_css.wasm, TargetProfile::RnLite)
  single binary StyleSheet module (base64 + Hot CSS reload)
        │
        ▼  runtime (Hermes / JSI, global.__nucRn)
  zero-Babel JSX runtime / withCss() ──► B1 Fabric UIManager hook ──► C++20 CommitHook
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

1. **Build time:** `@nucss/rn-lite/metro` transforms every non-foreign app `.css` file into an import of one shared sheet module. During serialization, `serializer.customSerializer` collects all reachable app `.css` files in deterministic post-order DFS order (static imports first, dynamic `import()` last), runs `@nucss/tailwind/metro` only on files that use Tailwind features, and compiles all stylesheets together in one `nuc_css.wasm` (`TargetProfile::RnLite`) pass.
2. **Runtime metadata:** `withNucss()` redirects `react/jsx-runtime` and `react/jsx-dev-runtime` to `@nucss/rn-lite` automatically for app files (or projects can configure `jsxImportSource: '@nucss/rn-lite'` / `withCss()`). The runtime normalizes `className`, `data-*`, `aria-*`, `dir`, `role`, `disabled`, `inert`, inline `--*` custom properties, composite `*ClassName` props (`contentContainerClassName`, `columnWrapperClassName`, `imageClassName`, `ListHeaderComponentClassName`, `ListFooterComponentClassName`), and explicit inline style keys without mutating `nativeID`.
3. **Fabric commit hook:** A C++20 `UIManagerCommitHook` walks only dirty subtrees, evaluates the cascade in Rust (`libnucss_rn.a`), and clones updated Fabric props directly onto `ShadowNode` instances. Unchanged commits take an early skip path.

## Compatibility

| Dimension | Support |
|---|---|
| React Native | Fabric (New Architecture), `>=0.86.3 <0.89.0` on iOS and Android |
| iOS | `15.1+`; prebuilt `NucssRnLite.xcframework` (`ios-arm64` + universal `ios-arm64_x86_64-simulator`) |
| Android | API 24+, C++20 and the app's NDK. Prebuilt archives cover only `arm64-v8a` and `x86_64`. |
| Expo | Native development or release build. Expo Go lacks the native module. |
| Web & SSR | Pass-through via package conditional exports (`browser` / `default`) |
| Metro | Node.js 22.18.0 or newer. Respect any higher requirement from your app's toolchain. |

The [release matrix](../scripts/ci/rn-install/README.md) targets 0.86.3, 0.87.0 and 0.88.2.
CI builds both profiles on the minimum and runs [runtime smoke tests](internals/BENCH.md#react-native-runtime-smoke)
on 0.88.2. Individual patches between these versions may differ.

## iOS 27 hosts

For both profiles, check the [UIKit scene lifecycle](https://developer.apple.com/documentation/uikit/transitioning-to-the-uikit-scene-based-life-cycle)
when building with the iOS 27 SDK for iOS 27. This is a requirement on the host app, independent of the
deployment target. The bare 0.86.3 and 0.87.0 templates lack scene setup. The 0.88.2 template includes it.
Keep an existing scene setup if your app already has one.

For a single-window app, check the built Info.plist for `UIApplicationSceneManifest` and a window scene
configuration for `UIWindowSceneSessionRoleApplication` with a delegate such as `$(PRODUCT_MODULE_NAME).SceneDelegate`.
In `scene(_:willConnectTo:options:)`, create `UIWindow(windowScene:)` and retain the window, React Native
delegate and factory. Start the root module once in that window using the factory API for your RN version.
Remove the old start from `application(_:didFinishLaunchingWithOptions:)`. Route deep links and other launch
events through your app's scene handlers. Installing the package does not migrate the host.

## Updating Lite

Lite 0.2.0 declared a wider React Native range than its native APIs allow. On older Android builds,
Kotlin can fail to resolve `ExtraWindowEventListener`. Both platforms now require Fabric with
`>=0.86.3 <0.89.0`. Update the host first, including its matching React version, native template changes
and [iOS scene setup](#ios-27-hosts). For Expo, choose an SDK with a compatible React Native version.

1. Remove any direct dependency or override for `@nucss/rn-shared`. Update the profile in the app root. For plain CSS run `npm install --save-exact @nucss/rn-lite@0.4.0`.
   If you use Tailwind, update both nucss packages together instead.

   ```sh
   npm install --save-exact @nucss/rn-lite@0.4.0 @nucss/tailwind@0.4.0 tailwindcss@4
   ```

2. Check `npm ls @nucss/rn-lite @nucss/rn-shared`
   for matching versions. Keep the lockfile changes and check [Metro and TypeScript](#setup).
3. For bare apps check Android ABIs, run `(cd ios && pod install)` and rebuild both native apps.
   For Expo regenerate the native projects with the config plugin and rebuild. Restart Metro.
   Check a cold start, an edit to an imported stylesheet and removal of a class on each platform.

### Switching from Lite to Full

Remove Lite with `npm uninstall @nucss/rn-lite` before [installing Full](RN-FULL.md#setup).
Keep Tailwind at the same version as Full. Replace the package name in JS imports, Metro, JSX and CSS types,
the Expo plugin and Jest mappings. Raise the iOS target to at least 16.0. Repeat the native setup and rebuild.
Full substitutes React Native's JSX `View` even without a class. Review [inline gaps](RN-FULL.md#inline-gaps-in-full) and
[scrollable children](RN-FULL.md#sizing-a-scrollview) when switching. An app can link only one of Lite, Full and `@nucss/nitro-ui`.

## Setup

Install one native runtime in your app. npm brings in `@nucss/rn-shared` at the same version,
including Metro's build-time compiler (`metro/nuc_css.wasm`). No direct Shared dependency, overrides,
NitroUI packages or Rust toolchain are needed.

```sh
npm install --save-exact @nucss/rn-lite@0.4.0
```

For [Tailwind CSS 4](RN-TAILWIND.md), also run
`npm install --save-exact @nucss/tailwind@0.4.0 tailwindcss@4`. The profile and the Tailwind plugin
must have the same nucss version. With Expo, skip the manual native project edits and use the
[config plugin](#expo-development-builds).

### Bare React Native

- **Android** — In `android/gradle.properties` set `reactNativeArchitectures=arm64-v8a,x86_64`.
  Remove any 32-bit ABI overrides from your build commands.
- **iOS** — Use at least 15.1 for `platform :ios` in the Podfile and `IPHONEOS_DEPLOYMENT_TARGET`
  in Xcode. Keep any higher minimum required by the app or React Native. Check the
  [scene lifecycle](#ios-27-hosts) and run `(cd ios && pod install)` from the app root.

Keep the stock Babel preset. Wrap `metro.config.js` to compile imported styles and redirect JSX
in application files.

```js
const { getDefaultConfig } = require('@react-native/metro-config')
const { withNucss } = require('@nucss/rn-lite/metro')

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

For example, use Expo SDK 58 with React Native 0.88.2. Add `"@nucss/rn-lite"` to `expo.plugins` in
`app.json`. For Tailwind use `["@nucss/rn-lite", { "tailwind": true }]` instead. To follow the system
theme, install `expo-system-ui` with `npx expo install expo-system-ui` and set
`expo.userInterfaceStyle` to `"automatic"`.

Use the [same TypeScript settings and stylesheet](#typescript-and-a-first-stylesheet) and wrap Expo's
Metro config yourself. The plugin filters Android ABIs during prebuild and leaves Metro and Babel alone.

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

Then run `npx expo prebuild` followed by `npx expo run:ios` or `npx expo run:android`.

#### `withNucss` options

| Option | Default | Purpose |
|---|---|---|
| `input` | — (optional) | Optional base stylesheet path relative to `projectRoot`. When imported in JS it stays at its DFS position; when omitted, all reachable app `.css` files are discovered automatically from Metro's module graph |
| `jsxRuntime` | `'auto'` | Redirects `react/jsx-runtime` and `react/jsx-dev-runtime` to `@nucss/rn-lite` for app files (`false` opts out, e.g. for `withCss()`-only apps) |
| `jsxInclude` | — | Optional `(filePath: string) => boolean` predicate to include specific packages inside `node_modules/` in automatic JSX runtime redirection (symlinked workspace packages outside `node_modules/` are included automatically; for a `node_modules` package's CSS, `@import "@acme/ui/styles.css";` from an app stylesheet) |
| `tailwind` | `'auto'` | Tailwind CSS 4 through `@nucss/tailwind` (`'auto'`: when installed); runs only on `.css` files that use Tailwind features |
| `checkTailwindVersions` | `true` | Verifies Tailwind CSS v4 major version and logs a one-time warning on minor/patch skew |
| `silentWarnings` | `false` | Prints no compiler warnings |
| `verboseWarnings` | `false` | Prints each compiler warning with its source, instead of one summary |
| `watch` | `true` (`false` in production and on CI) | Recompiles the stylesheet on save (and on newly HMR-imported `.css` files) for Hot CSS reload |
| `warn` | `console.warn` | Where warnings go |

The compiler warns about CSS that iOS and Android cannot apply (see [Supported and dropped
CSS](#supported-and-dropped-css-targetprofilernlite)). A Metro process prints each warning once, whichever platform
or recompile finds it: by default one summary per compile, with a line per message, its count and where the first
ones are.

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

#### Config plugin options

Plugin options configure prebuild validation and setup diagnostics. The plugin does not rewrite `metro.config.js` or require Babel configuration. It sets one value: `reactNativeArchitectures` in `android/gradle.properties`, to the ABIs `@nucss/rn-lite` ships native code for (`arm64-v8a` and `x86_64`), with a warning naming those it leaves out. Expo's template lists the 32-bit ABIs too, and an APK with them installs on a 32-bit device and fails there when it loads the library.

| Option | Type | Default | Purpose |
|---|---|---|---|
| `tailwind` | `boolean` | `undefined` | When `true`, validates during prebuild that `@nucss/tailwind` is installed in the project |
| `cssInput` | `string` | `undefined` | Optional entry path suggested in prebuild Metro setup hints |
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

- **Metro & Expo Web (`platform === 'web'`):** On `platform === 'web'`, `serializer.customSerializer` delegates untouched to the upstream serializer, `resolver.resolveRequest` routes `react/jsx-runtime` and `react/jsx-dev-runtime` to `@nucss/rn-lite/web/jsx-runtime`, and `.css` files run per-file Tailwind CSS 4 preprocessing + `@media (platform: ...)` evaluation before passing standard CSS directly into Expo's lightningcss / HMR Web CSS pipeline without dropping web-only properties. On native (`ios` / `android`), app `.css` files forward to one shared sheet module whose payload is compiled in DFS order by `customSerializer`.
- **JSX runtime (`react-native-web` compatibility):** Intrinsic DOM elements (`div`, `span`, etc.), `Fragment`, `<CSSScope>`, and ordinary user React/DOM components pass through untouched (`className` stays a string, `style` stays a plain object, `data-*` stays `data-*`). Real `react-native-web` host components (`View`, `Text`, `Pressable`, `ScrollView`, `TextInput`, `Image`, `ImageBackground`, `FlatList`, `SectionList`, `Switch`, `ActivityIndicator`, `Touchable*`, `SafeAreaView`, `Modal`, `KeyboardAvoidingView`, `RefreshControl`, and `Animated.*`) have `className` and composite `*ClassName` props (`contentContainerClassName`, `columnWrapperClassName`, `imageClassName`, `ListHeaderComponentClassName`, `ListFooterComponentClassName`) adapted into namespaced `{ $$css: true, '$$nuc:...': ... }` style entries prepended before inline `style`, and `data-*` props mapped to camelCase `dataSet` entries. For third-party `react-native-web` wrappers that forward `style` and `dataSet` rather than raw `className` (such as `react-native-reanimated`'s `Animated.View`, `expo-image`, or `react-native-safe-area-context`'s `SafeAreaView`), register them in a Web-only file (`targets.web.ts`) via `import { registerCssTarget } from '@nucss/rn-lite/web'` and `registerCssTarget([Animated.View, Image, SafeAreaView])`.
- **`<CSSScope>` on Web:** Renders a DOM `<div>` with default `display: 'flex'` and `flexDirection: 'column'` (overridable via `style`) to preserve React Native flex chains without depending on `react-native`. Safe React Native props (`testID` → `data-testid`, `nativeID` → `id`, `accessibilityLabel` → `aria-label`, `accessibilityRole` → `role`, `accessibilityState`, CSS-valid `pointerEvents` values `'auto' | 'none'`, `paddingHorizontal`/`paddingVertical`/`marginHorizontal`/`marginVertical`) are mapped cleanly; React Native-only props (`onLayout`, `collapsable`, `accessibilityValue`, `accessibilityActions`, responder handlers, etc.), RN-only `pointerEvents` values (`'box-none'` / `'box-only'`), RN-only shadow/elevation style keys, and array `transform` values are stripped so React emits no DOM warnings.
- **Tailwind utilities on Web:** `react-native-web`'s own resets of `View` and `Text` are unlayered CSS, which beats Tailwind's `@layer utilities` in a browser. An app that runs on the web imports `@import "@nucss/tailwind/react-native-web.css";`: theme and preflight layered, utilities unlayered ([`@nucss/tailwind` README](../packages/tailwind/README.md#on-the-web-with-react-native-web)).
- **Root, theming, values, and color normalization:** `documentElement`, `setColorScheme`, `getColorSchemePreference`, `getCSSVariable`, `useCSSVariable`, `subscribeCSSValues`, and `useColorScheme` operate over standard browser APIs with SSR-safe fallbacks (`undefined` for variables, `'light'` for `useColorScheme`). `getCSSVariable` normalizes hex, `rgb()`/`rgba()`, `hsl()`/`hsla()`, `hwb()`, `oklch()`, `oklab()`, `light-dark()`, `color-mix()`, and named CSS colors to `#rrggbbaa`.

## Styling model

- **Global and per-component `.css` imports (one compiled stylesheet):** Import a global stylesheet (`import './global.css'`) and/or co-located component stylesheets (`import './Button.css'`) from any app module. `@nucss/rn-lite/metro` compiles all reachable non-foreign app `.css` files together into one `StyleSheet` in deterministic post-order DFS order (static imports in execution order, dynamic `import()` modules last — matching [CSS-LOADING.md](CSS-LOADING.md)), so the cascade, `@layer` order, and custom properties work consistently across files. Only files using Tailwind directives or `@import` go through Tailwind; plain component CSS compiles directly without scanning.
- **Hot CSS reload:** Saving any `.css` file or scanned Tailwind source (in `projectRoot` or `watchFolders`) recompiles the unified stylesheet and updates the running app via a single-module HMR patch without losing React state. Stylesheets newly added through HMR or loaded via a lazy `import()` chunk are appended at the end of the stylesheet; full reloads (`r`) recompute main-graph DFS order while keeping previously loaded lazy chunks' CSS in the dev stylesheet. Deleting a `.css` file (together with its import) drops its rules on the next rebuild, while removing only a static `import './Comp.css'` statement when the file stays on disk takes effect on the next full reload (`r`), and removing a lazy `import()` while its module stays on disk clears on Metro restart.
- **Foreign CSS:** On iOS and Android, dependency stylesheets (`node_modules/**/*.css`, such as CSS modules of Expo's `'use dom'` components) and CSS modules (`*.module.css`) style nothing: they are bundled as the empty module Expo gives them on native, with a warning once per file. On web they go to the browser unchanged.
- **Zero-Babel JSX vs `jsxImportSource` vs `withCss()`:** `withNucss()` redirects `react/jsx-runtime` and `react/jsx-dev-runtime` automatically in Metro (`jsxRuntime: 'auto'`), enabling CSS props on every app JSX element with stock Babel and zero overhead on third-party packages inside `node_modules/`. Non-Metro bundlers or classic JSX setups can configure `jsxImportSource: '@nucss/rn-lite'`, and projects that prefer opt-in per component can pass `jsxRuntime: false` and wrap individual components with `withCss(Component)`.
- **Inline style priority:** Explicit inline `style` properties and direct JSX props (`color`, `tintColor`, `placeholderTextColor`, `resizeMode`, `trackColor`, `thumbColor`) override normal stylesheet rules, while CSS `!important` declarations override inline styles. This holds for elements created by code that the JSX runtime does not compile, such as a library built with React's own JSX runtime: the runtime reads their inline style from the props React hands Fabric, so a rule that reaches every element (Tailwind's preflight sets `border-width`, `margin` and `padding` to `0`) does not replace a library's inline `borderWidth` or `padding`.
- **Tailwind CSS 4 and safe-area utilities:** Write `@import "@nucss/tailwind";` inside an entry `.css` file, or `@import "@nucss/tailwind/react-native-web.css";` when the app also runs on the web. `@nucss/rn-lite/metro` automatically detects `@nucss/tailwind`, runs Tailwind's oxide scanner over the project, and enables the `ios:`, `android:`, `native:` (iOS or Android) and `web:` variants alongside standard Tailwind CSS 4 utilities and safe-area utilities (`p/m/inset-*-safe` including RTL-aware `ps`/`pe`/`ms`/`me`/`start`/`end`, `*-safe-offset-*`, and `*-safe-or-*` over `env(safe-area-inset-*)`). Metro omits rules whose `@media (platform: …)` condition cannot match the target. The native engine evaluates the remaining conditions. On web, Metro resolves the queries before the CSS reaches the browser, so `web:` needs no class on the page. See [Tailwind for React Native](RN-TAILWIND.md) for details.

On Android 16 with RN 0.88.2, an `Animated.View` can retain the last native-driven opacity after
`Animated.timing` with `useNativeDriver: true` gives way to a number. This also occurs in stock RN.
Use a single source for opacity on that view. CSS `!important` controls the cascade and cannot
prevent a later write by the native driver.

## Inheritance, selectors, and interactive states

`@nucss/rn-lite` evaluates standard CSS inheritance (`color`, `font-*`, `line-height`, `letter-spacing`, `text-align`, `text-transform`, `visibility`, `pointer-events`, `direction`, and all `--*` custom properties) down the Fabric tree, including across `<Text>` spans and `<ActivityIndicator>` / SVG components.

Supported interactive and structural selectors:

- `:active` (native press tracking on touchable/pressable views)
- `:focus` and `:focus-within` (`TextInput` focus tracking propagated up ancestors)
- `:disabled` and `:enabled` (`disabled`, `aria-disabled`, `accessibilityState.disabled`)
- `:checked` (`Switch` `value`, `aria-checked`, `accessibilityState.checked`; works directly in CSS and via Tailwind `checked:` / `not-checked:` / `peer-checked:` / `group-checked:` / `has-checked:`). On the web, browsers match `:checked` only on native `<input>` / `<option>` elements, so for cross-platform `aria-checked` styling use `[aria-checked="true"]` or Tailwind `aria-checked:`
- `:invalid` (`aria-invalid="true" | "grammar" | "spelling"`; works directly in CSS and via Tailwind `invalid:` / `not-invalid:` / `peer-invalid:` / `group-invalid:` / `has-invalid:`). On the web, browsers match `:invalid` only on native form controls, so for cross-platform `aria-invalid` styling use `[aria-invalid="true"]` or Tailwind `aria-invalid:`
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

### Composite components and `*ClassName` props

On native, the JSX runtime and `withCss()` deliver `className` through `style` when a component forwards
only selected props or splits them between hosts.

| Component | Where the class applies |
|---|---|
| `TouchableOpacity` | The `Animated.View` that handles opacity feedback |
| `TouchableHighlight` | The outer `View` that shows the underlay |
| `Modal` | The inner content `View` |
| `ActivityIndicator` | The outer `View`. The indicator inherits its `color` |
| `ImageBackground` | The outer `View`. Use `imageClassName` for the image |

For example, `<ActivityIndicator className="absolute inset-0 text-white" />` covers its containing block
and centers a white indicator. The class travels with inline CSS variables and respects inline style
priority. Other props such as `data-*` and motion handlers reach a host only if React Native forwards them.

`TouchableWithoutFeedback` and `TouchableNativeFeedback` clone their only child. Put the class on that
child and the press handler and accessibility props on the touchable. React Native controls which
props it supplies to the clone.

```tsx
<TouchableWithoutFeedback onPress={open} accessibilityRole="button" accessibilityLabel="Open">
  <View className="rounded-lg p-3">
    <Text>Open</Text>
  </View>
</TouchableWithoutFeedback>
```

On Android with a `refreshControl`, `ScrollView` keeps its class on the inner scroll view. React Native
moves some inline layout properties to the outer refresh control. To size the outer box using CSS,
style a parent `View`.

Built-in composite `*ClassName` props (native, web, and TypeScript declarations):

- `ImageBackground`: `className` (outer container) and `imageClassName` (inner `<Image>` while preserving `imageStyle` inline priority)
- `ScrollView` and `KeyboardAvoidingView`: `className` and `contentContainerClassName` (preserving `contentContainerStyle` inline priority). `KeyboardAvoidingView` renders its inner container only with `behavior="position"`.
- `FlatList` and `SectionList`: `contentContainerClassName`, `columnWrapperClassName` (`FlatList` when `numColumns > 1`), `ListHeaderComponentClassName`, and `ListFooterComponentClassName` (preserving inline style priority on each inner target)
- `SafeAreaView`, `RefreshControl`, `Switch`, `View`, `Text`, `TextInput`, `Image` and `Pressable` forward `className` to their native host.

On React Native `0.88+`, `VirtualizedListProps` is generated as a `type` alias, so `<FlatList>` and `<SectionList>` expose `ListHeaderComponentClassName` / `ListFooterComponentClassName` across all React Native versions while `<VirtualizedList>` inherits `className` and `contentContainerClassName` through `ScrollViewProps` (with standard `@react-native/typescript-config` where `skipLibCheck: true`).

## JS values, theming, and platform color roles

- **Color scheme switching:** `setColorScheme('light' | 'dark' | 'system')` overrides the active color scheme or returns to the OS setting, `getColorSchemePreference()` reads the stored preference (`ColorSchemePreference`), and `useColorScheme()` reactively returns the effective `'light' | 'dark'` scheme. On native, `setColorScheme` updates the CSS engine, `documentElement`'s `data-color-scheme` attribute, and React Native's `Appearance.setColorScheme(...)` synchronously; on web, it updates `document.documentElement.style.colorScheme`, `data-color-scheme`, and `matchMedia` listeners.
- **`documentElement` and custom themes:** Mutate root classes (`documentElement.classList.add('dark')`), attributes (`documentElement.setAttribute('data-theme', 'ocean')` paired with `:root[data-theme="ocean"]` rules in CSS), writing direction (`documentElement.dir = 'rtl'`), or root custom properties (`documentElement.style.setProperty('--brand', '#0a84ff')`).
- **Reading CSS values in JS:** `getCSSVariable('--brand', target?)` and `useCSSVariable('--brand', target?)` return normalized `#rrggbbaa` strings for colors, numbers in pt/dp for lengths and numbers, computed text for other values, or `undefined` when unset. Wrap subtrees in `<CSSScope>` to scope descendant `useCSSVariable()` calls without passing refs.
- **Third-party JS `style` objects:** `@nucss/rn-lite` evaluates the cascade natively and does not provide `useResolveClassNames` or `cssStyle`. For libraries that expect plain JS style objects or color props (React Navigation `screenOptions`, `BottomSheet`, charts, icons), declare design tokens as CSS custom properties and read them with `useCSSVariable('--token')`. See [third-party JS style objects](RN-HOOKS.md#third-party-js-style-objects).
- **Safe-area insets:** `setSafeAreaInsets(insets)` syncs `env(safe-area-inset-*)` from JS alongside native observers.
- **26 semantic platform color roles:** System roles (`label`, `secondary-label`, `tertiary-label`, `quaternary-label`, `placeholder`, `separator`, `opaque-separator`, `link`, `background`, `secondary-background`, `tertiary-background`, `grouped-background`, `secondary-grouped-background`, `tertiary-grouped-background`, `fill`, `secondary-fill`, `tertiary-fill`, `quaternary-fill`, `accent`, `red`, `orange`, `yellow`, `green`, `mint`, `teal`, `blue` — accessed via `-nuc-color(...)` and Tailwind role utilities) follow iOS dynamic system colors and Android Material / platform roles live across theme switches. See [Hooks and theming](RN-HOOKS.md).

## CSS motion

`@nucss/rn-lite` supports CSS `transition`, `@keyframes`, `@starting-style`, and `-nuc-spring()` driven natively on iOS (`CADisplayLink`) and Android (`Choreographer`), plus standard React event handlers (`onTransitionRun`, `onTransitionStart`, `onTransitionEnd`, `onTransitionCancel`, `onAnimationStart`, `onAnimationEnd`, `onAnimationIteration`, `onAnimationCancel`). See [Motion in React Native](RN-MOTION.md) for syntax and physics details.

## Supported and dropped CSS (`TargetProfile::RnLite`)

Invalid CSS syntax or unknown properties in the app's CSS fail compilation with an error. Unsupported valid CSS produces a warning and the compiler drops the unsupported declaration.
Full adds Grid, container queries and custom paint. The [limits shared by both profiles](RN-FULL.md#current-boundaries)
include URL images, advanced text properties and interpolation to `auto`.
For static TTF and OTF files, see [Local fonts](RN-FULL.md#local-fonts).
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

- **Text shadows.** On Android 16 with React Native 0.88.2, `text-shadow: 4px 5px 0 blue`
  produces no visible shadow. Plain React Native shows the same behavior with
  `textShadowRadius: 0`. For a soft edge, try `text-shadow: 4px 5px 3px blue`. For a sharp
  offset, draw a second copy of the text behind the first and hide it from accessibility.
- **Border direction.** CSS left and right borders stay on their physical sides. In RTL,
  start moves to the right and end to the left. This also applies to hairlines. Inline-only
  borders follow React Native’s RTL settings. Test asymmetric borders separately if you
  enable experimental Fabric modes that accumulate or bypass raw props.
- **Changing border colors.** On Android 16 with React Native 0.86.3, 0.87.0 and 0.88.2,
  switching a rectangular view from one border color to different colors per side can
  make the borders look thicker than their layout insets. This also happens with inline
  styles in plain React Native. To check for this behavior, compare the updated view
  with a newly mounted view that has the same final styles.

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
- **`… is foreign CSS (dependency stylesheet or CSS module)`:** A dependency under `node_modules/` or a CSS module (`*.module.css`) imports CSS that only a browser can use; the native bundle gets an empty module in its place.
- **`SyntaxError: Cannot use import statement outside a module` in Jest, or `B1 runtime bootstrap skipped` in tests:** Use `@nucss/rn-lite/jest` (see [Tests](#tests-jest)).
- **Android 32-bit ABIs:** `@nucss/rn-lite` ships 64-bit prebuilt archives (`arm64-v8a` and `x86_64`). In an Expo prebuild the config plugin sets `reactNativeArchitectures` to them. In a bare app, set `reactNativeArchitectures=arm64-v8a,x86_64` in `android/gradle.properties`: the library's `build.gradle` builds only the 64-bit ABIs and warns about the others, and fails when none of the listed ABIs is supported.
- **`display: block` is web-only in `@nucss/rn-lite`** (or `inline-block`, `inline-flex`, `inline`, `flow-root`): a native view is always a flex container, so iOS and Android drop the value. A view hidden with `hidden` and shown with `md:block` stays hidden on a native tablet: write `hidden md:flex`. The web keeps `block`.
- **Tailwind version mismatch:** `@nucss/tailwind` supports Tailwind v4 (`^4.3.5`) and resolves Tailwind's CSS from `@tailwindcss/node` automatically. A minor/patch skew with an app-installed `tailwindcss` emits a one-time warning (`npm update @tailwindcss/node @tailwindcss/oxide` aligns them); non-v4 majors fail the build.
- **JSX `className` props ignored:** Verify `metro.config.js` wraps the config with `withNucss(...)`, `jsxRuntime` is not set to `false`, any internal UI package installed under `node_modules/` is matched by `jsxInclude`, and restart Metro with `--reset-cache`.
