import { useCallback, useContext, useLayoutEffect, useReducer, useRef, useSyncExternalStore } from 'react'
import { engine, followEnvironment } from './engine'
import { resolveScopePtr, ScopeContext, type ScopeEntry } from './scope'

/**
 * A custom property's value as {@link useCSSVariable} gives it: a color as `'#rrggbbaa'`, a `<number>` or a `<length>`
 * as a number in points, anything else as the computed CSS text; `undefined` when it has no value.
 */
export type CSSVariableValue = string | number | undefined

/** Any native view with a layout node handle (`View`, `Text`, `ScrollView`, `Image`, `TextInput`). */
export type CSSVariableTarget = { readonly layoutNodePtr: number }

/** Covariant ref or native view accepted by {@link getCSSVariable} and {@link useCSSVariable}. */
export type CSSVariableRef = { readonly current: CSSVariableTarget | null } | CSSVariableTarget | null

const listeners = new Set<() => void>()
let listening = false
let queued = false

/** Tells every root subscriber once per turn, however many changes the engine reported in it. */
function changed(): void {
  if (queued) return
  queued = true
  queueMicrotask(() => {
    queued = false
    for (const listener of [...listeners]) listener()
  })
}

const nodeSubs = new Map<number, Map<string, Set<() => void>>>()
let nodeListening = false
const pendingNodeChanges = new Map<number, Set<string>>()
let nodeQueued = false

function onNodeValuesChanged(ptr: number, name: string, gone: boolean): void {
  if (gone) {
    nodeSubs.delete(ptr)
    pendingNodeChanges.delete(ptr)
    return
  }
  let names = pendingNodeChanges.get(ptr)
  if (names === undefined) {
    names = new Set()
    pendingNodeChanges.set(ptr, names)
  }
  names.add(name)
  if (nodeQueued) return
  nodeQueued = true
  queueMicrotask(() => {
    nodeQueued = false
    const batch = [...pendingNodeChanges.entries()]
    pendingNodeChanges.clear()
    for (const [nodePtr, changedNames] of batch) {
      const byName = nodeSubs.get(nodePtr)
      if (byName === undefined) continue
      for (const varName of changedNames) {
        const set = byName.get(varName)
        if (set === undefined) continue
        for (const listener of [...set]) listener()
      }
    }
  })
}

function subscribeNodeValue(ptr: number, name: string, listener: () => void): () => void {
  if (!nodeListening) {
    nodeListening = true
    engine.setNodeValuesListener(onNodeValuesChanged)
  }
  followEnvironment()
  let byName = nodeSubs.get(ptr)
  if (byName === undefined) {
    byName = new Map()
    nodeSubs.set(ptr, byName)
  }
  let set = byName.get(name)
  if (set === undefined) {
    set = new Set()
    byName.set(name, set)
    engine.watchNodeValue(ptr, name)
  }
  set.add(listener)
  return () => {
    const currentByName = nodeSubs.get(ptr)
    const currentSet = currentByName?.get(name)
    if (currentSet === undefined) return
    currentSet.delete(listener)
    if (currentSet.size === 0) {
      currentByName!.delete(name)
      engine.unwatchNodeValue(ptr, name)
      if (currentByName!.size === 0) nodeSubs.delete(ptr)
    }
  }
}

