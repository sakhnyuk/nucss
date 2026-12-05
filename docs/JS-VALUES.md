# Style values in JS, platform colors

Styles live in the native engine, and React doesn't see them. Some code still needs a value in JS: a component that
takes no `className` (an icon, a chart, a navigation header's `tintColor`, the status bar), or logic that depends on
the theme or a breakpoint. This page covers the hook that reads a value, `documentElement`, and the platform's colors
in CSS.

## `useCSSVariable`

```tsx
import { useCSSVariable, getCSSVariable, useColorScheme } from '@nucss/core'

const tint = useCSSVariable('--brand')     // '#5b8defff'
const gap = useCSSVariable('--gap')        // 16 (1rem, in points)
const scheme = useColorScheme()            // 'light' | 'dark'
```

`useCSSVariable(name)` gives the value of a custom property at the document root, as the engine computed it. On the
web that is `getComputedStyle(document.documentElement).getPropertyValue(name)`. The stylesheet's `:root`, `*` and
`@media` rules reach it, and so do the classes and attributes of [`documentElement`](#documentelement).

| The variable holds | JS gets |
|---|---|
| a color in any notation, `light-dark()`, `color-mix()`, a role, a system color | `'#rrggbbaa'` in sRGB, which NitroUI's color props take |
| a `<number>` or a `<length>` (`px`, `rem`, `em`, viewport units, `calc()`, `min()`, `clamp()`) | a number; a length is in points |
| anything else (`bold`, `"Inter", sans-serif`, `50%`) | the computed value as CSS text |
| nothing (not declared, `initial`, no stylesheet loaded) | `undefined` |

- **Wide colors** (display-p3) are gamut-mapped into sRGB.
- **A role** (`var(--label)`, `Canvas`) is the color the platform resolves in the current scheme and contrast.
- **`light-dark()`** follows the root's scheme: the system's preference, unless the root's `color-scheme` allows only
  one. Unlike Chrome, a root without `color-scheme` follows the app's appearance.
- **The hook renders again** only when its value changed: after a new stylesheet (a hot update too), a change of
  the color scheme, the window (size, text size, safe area), reduced motion, the contrast setting or the app's tint.
- **`getCSSVariable(name)`** is the same read for code outside React. `subscribeCSSValues(listener)` subscribes to
  changes.
- **`useColorScheme()`** is `prefers-color-scheme` as the stylesheet sees it. NitroUI's own `useColorScheme` gives
  the same value.

Not available: setting a variable from JS, reading a variable at an element other than the root, `useMediaQuery`, a
style object from a `className`, a native color by an arbitrary name.

## `documentElement`

```tsx
import { documentElement } from '@nucss/core'

documentElement.classList.toggle('dark', dark)        // `.dark .card`, Tailwind's `dark:` variant
documentElement.classList.add('theme-blue')           // `:root.theme-blue { --brand: … }`
documentElement.setAttribute('data-theme', 'blue')    // `[data-theme="blue"] .x`
```

It is the web's `document.documentElement`: `classList` (`add`, `remove`, `toggle`, `contains`, `replace`),
`className`, and `setAttribute`, `getAttribute`, `removeAttribute`, `hasAttribute` and `toggleAttribute` for `data-*`
and `aria-*`. They are plain functions, callable anywhere; in React, call them from an effect.

- `:root` matches the document root and nothing else. Every tree's root view is its child, in `<body>`'s place, so
  its custom properties, `color` and fonts reach every tree.
- `rem` is its `font-size`. Without `:root { font-size }` that is 16 pt times the system's text size (Dynamic Type,
  Android's font scale). `@media` lengths use the initial size.
- A change of its classes or attributes styles and lays out every tree again, and renders the hooks whose values
  changed.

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

- The engine's tests cover every kind of value, the root's rules and the roles (`crates/nucss-engine/tests/values.rs`).
- 31 root custom properties at 2 window sizes and 2 schemes equal Chrome 158's values
  (`conformance/css/root-values.ts`). The compiler takes exactly the system color names Chrome takes
  (`conformance/css/system-colors.ts`).
- On iOS a role read in JS equals the color UIKit resolved for a view painted with it, light and dark
  (`bench/harness/values.harness.tsx`).
- On Android every Material role read in JS equals the system's own role color, light and dark, on an Android 16
  emulator, a Galaxy A23 and a Lenovo TB321FU (`bench/harness/material.harness.tsx`).
