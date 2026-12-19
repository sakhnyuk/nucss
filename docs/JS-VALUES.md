# Hooks, CSS variables and platform colors

Use CSS directly when the view takes a class. If a navigation header, chart or icon needs a
JavaScript value, read the same token that styles the rest of the screen.

## Hooks and packages

Import the hooks from the package installed in your app.

| App | Import |
|---|---|
| React Native Full | `import { useCSSVariable, useColorScheme } from '@nucss/rn'` |
| React Native Lite | `import { useCSSVariable, useColorScheme } from '@nucss/rn-lite'` |
| NitroUI | `import { useCSSVariable, useColorScheme } from '@nucss/nitro-ui'` |

For example, give a map marker the same accent as the gate label. Define the token on
`:root` to share it across the app.

```css
:root { --gate-accent: #b5410e; }
.gate:has(.previous) { color: var(--gate-accent); }
@media (prefers-color-scheme: dark) {
  :root { --gate-accent: #ffb36b; }
}
```

```tsx
function useGateMarker() {
  const accent = useCSSVariable('--gate-accent')
  const scheme = useColorScheme()
  return {
    tintColor: typeof accent === 'string' ? accent : undefined,
    icon: scheme === 'dark' ? 'plane-light' : 'plane-dark',
  }
}
```

In light mode the hook reads `#b5410eff`. In dark mode it reads `#ffb36bff`. The last two digits
encode opacity. If the token lives on a single gate, pass its ref to `useCSSVariable` or wrap
the subtree in `CSSScope`. A local variable on a regular view does not become a root variable.

All three packages also export `getCSSVariable` for a one-time read, `CSSScope` for descendant
hooks and `setColorScheme` for an app-wide override. The examples below use NitroUI components.
For Fabric component props and web behavior see [React Native theming](RN-LITE.md#js-values-theming-and-platform-color-roles).

## Inline custom properties from JS

Every nucss component (`View`, `Text` including nested `Text`, `ScrollView`, `Image`, `TextInput`) accepts CSS custom
properties (`--*`) directly in its `style` prop:

```tsx
import { View } from '@nucss/nitro-ui'

<View className="ring" style={{ '--p': progress, '--accent': '#ff8800' }} />
```

- **Values:** strings are parsed by CSS value syntax; finite numbers serialize as CSS numbers (`0.72` → `'0.72'`).
  `null`, `undefined`, `''`, or omitting a previously set key removes the property. `' '` sets an empty token list
  (the CSS space toggle). Non-finite numbers (`NaN`, `Infinity`) and invalid CSS syntax are dropped without changing
  the previous value, with a one-time warning in development.
- **Cascade:** inline custom properties follow CSS cascade order — they beat normal author rules regardless of
  specificity, lose to `!important` declarations, inherit to descendants unless `@property` sets `inherits: false`,
  and work with `var()`, `calc()`, `color-mix()`, `light-dark()`, `@property`, and `@container style(...)`.
- **Transitions:** changing an inline custom property triggers CSS transitions on standard properties whose values
  read it (`opacity`, `background-color`, `width`, `transform`, …). Animating a custom property directly via
  `transition-property: --p` is not supported.
- **Zero NitroUI overhead:** `--*` keys are stripped before reaching NitroUI's style setters. Updating only `--*` keys
  does not call NitroUI's `style` setter or change the node's inline paint mask.

## `useCSSVariable` and `<CSSScope>`

```tsx
import { CSSScope, View, useCSSVariable, getCSSVariable, useColorScheme } from '@nucss/nitro-ui'

const tint = useCSSVariable('--brand')         // '#5b8defff' (nearest <CSSScope>, else :root)
const gap = useCSSVariable('--gap')            // 16 (1rem, in points)
const cardTint = useCSSVariable('--tint', ref) // computed on ref.current (undefined until mounted)
const scheme = useColorScheme()                // 'light' | 'dark'
```

`useCSSVariable(name)` reads a custom property as the engine computed it, using the target node's own `font-size`
(`em`), `color-scheme`, `currentcolor`, and container units (`cqw`/`cqh`):

- **Without a second argument:** reads from the nearest enclosing `<CSSScope>`, or from the document root (`:root`)
  when outside any `<CSSScope>`.
- **With `<CSSScope>`:** `<CSSScope>` is a thin wrapper over `View` (taking all `ViewProps`) that exposes its layout
  node to descendant `useCSSVariable` calls through React Context. Ordinary `View`s do not create or read context.
  When `<CSSScope>` and a descendant mount in the same commit, the first render reads the nearest already-mounted
  ancestor `<CSSScope>` (or `:root`) and updates synchronously if the scope overrides the variable; descendants
  mounted after `<CSSScope>` read the exact scoped value on their first render with zero extra renders.
- **With a `ref` or native view (`useCSSVariable(name, ref)`):** reads directly from that element, ignoring any
  enclosing `<CSSScope>`. Returns `undefined` until the view mounts, then updates before the first frame.
- **Targeted updates:** per-node subscriptions re-render only when the watched variable's computed value on that node
  actually changes.

| The variable holds | JS gets |
|---|---|
| a color in any notation, `light-dark()`, `color-mix()`, `currentcolor`, a role, a system color | `'#rrggbbaa'` in sRGB, which NitroUI's color props take |
| a `<number>` or a `<length>` (`px`, `rem`, `em`, viewport and container units, `calc()`, `min()`, `clamp()`) | a number; a length is in points |
| anything else (`bold`, `"Inter", sans-serif`, `50%`) | the computed value as CSS text |
| nothing (not declared, `initial`, unmounted `ref`, no stylesheet loaded) | `undefined` |

- **Wide colors** (display-p3) are gamut-mapped into sRGB.
- **A role** (`var(--label)`, `Canvas`) is the color the platform resolves in the element's scheme and contrast.
- **`light-dark()`** follows the target node's used color scheme (its own or inherited `color-scheme`, else the
  system preference). Unlike Chrome, a root without `color-scheme` follows the app's appearance.
