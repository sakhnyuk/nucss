// Document root API (`documentElement`) for `@nucss/rn-lite`.
// Parity with `@nucss/nitro-ui`'s `documentElement` (`docs/JS-VALUES.md`), with pre-bootstrap queuing
// so mutations made before `global.__nucRn` is installed are replayed automatically at bootstrap.
import {
  getNucssPackageName,
  notifyJsRootValuesChanged,
  tryGetNativeRuntime,
  type NucRnRuntime,
} from './nativeRuntime.ts'
import { isCustomProp } from './props.ts'

/**
 * Inline custom properties on the document root, as the web's `document.documentElement.style`
 * (custom properties `--*` only; other property names are ignored).
 */
export interface DocumentStyle {
  /** Sets a custom property (`--*`, case-sensitive). `null` or `''` removes it; other names are ignored. */
  setProperty(name: string, value: string | number | null): void
  /** Removes a custom property and returns its previous inline value (or `''`). */
  removeProperty(name: string): string
  /** Returns the inline value currently set on `documentElement.style` for `name`, or `''`. */
  getPropertyValue(name: string): string
}

/**
 * The document root's class list, as the web's `DOMTokenList` of `document.documentElement.classList`.
 */
export interface DocumentClassList {
  /** Adds the classes not there yet. */
  add(...names: string[]): void
  /** Removes the classes. */
  remove(...names: string[]): void
  /** Adds the class when absent, removes it when present (or as `force` says); whether it is there after. */
  toggle(name: string, force?: boolean): boolean
  /** Whether the class is there. */
  contains(name: string): boolean
  /** Replaces `name` with `next`; whether `name` was there. */
  replace(name: string, next: string): boolean
  /** The classes, in order. */
  readonly length: number
  /** The class at `index`, or `null`. */
  item(index: number): string | null
  /** The classes, space separated. */
  toString(): string
}

/**
 * The document root, as the web's `document.documentElement`: classes, `data-*` / `aria-*` / `role` / `dir`
 * attributes, and inline `--*` custom properties that `:root` rules, descendant rules (`.dark .card`),
 * and attribute rules (`[data-theme="blue"] .x`) match across every surface of the app.
 */
export interface DocumentElement {
  readonly classList: DocumentClassList
  /** Inline CSS custom properties on `:root` (`setProperty` / `removeProperty` / `getPropertyValue`). */
  readonly style: DocumentStyle
  /** The classes, space separated; setting it replaces them all. */
  className: string
  /**
   * Document writing direction (`"ltr"`, `"rtl"`, `"auto"`, or `""`), reflecting the `dir` content attribute
   * per HTML DOM: setting assigns the `dir` attribute as given; reading returns the lowercased valid keyword
   * (`"ltr"`, `"rtl"`, or `"auto"`) or `""` when absent or invalid.
   */
  dir: string
  /** Sets a `data-*`, `aria-*`, `role`, or `dir` attribute (other names are ignored). */
  setAttribute(name: string, value: string): void
  /** The attribute's value, or `null`. */
  getAttribute(name: string): string | null
  removeAttribute(name: string): void
  hasAttribute(name: string): boolean
  /** Adds the attribute (empty) when absent, removes it when present (or as `force` says); whether it is there. */
  toggleAttribute(name: string, force?: boolean): boolean
}

let classes: string[] = []
const attributes = new Map<string, string>()
const inlineVars = new Map<string, string>()
let explicitDirSet = false
let warnedNonFinite = false
const warnedInvalidVars = new Set<string>()

function isDev(): boolean {
  return (globalThis as { __DEV__?: boolean }).__DEV__ === true
}

function warnNonFiniteOnce(name: string, value: number): void {
  if (!isDev() || warnedNonFinite) return
  warnedNonFinite = true
  console.warn(`[${getNucssPackageName()}] Ignoring non-finite value (${String(value)}) for CSS custom property "${name}".`)
}

function warnInvalidVarOnce(name: string, value: string): void {
  if (!isDev()) return
  const key = `${name}\0${value}`
  if (warnedInvalidVars.has(key)) return
  warnedInvalidVars.add(key)
  console.warn(`[${getNucssPackageName()}] Invalid CSS value "${value}" for custom property "${name}"; keeping previous value.`)
}

function setClasses(next: string[]): void {
  const unique = [...new Set(next.filter((c) => c !== ''))]
  if (unique.length === classes.length && unique.every((c, i) => c === classes[i])) return
  classes = unique
  tryGetNativeRuntime()?.setRootClasses?.(classes.join(' '))
  notifyJsRootValuesChanged()
}

function tokens(names: string[]): string[] {
  for (const n of names) {
    if (n === '' || /\s/.test(n)) {
      throw new Error(`nucss: "${n}" is not a class name (a token without white space).`)
    }
  }
  return names
}

const isAttribute = (name: string): boolean => /^(?:(?:data|aria)-|role$|dir$)/i.test(name)

