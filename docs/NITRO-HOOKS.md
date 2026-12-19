# Hooks and theming in NitroUI

Read a variable with a hook when a component needs a JavaScript value.
See [platform colors](JS-VALUES.md#color-roles) for built-in tokens.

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