- **The hook renders again** only when its value changed: after an inline custom property change, a class or attribute
  change, a new stylesheet (a hot update too), a change of the color scheme, the window (size, text size, safe area),
  reduced motion, the contrast setting or the app's tint.
- **`getCSSVariable(name, target?)`** is the same read for code outside React (`target` is a native view or `ref`,
  defaulting to `:root`). `subscribeCSSValues(listener)` subscribes to root value changes.
- **`useColorScheme()`** is `prefers-color-scheme` as the stylesheet sees it (including any active `setColorScheme()`
  override).

Not available: `useMediaQuery`, a style object from a `className` (no `useResolveClassNames` or `cssStyle`), a native
color by an arbitrary name, or `transition-property` naming a custom property directly.

### Third-party JS `style` objects

Libraries that expect plain JS style objects or color props (React Navigation `screenOptions`, `BottomSheet`, chart
libraries, vector icons) cannot take a `className`. Keep the design tokens in CSS and read them with
`useCSSVariable`:

```tsx
import { useCSSVariable } from '@nucss/rn-lite'

function AppStack() {
  const headerBg = useCSSVariable('--background')
  const headerFg = useCSSVariable('--label')
  const surfaceBg = useCSSVariable('--secondary-background')

  return (
    <Stack.Navigator
      screenOptions={{
        headerStyle: { backgroundColor: headerBg },
        headerTintColor: headerFg,
        contentStyle: { backgroundColor: surfaceBg },
      }}
    />
  )
}
```

Each `useCSSVariable` call resolves colors, `light-dark()`, roles, and lengths on `:root` (or the nearest
`<CSSScope>`) and re-renders only when that variable's computed value changes.

## Color scheme and custom themes

In `@nucss/rn-lite`, `setColorScheme` overrides the app's active color scheme or returns it to the system preference,
and `getColorSchemePreference` reads the current setting (`'light' | 'dark' | 'system'`):

```tsx
import {
  getColorSchemePreference,
  setColorScheme,
  useColorScheme,
} from '@nucss/rn-lite'

setColorScheme('dark')    // force dark
setColorScheme('light')   // force light
setColorScheme('system')  // follow the OS preference again

const pref = getColorSchemePreference() // 'light' | 'dark' | 'system'
const active = useColorScheme()         // 'light' | 'dark' (reactive)
```

- **Native (iOS & Android):** updates the stylesheet engine synchronously (so `prefers-color-scheme`, Tailwind's
  `dark:`, `light-dark()`, platform color roles, and `useColorScheme()` update immediately), sets
  `data-color-scheme="light" | "dark"` on `documentElement` (removed on `'system'`), and calls React Native's
  `Appearance.setColorScheme(...)` so native chrome (keyboards, alerts, `Switch`, `StatusBar`) follows the override.
  Because native `Appearance` overrides persist across a JS reload (`DevSettings.reload()` or `expo-updates`), call
  `setColorScheme(savedPreference)` during app startup to keep JS and native in sync.
- **Web (`@nucss/rn-lite/web`):** sets `document.documentElement.style.colorScheme` and `data-color-scheme`, updates
  `useColorScheme()` and `subscribeCSSValues()` listeners, and falls back to
  `window.matchMedia('(prefers-color-scheme: dark)')` when set to `'system'`. `setColorScheme()` is a client-side
  API — do not call it per request during SSR (it holds module-level state; `useColorScheme()` returns `'light'` on
  the server by default).
