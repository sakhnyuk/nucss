# Metro and Expo options for React Native

Both React Native profiles share the Metro wrapper, Expo config plugin options, iOS scene host checks, and upgrade flow.

<!-- rn-imports -->

For Full, replace `@nucss/rn-lite` with `@nucss/rn` in the examples below.

<!-- /rn-imports -->

## `withNucss` options

Pass an optional second argument to `withNucss(config, options)` from `@nucss/rn-lite/metro`. Full compiles every stylesheet with `TargetProfile::RnFull` (mode `4`); Lite compiles with `TargetProfile::RnLite`.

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

The compiler warns about CSS that iOS and Android cannot apply. A Metro process prints each warning once, whichever platform or recompile finds it: by default one summary per compile, with a line per message, its count and where the first ones are.

For Tailwind stylesheets, Metro uses source maps to point to your CSS, including imported rules and `@utility` definitions. For generated utilities it names the class and up to three files where Tailwind found it. Metro lists app code first and favors matches in `className`, `cn()` and `cva()` over plain words. A location marked `generated Tailwind CSS` refers to the preprocessor output when Metro cannot verify the original location.

The summary groups `file:` utilities on one line because React Native has no file input. Tailwind's scanner also takes plain words from comments, so `// a fixed amount` generates `.fixed`. The CSS stays as Tailwind makes it. Warnings for utilities found only in comments, tests, mocks or files outside JS/TS appear with `verboseWarnings: true`, marked as such, and remain in the result. To keep a word out of the CSS, use `@source not` for a folder or `@source not inline("…")` for a class. Invalid classes left out of the build still appear in the summary.

Metro scans shared files, `*.native.*` and the target platform’s sources. An iOS scan skips `*.web.*` and `*.android.*`, and an Android scan skips `*.web.*` and `*.ios.*`. Web scans the full source set. Hot CSS keeps separate modules and hashes for iOS and Android.

The native compiler checks CSS syntax even in platform queries that cannot match the target. It omits those rules and selectors that can never match, including the web-only Preflight in `@nucss/tailwind/react-native-web.css`. If you import Preflight for native too, Metro groups its warnings on one line. Your `@layer base` rules and local reset files still get individual diagnostics. Use `verboseWarnings: true` for every warning with its source or `silentWarnings: true` to suppress printing. Both modes retain the full `warnings` array and report build errors.

When Metro reports an unknown element, check the spelling and case of the type selector. It matches a React Native host type (`View`, `Text`, `ScrollView`, `Image` or `TextInput`). For a custom component, pass a class to its host view.

## Expo config plugin options

Plugin options configure prebuild validation and setup diagnostics. The plugin does not rewrite `metro.config.js` or require Babel configuration. It sets one value: `reactNativeArchitectures` in `android/gradle.properties`, to the ABIs NuCSS ships native code for (`arm64-v8a` and `x86_64`), with a warning naming those it leaves out. Expo's template lists the 32-bit ABIs too, and an APK with them installs on a 32-bit device and fails there when it loads the library.

| Option | Type | Default | Purpose |
|---|---|---|---|
| `tailwind` | `boolean` | `undefined` | When `true`, validates during prebuild that `@nucss/tailwind` is installed in the project |
| `cssInput` | `string` | `undefined` | Optional entry path suggested in prebuild Metro setup hints |
| `iosDeploymentTarget` | `string` | `'16.0'` (Full) / `'15.1'` (Lite) | Minimum iOS deployment target checked against `ios.deploymentTarget` and `expo-build-properties` |
| `androidMinSdkVersion` | `number` | `24` | Minimum Android SDK checked against `android.minSdkVersion` and `expo-build-properties` |
| `silent` | `boolean` | `false` | Suppresses non-fatal configuration warnings |

The plugin throws if `newArchEnabled: false` is set at the top level, under `ios`, or under `android`.

## iOS dependency managers