const classList: DocumentClassList = {
  add: (...names) => setClasses([...classes, ...tokens(names)]),
  remove: (...names) => {
    const gone = new Set(tokens(names))
    setClasses(classes.filter((c) => !gone.has(c)))
  },
  toggle(name, force) {
    tokens([name])
    const on = force ?? !classes.includes(name)
    setClasses(on ? [...classes, name] : classes.filter((c) => c !== name))
    return on
  },
  contains: (name) => classes.includes(name),
  replace(name, next) {
    tokens([name, next])
    const i = classes.indexOf(name)
    if (i < 0) return false
    const list = [...classes]
    list[i] = next
    setClasses(list)
    return true
  },
  get length() {
    return classes.length
  },
  item: (index) => classes[index] ?? null,
  toString: () => classes.join(' '),
}

const style: DocumentStyle = {
  setProperty(name, value) {
    if (!isCustomProp(name)) return
    if (value == null || value === '') {
      style.removeProperty(name)
      return
    }
    let text: string
    if (typeof value === 'number') {
      if (!Number.isFinite(value)) {
        warnNonFiniteOnce(name, value)
        return
      }
      text = String(value)
    } else {
      text = value
    }
    if (inlineVars.get(name) === text) return

    const runtime = tryGetNativeRuntime()
    if (runtime?.setRootVar !== undefined) {
      const accepted = runtime.setRootVar(name, text)
      if (!accepted) {
        warnInvalidVarOnce(name, text)
        return
      }
    }
    inlineVars.set(name, text)
    notifyJsRootValuesChanged()
  },
  removeProperty(name) {
    if (!isCustomProp(name)) return ''
    const previous = inlineVars.get(name) ?? ''
    if (inlineVars.delete(name)) {
      tryGetNativeRuntime()?.setRootVar?.(name, null)
      notifyJsRootValuesChanged()
    }
    return previous
  },
  getPropertyValue: (name) => inlineVars.get(name) ?? '',
}

export const documentElement: DocumentElement = {
  classList,
  style,
  get className() {
    return classes.join(' ')
  },
  set className(value: string) {
    setClasses(value.split(/\s+/))
  },
  get dir() {
    const raw = attributes.get('dir')?.toLowerCase()
    return raw === 'ltr' || raw === 'rtl' || raw === 'auto' ? raw : ''
  },
  set dir(value: string) {
    documentElement.setAttribute('dir', value)
  },
  setAttribute(name, value) {
    const key = name.toLowerCase()
    if (!isAttribute(key)) return
    if (key === 'dir') explicitDirSet = true
    if (attributes.get(key) === value) return
    attributes.set(key, value)
    tryGetNativeRuntime()?.setRootAttr(key, value)
    notifyJsRootValuesChanged()
  },
  getAttribute: (name) => attributes.get(name.toLowerCase()) ?? null,
  removeAttribute(name) {
    const key = name.toLowerCase()
    if (key === 'dir') explicitDirSet = true
    if (!attributes.delete(key)) return
    tryGetNativeRuntime()?.setRootAttr(key, null)
    notifyJsRootValuesChanged()
  },
  hasAttribute: (name) => attributes.has(name.toLowerCase()),
  toggleAttribute(name, force) {
    const key = name.toLowerCase()
    if (!isAttribute(key)) return false
    const on = force ?? !documentElement.hasAttribute(key)
    if (on && !documentElement.hasAttribute(key)) documentElement.setAttribute(key, '')
    if (!on) documentElement.removeAttribute(key)
    return on
  },
}

/** Whether the caller has explicitly set or removed `documentElement.dir`. */
export function hasExplicitDocumentDir(): boolean {
  return explicitDirSet
}

/**
 * Applies the platform's default RTL direction (`I18nManager.isRTL`) to `:root` unless the app has
 * already set or removed `documentElement.dir` explicitly.
 */
export function applyDefaultEnvironmentDir(isRTL: boolean): void {
  if (explicitDirSet) return
  if (!isRTL) return
  if (attributes.get('dir') === 'rtl') return
  attributes.set('dir', 'rtl')
  tryGetNativeRuntime()?.setRootAttr('dir', 'rtl')
  notifyJsRootValuesChanged()
}

/**
 * Replays any queued `documentElement` state (classes, attributes, inline `--*` vars) to a newly
 * installed native runtime. Called during `bootstrapRnLite()`.
 */
export function flushDocumentElementToNative(runtime: NucRnRuntime | undefined = tryGetNativeRuntime()): void {
  if (runtime === undefined) return
  if (classes.length > 0) {
    runtime.setRootClasses?.(classes.join(' '))
  }
  for (const [key, value] of attributes) {
    runtime.setRootAttr(key, value)
  }
  if (runtime.setRootVar !== undefined) {
    for (const [name, value] of [...inlineVars.entries()]) {
      const accepted = runtime.setRootVar(name, value)
      if (!accepted) {
        inlineVars.delete(name)
        warnInvalidVarOnce(name, value)
      }
    }
  }
}

/** Resets all `documentElement` state and dev warnings (for tests). */
export function resetDocumentElementForTests(): void {
  classes = []
  attributes.clear()
  inlineVars.clear()
  explicitDirSet = false
  warnedNonFinite = false
  warnedInvalidVars.clear()
}