- **Tailwind `dark:` on Web with a manual toggle:** browsers keep `@media (prefers-color-scheme: dark)` tied to the
  OS preference. Add this `@custom-variant` to your entry CSS so `dark:` follows both manual
  `setColorScheme('light' | 'dark')` overrides and OS `'system'` fallback on Web (as well as native):

```css
@custom-variant dark {
  &:where([data-color-scheme="dark"], [data-color-scheme="dark"] *) {
    @slot;
  }
  @media (prefers-color-scheme: dark) {
    &:where(:not([data-color-scheme="light"], [data-color-scheme="light"] *)) {
      @slot;
    }
  }
}
```

If an app always selects `'light'` or `'dark'` explicitly and never uses `'system'`, the one-line form works as well
(note that this shorthand disables `dark:` when `'system'` is active):

```css
@custom-variant dark (&:where([data-color-scheme="dark"], [data-color-scheme="dark"] *));
```

### Custom themes

Define additional themes in standard CSS with root attributes and switch them through `documentElement`:

```css
:root {
  --brand: #0a84ff;
  --surface: #ffffff;
}

:root[data-theme="ocean"] {
  color-scheme: dark;
  --brand: #38bdf8;
  --surface: #0b192c;
}
```

```tsx
import { documentElement } from '@nucss/rn-lite'

documentElement.setAttribute('data-theme', 'ocean') // activate theme
documentElement.removeAttribute('data-theme')       // back to default
```

Setting `color-scheme: dark` inside `:root[data-theme="ocean"]` lets `light-dark()` and platform color roles adapt
automatically for that theme without extra JavaScript configuration.

## `documentElement`

```tsx
import { documentElement } from '@nucss/nitro-ui'

documentElement.classList.toggle('dark', dark)         // `.dark .card`, Tailwind's `dark:` variant
documentElement.classList.add('theme-blue')            // `:root.theme-blue { --brand: … }`
documentElement.setAttribute('data-theme', 'blue')     // `[data-theme="blue"] .x`
documentElement.style.setProperty('--brand', '#0af')   // inline custom property on :root
documentElement.style.removeProperty('--brand')
```

It is the web's `document.documentElement`: `classList` (`add`, `remove`, `toggle`, `contains`, `replace`),
`className`, `style` (`setProperty`, `removeProperty`, `getPropertyValue` for `--*` custom properties), and
`setAttribute`, `getAttribute`, `removeAttribute`, `hasAttribute` and `toggleAttribute` for `data-*` and `aria-*`.
They are plain functions, callable anywhere; in React, call them from an effect.

- `:root` matches the document root and nothing else. Every tree's root view is its child, in `<body>`'s place, so
  its custom properties, `color` and fonts reach every tree.
- `rem` is its `font-size`. Without `:root { font-size }` that is 16 pt times the system's text size (Dynamic Type,
  Android's font scale). `@media` lengths use the initial size.
- A change of its classes, attributes or inline custom properties styles and lays out every tree again, and renders
  the hooks whose values changed.

## A breakpoint or a theme in JS

There is no `useMediaQuery`, because the app holds no CSS parser. Keep the condition in CSS and read a variable:

```css
:root { --columns: 1; }
@media (min-width: 48rem) { :root { --columns: 2; } }
```

```tsx
const columns = useCSSVariable('--columns')   // 1 or 2, as the window changes
```

## Color roles

A role is a platform color that the platform's stylesheet declares at the root as a custom property:
`color: var(--label)`.

An author's declaration of the same name is an ordinary custom property and wins by the cascade where it reaches:
`:root { --background: … }` everywhere, `.card { --accent: red }` inside `.card` only. shadcn/ui's tokens have such
names. `@property` of a role's name is dropped with a warning.