Choose one manager for the iOS app. In a CocoaPods app, match the deployment target in the Podfile
and Xcode, then run `(cd ios && pod install)`. Keep any higher minimum required by the host.

Both profiles ship SwiftPM manifests starting with 0.6.0.
In a React Native 0.89.1 app already using SwiftPM, check for `Package.swift` in the installed profile
under `node_modules/@nucss`. Run `npx react-native spm sync` from the app root. The RN CLI generates the
React and codegen packages used by the local `NucssRn` or `NucssRnLite` product. Adding the package
directly in Xcode skips that setup. If the installed version lacks the manifest, use a CocoaPods build.

For Expo SDK 59 with RN 0.89.1, check `expo.ios.useCocoaPods` before prebuild. New projects can set it
to `false` for SwiftPM. An existing project that omits the field keeps CocoaPods, as does an explicit
`true`. The NuCSS plugin preserves this choice. Regenerate native dependencies through Expo and
rebuild the app. Expo Go lacks the native module.

## iOS 27 hosts

For both profiles, check the [UIKit scene lifecycle](https://developer.apple.com/documentation/uikit/transitioning-to-the-uikit-scene-based-life-cycle) when building with the iOS 27 SDK for iOS 27. This is a requirement on the host app, independent of the deployment target. The bare 0.86.3 and 0.87.0 templates lack scene setup. The 0.88.2 and 0.89.1 templates include it. Keep an existing scene setup if your app already has one.

For a single-window app, check the built Info.plist for `UIApplicationSceneManifest` and a window scene configuration for `UIWindowSceneSessionRoleApplication` with a delegate such as `$(PRODUCT_MODULE_NAME).SceneDelegate`. In `scene(_:willConnectTo:options:)`, create `UIWindow(windowScene:)` and retain the window, React Native delegate and factory. Start the root module once in that window using the factory API for your RN version. Remove the old start from `application(_:didFinishLaunchingWithOptions:)`. Route deep links and other launch events through your app's scene handlers. Installing the package does not migrate the host.

<!-- literal-imports -->

## Updating and switching profiles

### Updating Lite

Lite 0.2.0 declared a wider React Native range than its native APIs allow. On older Android builds, Kotlin can fail to resolve `ExtraWindowEventListener`. Both platforms require Fabric with `>=0.86.3 <0.90.0`. Update the host first, including its matching React version, native template changes and [iOS scene setup](#ios-27-hosts). For Expo, choose an SDK with a compatible React Native version.

1. Remove any direct dependency or override for `@nucss/rn-shared`. Update the profile in the app root. For plain CSS run `npm install --save-exact @nucss/rn-lite@0.6.0`. If you use Tailwind, update both nucss packages together instead.

   ```sh
   npm install --save-exact @nucss/rn-lite@0.6.0 @nucss/tailwind@0.6.0 tailwindcss@4
   ```

2. Check `npm ls @nucss/rn-lite @nucss/rn-shared` for matching versions. Keep the lockfile changes and check your Metro and TypeScript setup.
3. For bare apps check Android ABIs, [sync iOS dependencies](#ios-dependency-managers) and rebuild both native apps. For Expo regenerate the native projects with the config plugin and rebuild. Restart Metro. Check a cold start, an edit to an imported stylesheet and removal of a class on each platform.

### Switching from Lite to Full

Remove Lite with `npm uninstall @nucss/rn-lite` before [installing Full](RN-FULL.md#setup). Keep Tailwind at the same version as Full. Replace the package name in JS imports, Metro, JSX and CSS types, the Expo plugin and Jest mappings. Raise the iOS target to at least `16.0`. Repeat the native setup and rebuild.

Full substitutes React Native's JSX `View` even without a class. Review [inline gaps](RN-FULL.md#inline-gaps-in-full) and [scrollable children](RN-FULL.md#sizing-a-scrollview) when switching. An app can link only one of Lite, Full and `@nucss/nitro-ui`.

<!-- /literal-imports -->
