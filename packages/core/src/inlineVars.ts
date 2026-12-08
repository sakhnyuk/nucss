import { warnOnce } from './dev'
import { engine } from './engine'

/** Value accepted for an inline CSS custom property in `style={{ '--p': ... }}`. */
export type CSSVarValue = string | number | null | undefined

/** Inline CSS custom properties accepted alongside a component's `style` prop. */
export type CSSVars = {
  [name: `--${string}`]: CSSVarValue
}

/** Whether a property name is a CSS custom property (`--*`). */
export function isCustomProp(name: string): boolean {
  return name.length >= 2 && name.charCodeAt(0) === 45 && name.charCodeAt(1) === 45
}

/** Whether an object contains any `--*` key (0 allocations). */
export function hasCustomProps(style: object | undefined): boolean {
  if (style === undefined) return false
  for (const key in style) {
    if (isCustomProp(key)) return true
  }
  return false
}

/**
 * Removes `--*` keys before handing `style` to NitroUI's setters.
 * - No `--*` keys: returns `style` as-is (0 allocations).
 * - Only `--*` keys: returns `undefined` (0 allocations; NitroUI's setter is skipped).
 * - Mixed keys: returns a shallow copy without `--*` keys.
 */
export function stripVars<T extends object>(style: T | undefined): T | undefined {
  if (style === undefined) return undefined
  let hasVar = false
  let hasPlain = false
  for (const key in style) {
    if (isCustomProp(key)) hasVar = true
    else hasPlain = true
    if (hasVar && hasPlain) break
  }
  if (!hasVar) return style
  if (!hasPlain) return undefined
  const out: Record<string, unknown> = {}
  for (const key in style) {
    if (!isCustomProp(key)) out[key] = (style as Record<string, unknown>)[key]
  }
  return out as T
}

/** Extracts raw `--*` entries from a `style` object, or `undefined` when none exist (0 allocations). */
export function extractVars(style: object | undefined): Record<string, unknown> | undefined {
  if (style === undefined) return undefined
  let out: Record<string, unknown> | undefined
  for (const key in style) {
    if (isCustomProp(key)) (out ??= {})[key] = (style as Record<string, unknown>)[key]
  }
  return out
}

const INVALID = Symbol('invalid-css-var')

function serializeVar(name: string, value: unknown): string | undefined | typeof INVALID {
  if (value === undefined || value === null || value === '') return undefined
  if (typeof value === 'number') {
    if (!Number.isFinite(value)) {
      warnOnce(`nucss: ignoring non-finite value (${String(value)}) for custom property "${name}".`)
      return INVALID
    }
    return String(value)
  }
  if (typeof value === 'string') return value
  warnOnce(`nucss: ignoring unsupported value for custom property "${name}" (expected string or number).`)
  return INVALID
}

/**
 * Sends one inline custom property to the engine, warning once in `__DEV__` if the value is
 * non-finite or rejected by the CSS value tokenizer. Returns whether the engine accepted it.
 */
export function setCustomProperty(ptr: number, name: string, value: unknown): boolean {
  const serialized = serializeVar(name, value)
  if (serialized === INVALID) return false
  const ok = engine.setCustomProperty(ptr, name, serialized)
  if (!ok && serialized !== undefined) {
    warnOnce(`nucss: ignoring invalid CSS value "${serialized}" for custom property "${name}".`)
  }
  return ok
}

/**
 * Diffs `--*` keys between `previous` and `next` and sends only changed or removed keys to the
 * engine. Does 0 allocations and 0 engine calls when neither object has `--*` keys.
 */
export function applyInlineVars(ptr: number, next: object | undefined, previous: object | undefined): void {
  if (next === previous) return
  const prevMap = previous as Record<string, unknown> | undefined
  const nextMap = next as Record<string, unknown> | undefined
  if (prevMap !== undefined) {
    for (const key in prevMap) {
      if (!isCustomProp(key)) continue
      if (nextMap === undefined || !(key in nextMap)) {
        const old = prevMap[key]
        if (old !== undefined && old !== null && old !== '') {
          engine.setCustomProperty(ptr, key, undefined)
        }
      }
    }
  }
  if (nextMap !== undefined) {
    for (const key in nextMap) {
      if (!isCustomProp(key)) continue
      const nextVal = nextMap[key]
      const prevVal = prevMap?.[key]
      if (Object.is(nextVal, prevVal)) continue
      setCustomProperty(ptr, key, nextVal)
    }
  }
}