function resolveTargetPtr(target: CSSVariableRef | undefined): number | undefined {
  if (target == null) return undefined
  if ('layoutNodePtr' in target) return target.layoutNodePtr
  return target.current?.layoutNodePtr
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
 * The value of the custom property `name` (`'--brand'`) at the document root, or on a specific
 * `target` view / ref when provided, as nucss's engine computed it:
 *
 * - a color is `'#rrggbbaa'`, what NitroUI's color props take. A platform color (`var(--label)`, `Canvas`) is the
 *   color it is now, in the element's scheme and contrast;
 * - a `<number>` or a `<length>` is a number, a length in points (`em`, `rem`, viewport and container units resolved);
 * - anything else is the computed value as CSS text;
 * - `undefined` when the property has no value, the target is not mounted (`null` / `ref.current === null`), or
 *   before the stylesheet is loaded.
 *
 * For code outside React; a component uses {@link useCSSVariable}.
 */
export function getCSSVariable(name: string, target?: CSSVariableRef): CSSVariableValue {
  if (arguments.length < 2 || target === undefined) {
    return engine.rootValue(name)
  }
  const ptr = resolveTargetPtr(target)
  return ptr === undefined ? undefined : engine.nodeValue(ptr, name)
}

interface TargetBinding {
  ptr: number | undefined
  unsub: (() => void) | undefined
  onStoreChange: (() => void) | undefined
}

/**
 * {@link getCSSVariable} for a component: renders again only when the value changes.
 *
 * - Without a second argument: reads from the nearest enclosing `<CSSScope>` when inside one, or
 *   from the document root (`:root`) otherwise.
 * - With a `target` (`RefObject<NativeView | null>` or a native view): reads from that element
 *   directly (returning `undefined` until mounted, then updating synchronously before first paint).
 */
export function useCSSVariable(name: string, target?: CSSVariableRef): CSSVariableValue {
  const hasTarget = arguments.length >= 2 && target !== undefined
  const scope = useContext(ScopeContext)
  const [, forceUpdate] = useReducer((n: number) => n + 1, 0)
  const bindingRef = useRef<TargetBinding>({ ptr: undefined, unsub: undefined, onStoreChange: undefined })
  const scopeSubscribedRef = useRef(false)

  const subscribe = useCallback(
    (onStoreChange: () => void) => {
      if (hasTarget) {
        const binding = bindingRef.current
        binding.onStoreChange = onStoreChange
        const ptr = resolveTargetPtr(target)
        binding.ptr = ptr
        binding.unsub = ptr === undefined ? undefined : subscribeNodeValue(ptr, name, onStoreChange)
        return () => {
          binding.unsub?.()
          binding.unsub = undefined
          binding.ptr = undefined
          binding.onStoreChange = undefined
        }
      }
      if (scope !== undefined) {
        scopeSubscribedRef.current = true
        let boundPtr = resolveScopePtr(scope)
        let innerUnsub =
          boundPtr === undefined ? subscribeCSSValues(onStoreChange) : subscribeNodeValue(boundPtr, name, onStoreChange)
        const sync = () => {
          const nextPtr = resolveScopePtr(scope)
          if (nextPtr === boundPtr) return
          innerUnsub()
          boundPtr = nextPtr
          innerUnsub =
            boundPtr === undefined
              ? subscribeCSSValues(onStoreChange)
              : subscribeNodeValue(boundPtr, name, onStoreChange)
          onStoreChange()
        }
        const entries: ScopeEntry[] = []
        for (let cur: ScopeEntry | undefined = scope; cur !== undefined; cur = cur.parent) {
          cur.listeners.add(sync)
          entries.push(cur)
        }
        return () => {
          scopeSubscribedRef.current = false
          innerUnsub()
          for (const entry of entries) entry.listeners.delete(sync)
        }
      }
      return subscribeCSSValues(onStoreChange)
    },
    [hasTarget, target, scope, name],
  )

  const getSnapshot = useCallback((): CSSVariableValue => {
    if (hasTarget) {
      const ptr = resolveTargetPtr(target)
      return ptr === undefined ? undefined : engine.nodeValue(ptr, name)
    }
    if (scope !== undefined) {
      const ptr = resolveScopePtr(scope)
      return ptr === undefined ? engine.rootValue(name) : engine.nodeValue(ptr, name)
    }
    return engine.rootValue(name)
  }, [hasTarget, target, scope, name])

  const value = useSyncExternalStore(subscribe, getSnapshot)
  const committedRef = useRef<CSSVariableValue>(value)

  // `useSyncExternalStore` subscribes in a passive effect (after first paint). Subscribe to
  // `<CSSScope>`'s `entry.listeners` in the layout phase so a joint mount of `<CSSScope>` + child
  // updates synchronously before first paint when the scope overrides the `:root` value.
  useLayoutEffect(() => {
    committedRef.current = value
    if (hasTarget || scope === undefined) return
    const onScopeLayout = () => {
      if (scopeSubscribedRef.current) return
      if (!Object.is(getSnapshot(), committedRef.current)) {
        forceUpdate()
      }
    }
    const entries: ScopeEntry[] = []
    for (let cur: ScopeEntry | undefined = scope; cur !== undefined; cur = cur.parent) {
      cur.listeners.add(onScopeLayout)
      entries.push(cur)
    }
    if (!scopeSubscribedRef.current && !Object.is(getSnapshot(), value)) {
      forceUpdate()
    }
    return () => {
      for (const entry of entries) entry.listeners.delete(onScopeLayout)
    }
    // `value` is refreshed by the commit effect below without re-registering scope listeners.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [hasTarget, scope, getSnapshot])

  // Track `ref.current` mounting / unmounting / re-keying synchronously in the layout phase —
  // including on initial mount before `useSyncExternalStore`'s passive subscribe has run.
  useLayoutEffect(() => {
    committedRef.current = value
    if (!hasTarget) return
    const binding = bindingRef.current
    const nextPtr = resolveTargetPtr(target)
    if (binding.onStoreChange === undefined) {
      if (nextPtr !== undefined && !Object.is(getSnapshot(), value)) {
        forceUpdate()
      }
      return
    }
    if (nextPtr === binding.ptr) return
    binding.unsub?.()
    binding.ptr = nextPtr
    binding.unsub = nextPtr === undefined ? undefined : subscribeNodeValue(nextPtr, name, binding.onStoreChange)
    binding.onStoreChange()
  })

  return value
}

/** `'dark'` or `'light'`: `prefers-color-scheme` as the stylesheet sees it. Renders again when it changes. */
export function useColorScheme(): 'light' | 'dark' {
  return useSyncExternalStore(subscribeCSSValues, () => (engine.isDark() ? 'dark' : 'light'))
}
