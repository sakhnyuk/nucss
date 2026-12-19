# Hooks and theming in React Native

Use the exports from your installed profile.

<!-- rn-imports -->

For Full, replace `@nucss/rn-lite` with `@nucss/rn` in the examples below.

<!-- /rn-imports -->

## Read a variable

```css
:root { --brand: #0a84ff; }
.gate { --brand: #b5410e; }
```

```tsx
import { CSSScope, useCSSVariable } from '@nucss/rn-lite'
import { ActivityIndicator } from 'react-native'

function Spinner() {
  const brand = useCSSVariable('--brand')
  return <ActivityIndicator color={typeof brand === 'string' ? brand : undefined} />
}

export function Gate() {
  return <CSSScope className="gate"><Spinner /></CSSScope>
}
```

Inside the scope the spinner reads `#b5410eff`. Outside it the root value is
`#0a84ffff`. To read from an ordinary view, pass its ref as the second argument.
Use `getCSSVariable` for a one-time read. See [platform colors](JS-VALUES.md#color-roles).

## Third-party JS `style` objects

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