| Role | iOS (UIKit) | Android (Material 3) |
|---|---|---|
| `--label` | `.label` | `onSurface` |
| `--secondary-label` | `.secondaryLabel` | `onSurfaceVariant` |
| `--tertiary-label` | `.tertiaryLabel` | `onSurface` at 38 % (Material's disabled content) |
| `--quaternary-label` | `.quaternaryLabel` | `onSurface` at 12 % |
| `--placeholder` | `.placeholderText` | `onSurfaceVariant` |
| `--link` | `.link` | `primary` |
| `--accent` | `.tintColor` (the app's tint) | `primary` |
| `--on-accent` | white (a filled button's text) | `onPrimary` |
| `--separator` | `.separator` | `outlineVariant` |
| `--background` | `.systemBackground` | `surface` |
| `--secondary-background` | `.secondarySystemBackground` | `surfaceContainer` |
| `--tertiary-background` | `.tertiarySystemBackground` | `surfaceContainerHigh` |
| `--grouped-background` | `.systemGroupedBackground` | `surfaceContainer` |
| `--secondary-grouped-background` | `.secondarySystemGroupedBackground` | `surfaceBright` |
| `--fill` | `.systemFill` | `surfaceContainerHighest` |
| `--secondary-fill` | `.secondarySystemFill` | `surfaceContainerHigh` |
| `--system-red` | `.systemRed` | `error` |
| `--system-gray` | `.systemGray` | `outline` |
| `--system-orange`, `-yellow`, `-green`, `-teal`, `-blue`, `-indigo`, `-purple`, `-pink` | `.systemOrange` … | the iOS 17 values: Material has no role for a named hue |

On iOS a role is UIKit's dynamic color: it follows light and dark, Increase Contrast and the elevated level.

### Roles on Android

A role is resolved for the view's configuration, and again when the configuration changes, also on a live switch
between light and dark.

| Android | Source of a role's color |
|---|---|
| API 34 and up | The system's own Material 3 role colors, from the wallpaper's dynamic colors and the contrast setting |
| API 31–33 | The role's tone of the system's dynamic tonal palettes |
| API 26–30 | Material 3's baseline scheme |

On API 31–33 a vendor's role colors can differ from its palettes. Computed on newer devices, the palette path is
within ΔE 1.5 of the system's role colors with Google's palette (Android 16 emulator), but up to 22 away on a Galaxy
A23 (One UI, Android 14) and up to 112 on a Lenovo TB321FU (Android 16).

### Text style roles

`--font-large-title`, `--font-title`, `--font-title2`, `--font-title3`, `--font-headline`, `--font-subheadline`,
`--font-body`, `--font-callout`, `--font-footnote`, `--font-caption` and `--font-caption2` set `font-size` and
`font-weight`. On iOS they are `UIFont.TextStyle` and follow the system's text size. Android uses iOS's sizes and
weights.

### In Tailwind

`@nucss/tailwind` adds the roles to the theme: `text-label`, `bg-background`, `border-separator`,
`bg-accent text-on-accent`, `bg-system-red/50`, `text-body`, `text-headline`.

## CSS system colors

The system colors of CSS Color 4, in any case, compile to the roles. They follow the scheme, the contrast setting
and the platform's palette, inherit as the role does, and work inside `color-mix()`, relative colors, `light-dark()`
and gradients.

| System color | Role |
|---|---|
| `Canvas` | `background` |
| `CanvasText`, `FieldText`, `HighlightText` | `label` |
| `LinkText`, `VisitedText`, `ActiveText` | `link` |
| `AccentColor`, `ButtonText`, `SelectedItem` | `accent` |
| `AccentColorText`, `SelectedItemText` | `on-accent` |
| `ButtonFace` | `fill` |
| `ButtonBorder` | `system-gray` |
| `Field` | `secondary-fill` |
| `GrayText` | `tertiary-label` |
| `Highlight` | `accent` at 25 % (UIKit's text selection) |
| `Mark` | `system-yellow` |
| `MarkText` | black, as in every browser |

The 23 deprecated system colors are the colors the specification maps them to: `Window` is `Canvas`,
`ButtonHighlight` is `ButtonFace`, `InactiveCaptionText` is `GrayText`.

## `prefers-contrast`

| Platform | What the engine is told |
|---|---|
| iOS | Increase Contrast, as `prefers-contrast: more` |
| Android | Nothing: `prefers-contrast: more` never matches |

`prefers-contrast: less` matches on neither platform.

## How it is tested

- The engine's tests cover every kind of value, inline custom properties, per-node reads and watchers, and off-thread
  node destruction (`crates/nucss-engine/tests/values.rs`, `threads.rs`, `invalidation.rs`).
- The JS layer is tested over NitroUI's host config (`packages/nitro-ui/test/inline-vars.test.ts`).
- 31 root custom properties at 2 window sizes and 2 schemes (`conformance/css/root-values.ts`) and per-node inline,
  inherited, typed `@property`, and locally themed custom properties (`conformance/css/node-values.ts`) equal Chrome's
  values. The compiler takes exactly the system color names Chrome takes (`conformance/css/system-colors.ts`).
- On iOS and Android, inline `--*` updates, `documentElement.style`, `useCSSVariable(name, ref)`, `<CSSScope>`, and
  hot-updated `:active` trackers are verified in the app (`bench/harness/vars-js.harness.tsx`).
- On iOS a role read in JS equals the color UIKit resolved for a view painted with it, light and dark
  (`bench/harness/values.harness.tsx`).
- On Android every Material role read in JS equals the system's own role color, light and dark, on an Android 16
  emulator, a Galaxy A23 and a Lenovo TB321FU (`bench/harness/material.harness.tsx`).
