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
hooks and `setColorScheme` for an app-wide override.

Continue with [React Native hooks](RN-HOOKS.md) or [NitroUI hooks](NITRO-HOOKS.md).

## A breakpoint or a theme in JS

There is no `useMediaQuery`, because the app holds no CSS parser. Keep the condition in CSS and read a variable:

```css
:root { --columns: 1; }
@media (min-width: 48rem) { :root { --columns: 2; } }
```

```tsx
const columns = useCSSVariable('--columns')   // 1 or 2, as the window changes
```

## Framework examples

**React Native**

- <a id="third-party-js-style-objects"></a>[Third-party JS style objects](RN-HOOKS.md#third-party-js-style-objects)
- <a id="color-scheme-and-custom-themes"></a>[Color scheme and custom themes](RN-HOOKS.md#color-scheme-and-custom-themes)
- <a id="custom-themes"></a>[Custom themes](RN-HOOKS.md#custom-themes)

**NitroUI**

- <a id="inline-custom-properties-from-js"></a>[Inline custom properties from JS](NITRO-HOOKS.md#inline-custom-properties-from-js)
- <a id="usecssvariable-and-cssscope"></a>[useCSSVariable and CSSScope](NITRO-HOOKS.md#usecssvariable-and-cssscope)
- <a id="documentelement"></a>[documentElement](NITRO-HOOKS.md#documentelement)
- <a id="how-it-is-tested"></a>[How it is tested](NITRO-HOOKS.md#how-it-is-tested)

## Platform color reference

Platform color roles, CSS system colors, text style roles, and `prefers-contrast` work across all three packages (`@nucss/rn`, `@nucss/rn-lite`, and `@nucss/nitro-ui`).

## Color roles

A role is a platform color exposed as a root custom property: `color: var(--label)`. Use the 26 roles directly with `var(--…)`, through Tailwind utilities (`text-label`, `bg-background`), or via [CSS system colors](#css-system-colors).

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

On iOS a role resolves UIKit's dynamic color: it follows light and dark and Increase Contrast across all three packages (and the elevated interface level in NitroUI).

### Roles on Android

A role is resolved for the view's configuration, and again when the configuration changes, also on a live switch
between light and dark.

| Android | Source of a role's color |
|---|---|
| API 34 and up | The system's own Material 3 role colors, from the wallpaper's dynamic colors and the contrast setting |
| API 31–33 | The role's tone of the system's dynamic tonal palettes |
| API 24–30 (React Native) / API 26–30 (NitroUI) | Material 3's baseline scheme |

On API 31–33 a vendor's role colors can differ from its palettes. Computed on newer devices, the palette path is
within ΔE 1.5 of the system's role colors with Google's palette (Android 16 emulator), but up to 22 away on a Galaxy
A23 (One UI, Android 14) and up to 112 on a Lenovo TB321FU (Android 16).

### Text style roles

`--font-large-title`, `--font-title`, `--font-title2`, `--font-title3`, `--font-headline`, `--font-subheadline`,
`--font-body`, `--font-callout`, `--font-footnote`, `--font-caption` and `--font-caption2` set `font-size` and
`font-weight`. In NitroUI on iOS they use `UIFont.TextStyle` and follow the system's text size (Android uses iOS's
base sizes and weights). In React Native Full and Lite they scale the iOS Dynamic Type base sizes by the platform's
`fontScale` on both iOS and Android (`--font-headline` is weight `600`, all others `400`).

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

Applies across React Native Full, React Native Lite, and NitroUI:

| Platform | What the engine is told |
|---|---|
| iOS | Increase Contrast (`UIAccessibilityContrastHigh`), as `prefers-contrast: more` |
| Android | Nothing: `prefers-contrast: more` never matches |

`prefers-contrast: less` matches on neither platform.
