import { useSyncExternalStore } from 'react'
import { engine, followEnvironment } from './engine'

/**
 * A custom property's value as {@link useCSSVariable} gives it: a color as `'#rrggbbaa'`, a `<number>` or a `<length>`
 * as a number in points, anything else as the computed CSS text; `undefined` when it has no value.
 */
export type CSSVariableValue = string | number | undefined

const listeners = new Set<() => void>()
let listening = false
let queued = false

/** Tells every subscriber once per turn, however many changes the engine reported in it. */
function changed(): void {
  if (queued) return
  queued = true
  queueMicrotask(() => {
    queued = false
    for (const listener of [...listeners]) listener()
  })
}

/**
 * Calls `listener` whenever the values {@link getCSSVariable} gives may have changed: the stylesheet (a hot
 * update too), the color scheme, the window, the contrast setting, the app's tint or (Android) its configuration.
 * Returns the function that stops it.
 */
export function subscribeCSSValues(listener: () => void): () => void {
  if (!listening) {
    listening = true
    engine.setValuesListener(changed)
  }
  followEnvironment()
  listeners.add(listener)
  return () => {
    listeners.delete(listener)
  }
}

/**
 * The value of the custom property `name` (`'--brand'`) at the document root, as nucss's engine computed it:
 * what `getComputedStyle(document.documentElement).getPropertyValue(name)` is on the web — the stylesheet's `:root`,
 * `*` and `@media` rules — typed for React Native:
 *
 * - a color is `'#rrggbbaa'`, what NitroUI's color props take. A platform color (`var(--label)`, `Canvas`) is the
 *   color it is now, in the current scheme and contrast: NitroUI has no dynamic colors, so a component that shows it
 *   reads it again when it changes ({@link useCSSVariable} does);
 * - a `<number>` or a `<length>` is a number, a length in points (`rem`, viewport units and `calc()` resolved);
 * - anything else is the computed value as CSS text (`'bold'`, `'light-dark(#000, #fff)'` is a color, so not this);
 * - `undefined` when the property has no value, or before the stylesheet is loaded.
 *
 * For code outside React; a component uses {@link useCSSVariable}.
 */
export function getCSSVariable(name: string): CSSVariableValue {
  return engine.rootValue(name)
}

/**
 * {@link getCSSVariable} for a component: renders again when the value changes. A breakpoint or a theme for JS is a
 * variable the CSS sets where it applies:
 *
 * ```css
 * :root { --columns: 1; }
 * @media (min-width: 48rem) { :root { --columns: 2; } }
 * ```
 * ```tsx
 * const columns = useCSSVariable('--columns') // 1 or 2, as the window changes
 * ```
 */
export function useCSSVariable(name: string): CSSVariableValue {
  return useSyncExternalStore(subscribeCSSValues, () => engine.rootValue(name))
}

/** `'dark'` or `'light'`: `prefers-color-scheme` as the stylesheet sees it. Renders again when it changes. */
export function useColorScheme(): 'light' | 'dark' {
  return useSyncExternalStore(subscribeCSSValues, () => (engine.isDark() ? 'dark' : 'light'))
}
