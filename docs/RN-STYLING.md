# Styling React Native components

Full and Lite use the same JSX, stylesheet loading, selector, font, and target APIs. Import a stylesheet from your app and put a class on the React Native component you want to style.

<!-- rn-imports -->

For Full, replace `@nucss/rn-lite` with `@nucss/rn` in the examples below.

<!-- /rn-imports -->

```tsx
import { Pressable, Text } from 'react-native'
import './button.css'

export function Save({ onSave }: { onSave: () => void }) {
  return (
    <Pressable className="save" onPress={onSave}>
      <Text>Save</Text>
    </Pressable>
  )
}
```

## Stylesheet loading and priority

- **Global and per-component `.css` imports (one compiled stylesheet):** Import a global stylesheet (`import './global.css'`) and/or co-located component stylesheets (`import './Button.css'`) from any app module. `@nucss/rn-lite/metro` compiles all reachable non-foreign app `.css` files together into one `StyleSheet` in deterministic post-order DFS order (static imports in execution order, dynamic `import()` modules last), so the cascade, `@layer` order, and custom properties work consistently across files. Only files using Tailwind directives or `@import` go through Tailwind; plain component CSS compiles directly without scanning.
- **Hot CSS reload:** Saving any `.css` file or scanned Tailwind source (in `projectRoot` or `watchFolders`) recompiles the unified stylesheet and updates the running app via a single-module HMR patch without losing React state. Stylesheets newly added through HMR or loaded via a lazy `import()` chunk are appended at the end of the stylesheet; full reloads (`r`) recompute main-graph DFS order while keeping previously loaded lazy chunks' CSS in the dev stylesheet. Deleting a `.css` file (together with its import) drops its rules on the next rebuild, while removing only a static `import './Comp.css'` statement when the file stays on disk takes effect on the next full reload (`r`), and removing a lazy `import()` while its module stays on disk clears on Metro restart.
- **Foreign CSS:** On iOS and Android, dependency stylesheets (`node_modules/**/*.css`, such as CSS modules of Expo's `'use dom'` components) and CSS modules (`*.module.css`) style nothing: they are bundled as the empty module Expo gives them on native, with a warning once per file. On web they go to the browser unchanged.
- **Zero-Babel JSX vs `jsxImportSource` vs `withCss()`:** `withNucss()` redirects `react/jsx-runtime` and `react/jsx-dev-runtime` automatically in Metro (`jsxRuntime: 'auto'`), enabling CSS props on every app JSX element with stock Babel and zero overhead on third-party packages inside `node_modules/`. Non-Metro bundlers or classic JSX setups can configure `jsxImportSource: '@nucss/rn-lite'`, and projects that prefer opt-in per component can pass `jsxRuntime: false` and wrap individual components with `withCss(Component)`.
- **Inline style priority:** Explicit inline `style` properties and direct JSX props (`color`, `tintColor`, `placeholderTextColor`, `resizeMode`, `trackColor`, `thumbColor`) override normal stylesheet rules, while CSS `!important` declarations override inline styles. This holds for elements created by code that the JSX runtime does not compile, such as a library built with React's own JSX runtime: the runtime reads their inline style from the props React hands Fabric, so a rule that reaches every element (such as a reset setting `border-width`, `margin` and `padding` to `0`) does not replace a library's inline `borderWidth` or `padding`. [The CSS cascade](CASCADE.md#inline-props) explains priority.

## Inheritance and selectors

```css
.save {
  color: white;
  font-weight: 700;
  padding: 12px;
  background-color: #136546;
}
```

The label inherits the button's color. Padding belongs to the button. A component you write can render a whole subtree of views — forward `className` to the view you want a rule to match. A child's own text color overrides an inherited color.

Both profiles evaluate standard CSS inheritance (`color`, `font-*`, `line-height`, `letter-spacing`, `text-align`, `text-transform`, `visibility`, `pointer-events`, `direction`, and all `--*` custom properties) down the Fabric tree, including across `<Text>` spans and `<ActivityIndicator>` / SVG components.

Supported structural selectors: `:root`, `:dir(ltr|rtl)`, `:is()`, `:where()`, `:not()`, `:has()`, `:first-child`, `:last-child`, `:nth-child()`, attribute selectors (`[data-*]`, `[aria-*]`, `[role]`), and combinators (` `, `>`, `+`, `~`).

## Interactive states

```css
.save:active { opacity: 0.7; }
.save:disabled { opacity: 0.4; }
.field:focus-within { border-color: #136546; }
```

- `:active` — native press tracking on touchable/pressable views
- `:focus` and `:focus-within` — `TextInput` focus tracking propagated up ancestors
- `:disabled` and `:enabled` — `disabled`, `aria-disabled`, `accessibilityState.disabled`
- `:checked` — `Switch` `value`, `aria-checked`, `accessibilityState.checked` (works in CSS and via Tailwind `checked:` / `not-checked:` / `peer-checked:` / `group-checked:` / `has-checked:`). On the web, browsers match `:checked` only on native `<input>` / `<option>` elements, so for cross-platform `aria-checked` styling use `[aria-checked="true"]` or Tailwind `aria-checked:`
- `:invalid` — `aria-invalid="true" | "grammar" | "spelling"` (works in CSS and via Tailwind `invalid:` / `not-invalid:` / `peer-invalid:` / `group-invalid:` / `has-invalid:`). On the web, browsers match `:invalid` only on native form controls, so for cross-platform `aria-invalid` styling use `[aria-invalid="true"]` or Tailwind `aria-invalid:`
- `:hover` — pointer hover on supported platforms / external pointer devices

## Composite components

Use `contentContainerClassName` for the inside of a `ScrollView` and `imageClassName` for the image inside an `ImageBackground`. A third-party wrapper must forward the relevant props. See [Targets and composite props](RN-TARGETS.md) for the full list of composite props, `Modal` alignment, and `registerCssTarget`.

## Fonts and images

Full and Lite can load static TTF and OTF files from your app's CSS. Resolve each URL relative to the stylesheet that declares the face, including a stylesheet loaded through `@import`.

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

Import the stylesheet at startup, before rendering `<Text className="title">`. Metro includes the font data in the app bundle. Each file adds to the bundle size and the work done at startup. Use static regular and bold faces (400 and 700), upright or italic. The compiler warns about unsupported sources such as WOFF2 and keeps a supported fallback in the same `src` list.

If the app already links a font through native resources or the `expo-font` config plugin, use its registered name in `font-family` directly. Declaring the same file in CSS also puts it in the JS bundle. If you use Expo's `useFonts`, wait for the fonts before rendering the text that needs them. Your app controls the splash screen. Use one loader for each font.

On iOS, choose files from the same native family for all weights and styles of a CSS family. If another font already has the same PostScript name, the app keeps the registered font. Restart the app after changing a file in place under the same PostScript name during development.

For photos and bitmap assets, use React Native's `<Image>` component. Metro does not package image URLs from CSS; Full also supports CSS gradients for backgrounds.

<!-- literal-imports -->

## Shared Fabric limits

Both React Native profiles use stock React Native `<Text>` and answer `resolution` queries from the device pixel ratio (`dppx`, `x`, `dpi`, `dpcm`). For example, `@import "./hi.css" supports(display: grid) (min-resolution: 2dppx);` applies on Full at 2× and above, while Lite skips it because Yoga lacks Grid.

- **Text rendering:** `<Text>` uses stock React Native Fabric `ParagraphProps` (color, font family/size/weight/style, line height, letter spacing, decoration, single `text-shadow`, `line-clamp`, `text-overflow`); advanced typography properties that require a custom text host (`text-decoration-style: wavy`, multiple `text-shadow` layers, `font-variation-settings`, `hyphens`) are dropped with a warning.
- **Selection and shadows:** `user-select: all` cannot guarantee atomic selection. Use one `text-shadow`; if a later declaration lists multiple shadows, the earlier supported shadow still applies. Some unsupported values can be detected only after `var()` substitution on an element, so build warnings cannot cover every dynamic value.
- **CSS images:** Metro does not package image URLs from CSS. Use React Native `<Image>` or (in Full) CSS gradients.
- **Keyword size interpolation:** `interpolate-size: allow-keywords` (animating `height: 0` to `height: auto`) is unsupported in both Fabric profiles and is dropped with a warning.
- **Native driver opacity on Android 16:** With React Native 0.88.2, a stock `Animated.View` can retain its last opacity when switching from `Animated.timing` with `useNativeDriver: true` to a number, even without NuCSS. Use one source for opacity on that element; a CSS `!important` rule cannot prevent a later native driver write.
- **Sharp text shadows on Android 16:** With React Native 0.88.2, `text-shadow: 4px 5px 0 blue` produces no visible shadow (matching plain React Native's `textShadowRadius: 0`). For a soft edge, use a non-zero radius such as `text-shadow: 4px 5px 3px blue`. For a sharp offset, draw a second copy of the text behind the first and hide it from accessibility.
- **One runtime per app:** `@nucss/rn`, `@nucss/rn-lite`, and `@nucss/nitro-ui` are mutually exclusive in a single native application.

<!-- /literal-imports -->
