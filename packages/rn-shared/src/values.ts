// JS values API (`useCSSVariable`, `getCSSVariable`, `subscribeCSSValues`, `useColorScheme`)
// for `@nucss/rn-lite`.
//
// Full parity with `docs/JS-VALUES.md` and `@nucss/nitro-ui`:
// - Color -> `'#rrggbbaa'` in sRGB
// - `<number>` / `<length>` -> `number` (lengths in pt/dp)
// - Anything else -> computed CSS text (`string`)
// - Unset / `initial` / unmounted ref / missing runtime -> `undefined`
//
// Zero C++ references to JS functions: native notifies JS exclusively through a non-enumerable
// `globalThis.__nucRnValuesCallback(rootVersion, treeVersion)` invoked on the JS thread via
// `CallInvoker::invokeAsync`.
import {
  useCallback,
  useContext,
  useLayoutEffect,
  useReducer,
  useRef,
  useSyncExternalStore,
} from 'react'
import {
  ensureEnvironmentConnected,
  getColorSchemePreference,
  getCurrentColorScheme,
  loadReactNative,
  type ColorSchemeName,
} from './environment.ts'
import {
  setJsRootValuesNotifier,
  tryGetNativeRuntime,
  type NucRnRuntime,
} from './nativeRuntime.ts'
import { isCustomProp } from './props.ts'
import {
  resolveScopeTarget,
  ScopeContext,
  type CSSVariableTarget,
  type ScopeEntry,
} from './scope.ts'

/**
 * A custom property's value as `useCSSVariable` / `getCSSVariable` returns it:
 * a color as `'#rrggbbaa'`, a `<number>` or `<length>` as a number in pt/dp,
 * anything else as computed CSS text, or `undefined` when absent/unmounted.
 */
export type CSSVariableValue = string | number | undefined

/** Covariant ref or native Fabric host instance accepted by `getCSSVariable` and `useCSSVariable`. */
export type CSSVariableRef =
  | { readonly current: CSSVariableTarget | null }
  | CSSVariableTarget
  | null

export type ResolvedFabricTarget =
  | { readonly kind: 'unmounted' }
  | { readonly kind: 'wrapper'; readonly wrapper: object }
  | { readonly kind: 'surfaceTag'; readonly surfaceId: number; readonly tag: number }
  | { readonly kind: 'tag'; readonly tag: number }

const VALUES_CALLBACK_KEY = '__nucRnValuesCallback'

const rootListeners = new Set<() => void>()
const treeListeners = new Set<() => void>()

let nativeListenerActive = false
let boundRuntime: NucRnRuntime | undefined
let lastRootVersion = -1
let lastTreeVersion = -1
let microtaskQueued = false
let pendingRootNotify = false
let pendingTreeNotify = false

function enqueueMicrotask(fn: () => void): void {
  const qm = (globalThis as { queueMicrotask?: (cb: () => void) => void }).queueMicrotask
  if (typeof qm === 'function') {
    qm(fn)
  } else {
    void Promise.resolve().then(fn)
  }
}

function scheduleNotify(notifyRoot: boolean, notifyTree: boolean): void {
  if (notifyRoot) pendingRootNotify = true
  if (notifyTree) pendingTreeNotify = true
  if (microtaskQueued) return
  microtaskQueued = true
  enqueueMicrotask(() => {
    microtaskQueued = false
    const runRoot = pendingRootNotify
    const runTree = pendingTreeNotify
    pendingRootNotify = false
    pendingTreeNotify = false
    if (runRoot) {
      for (const listener of [...rootListeners]) listener()
    }
    if (runTree) {
      for (const listener of [...treeListeners]) listener()
    }
  })
}

function onNativeValuesChanged(rootVersion: number, treeVersion: number): void {
  const rootChanged = rootVersion !== lastRootVersion
  const treeChanged = treeVersion !== lastTreeVersion
  lastRootVersion = rootVersion
  lastTreeVersion = treeVersion

  if (rootChanged) {
    // `:root` changes inherit to every node, so notify both root and tree listeners.
    scheduleNotify(true, true)
  } else if (treeChanged) {
    // Pure subtree/node commit: never wake `:root` hooks or `subscribeCSSValues`.
    scheduleNotify(false, true)
  }
}

function installGlobalValuesCallback(): void {
  const g = globalThis as Record<string, unknown>
  if (g[VALUES_CALLBACK_KEY] === onNativeValuesChanged) return
  Object.defineProperty(globalThis, VALUES_CALLBACK_KEY, {
    value: onNativeValuesChanged,
    writable: true,
    configurable: true,
    enumerable: false,
  })
}

function syncNativeListenerState(): void {
  const hasSubscribers = rootListeners.size > 0 || treeListeners.size > 0
  const runtime = tryGetNativeRuntime()

  if (hasSubscribers) {
    setJsRootValuesNotifier(onJsRootValuesChanged)
    installGlobalValuesCallback()
    if (runtime !== undefined && (!nativeListenerActive || boundRuntime !== runtime)) {
      const ver = runtime.getValuesVersion?.()
      if (ver !== undefined) {
        lastRootVersion = ver.root
        lastTreeVersion = ver.tree
      }
      runtime.setValuesListenerActive?.(true)
      nativeListenerActive = true
      boundRuntime = runtime
    }
  } else if (nativeListenerActive) {
    runtime?.setValuesListenerActive?.(false)
    nativeListenerActive = false
    boundRuntime = undefined
  }
}

function onJsRootValuesChanged(): void {
  syncNativeListenerState()
  const ver = tryGetNativeRuntime()?.getValuesVersion?.()
  if (ver !== undefined) {
    lastRootVersion = ver.root
  }
  if (rootListeners.size > 0 || treeListeners.size > 0) {
    scheduleNotify(true, true)
  }
}

setJsRootValuesNotifier(onJsRootValuesChanged)

function unwrapTargetInstance(target: CSSVariableRef | undefined): CSSVariableTarget | undefined {
  if (target == null) return undefined
  if (typeof target === 'number') return target
  if (typeof target === 'object' && 'current' in target) {
    const current = (target as { readonly current: CSSVariableTarget | null }).current
    return current == null ? undefined : current
  }
  return target as CSSVariableTarget
}

function isPositiveTag(value: unknown): value is number {
  return typeof value === 'number' && Number.isFinite(value) && value > 0
}

/**
 * Resolves a Fabric host instance / ref into a `(ShadowNodeWrapper | tag | surfaceId+tag)` descriptor
 * on the fly — never caching `ShadowNodeWrapper` across renders.
 */
export function resolveFabricTarget(target: CSSVariableRef | undefined): ResolvedFabricTarget {
  const raw = unwrapTargetInstance(target)
  if (raw === undefined) return { kind: 'unmounted' }

  if (typeof raw === 'number') {
    return isPositiveTag(raw) ? { kind: 'tag', tag: raw } : { kind: 'unmounted' }
  }

  let inst: Record<string, unknown> = raw as Record<string, unknown>
  if (typeof inst.getNativeScrollRef === 'function') {
    try {
      const inner = (inst.getNativeScrollRef as () => unknown)()
      if (inner != null && typeof inner === 'object') {
        inst = inner as Record<string, unknown>
      }
    } catch {
      // Ignore composite scroll wrapper errors.
    }
  }

  // Primary Fabric path (RN 0.82–0.89+): read live `ShadowNodeWrapper` directly from Fiber `stateNode.node`.
  const handle = (inst.__internalInstanceHandle ?? inst._internalInstanceHandle) as
    | {
        stateNode?: {
          node?: unknown
          canonical?: { nativeTag?: unknown }
        }
      }
    | null
    | undefined

  const wrapper = handle?.stateNode?.node
  if (wrapper != null && typeof wrapper === 'object') {
    return { kind: 'wrapper', wrapper }
  }

  // Explicit `{ surfaceId, tag }` descriptor (tests / diagnostics).
  if (typeof inst.surfaceId === 'number' && isPositiveTag(inst.tag)) {
    return { kind: 'surfaceTag', surfaceId: inst.surfaceId, tag: inst.tag }
  }

  // Direct numeric tag fallbacks (`__nativeTag`, `canonical.nativeTag`, `_nativeTag`, `tag`).
  const directTag =
    inst.__nativeTag ?? handle?.stateNode?.canonical?.nativeTag ?? inst._nativeTag ?? inst.tag
  if (isPositiveTag(directTag)) {
    return { kind: 'tag', tag: directTag }
  }

  // Last-resort fallback: lazy `findNodeHandle` (preserves B2 Node.js import invariant).
  const findNodeHandle = loadReactNative()?.findNodeHandle
  if (typeof findNodeHandle === 'function') {
    try {
      const found = findNodeHandle(inst)
      if (isPositiveTag(found)) {
        return { kind: 'tag', tag: found }
      }
    } catch {
      // Ignore findNodeHandle failures for unmounted or non-host objects.
    }
  }

  return { kind: 'unmounted' }
}

function readRootVariable(name: string): CSSVariableValue {
  if (!isCustomProp(name)) return undefined
  ensureEnvironmentConnected()
  return tryGetNativeRuntime()?.getVar?.(name)
}

function readNodeVariable(name: string, target: CSSVariableRef | undefined): CSSVariableValue {
  if (!isCustomProp(name)) return undefined
  ensureEnvironmentConnected()
  const runtime = tryGetNativeRuntime()
  if (runtime?.getVar === undefined) return undefined

  const resolved = resolveFabricTarget(target)
  switch (resolved.kind) {
    case 'unmounted':
      return undefined
    case 'wrapper':
      return runtime.getVar(name, resolved.wrapper)
    case 'surfaceTag':
      return runtime.getVar(name, resolved.tag, resolved.surfaceId)
    case 'tag':
      return runtime.getVar(name, resolved.tag)
  }
}

function subscribeTreeValues(listener: () => void): () => void {
  ensureEnvironmentConnected()
  treeListeners.add(listener)
  syncNativeListenerState()
  return () => {
    treeListeners.delete(listener)
    syncNativeListenerState()
  }
}

/**
 * Calls `listener` at most once per microtask whenever `:root` CSS values may have changed
 * (`documentElement`, stylesheet / Hot CSS reload, color scheme, window dimensions, font scale,
 * safe area insets, accessibility settings, or platform color roles).
 *
 * Returns an unsubscribe function.
 */
export function subscribeCSSValues(listener: () => void): () => void {
  ensureEnvironmentConnected()
  rootListeners.add(listener)
  syncNativeListenerState()
  return () => {
    rootListeners.delete(listener)
    syncNativeListenerState()
  }
}

/**
 * Reads the computed value of CSS custom property `name` (`'--brand'`) from `:root`, or from a
 * specific Fabric `target` view / ref when provided:
 *
 * - color -> `'#rrggbbaa'` in sRGB
 * - `<number>` or `<length>` -> `number` (lengths in pt/dp)
 * - anything else -> computed CSS text (`string`)
 * - unset / `initial` / unmounted target / missing runtime -> `undefined`
 */
export function getCSSVariable(name: string, target?: CSSVariableRef): CSSVariableValue {
  if (arguments.length < 2 || target === undefined) {
    return readRootVariable(name)
  }
  return readNodeVariable(name, target)
}

interface TargetBinding {
  instance: CSSVariableTarget | undefined
  unsub: (() => void) | undefined
  onStoreChange: (() => void) | undefined
}

const getServerUndefined = (): CSSVariableValue => undefined
const getServerColorScheme = (): ColorSchemeName => {
  const pref = getColorSchemePreference()
  return pref === 'system' ? 'light' : pref
}

/**
 * Reactive hook for reading a computed CSS custom property: re-renders only when the computed
 * value of `name` on the target actually changes (`Object.is`).
 *
 * - Without a second argument: reads from the nearest enclosing `<CSSScope>`, or `:root` otherwise.
 * - With a `target` (Fabric `ref` or host instance): reads directly from that element, returning
 *   `undefined` until mounted and updating synchronously before first paint.
 */
export function useCSSVariable(name: string, target?: CSSVariableRef): CSSVariableValue {
  const hasTarget = arguments.length >= 2 && target !== undefined
  const scope = useContext(ScopeContext)
  const [, forceUpdate] = useReducer((n: number) => n + 1, 0)
  const bindingRef = useRef<TargetBinding>({
    instance: undefined,
    unsub: undefined,
    onStoreChange: undefined,
  })
  const scopeSubscribedRef = useRef(false)

  const subscribe = useCallback(
    (onStoreChange: () => void) => {
      if (hasTarget) {
        const binding = bindingRef.current
        binding.onStoreChange = onStoreChange
        const inst = unwrapTargetInstance(target)
        binding.instance = inst
        binding.unsub = inst === undefined ? undefined : subscribeTreeValues(onStoreChange)
        return () => {
          binding.unsub?.()
          binding.unsub = undefined
          binding.instance = undefined
          binding.onStoreChange = undefined
        }
      }
      if (scope !== undefined) {
        scopeSubscribedRef.current = true
        let boundTarget = resolveScopeTarget(scope)
        let innerUnsub =
          boundTarget === undefined
            ? subscribeCSSValues(onStoreChange)
            : subscribeTreeValues(onStoreChange)

        const sync = () => {
          const nextTarget = resolveScopeTarget(scope)
          if (nextTarget === boundTarget) return
          innerUnsub()
          boundTarget = nextTarget
          innerUnsub =
            boundTarget === undefined
              ? subscribeCSSValues(onStoreChange)
              : subscribeTreeValues(onStoreChange)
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
      return readNodeVariable(name, target)
    }
    if (scope !== undefined) {
      const scopeTarget = resolveScopeTarget(scope)
      return scopeTarget === undefined
        ? readRootVariable(name)
        : readNodeVariable(name, scopeTarget)
    }
    return readRootVariable(name)
  }, [hasTarget, target, scope, name])

  const value = useSyncExternalStore(subscribe, getSnapshot, getServerUndefined)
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
  }, [hasTarget, scope, getSnapshot])

  // Track `ref.current` mounting / unmounting / re-keying synchronously in the layout phase —
  // including on initial mount before `useSyncExternalStore`'s passive subscribe has run.
  useLayoutEffect(() => {
    committedRef.current = value
    if (!hasTarget) return
    const binding = bindingRef.current
    const nextInst = unwrapTargetInstance(target)
    if (binding.onStoreChange === undefined) {
      if (nextInst !== undefined && !Object.is(getSnapshot(), value)) {
        forceUpdate()
      }
      return
    }
    if (nextInst === binding.instance) return
    binding.unsub?.()
    binding.instance = nextInst
    binding.unsub = nextInst === undefined ? undefined : subscribeTreeValues(binding.onStoreChange)
    binding.onStoreChange()
  })

  return value
}

function getColorSchemeSnapshot(): ColorSchemeName {
  ensureEnvironmentConnected()
  const pref = getColorSchemePreference()
  if (pref !== 'system') {
    return pref
  }
  const runtime = tryGetNativeRuntime()
  if (runtime?.isDark !== undefined) {
    return runtime.isDark() ? 'dark' : 'light'
  }
  return getCurrentColorScheme()
}

/**
 * Returns `'light'` or `'dark'`: `prefers-color-scheme` as the stylesheet engine sees it
 * (reflecting any active `setColorScheme()` override). Re-renders only when the effective
 * color scheme changes.
 */
export function useColorScheme(): ColorSchemeName {
  return useSyncExternalStore(subscribeCSSValues, getColorSchemeSnapshot, getServerColorScheme)
}

/** Resets internal subscription state (for tests). */
export function resetValuesStateForTests(): void {
  rootListeners.clear()
  treeListeners.clear()
  nativeListenerActive = false
  boundRuntime = undefined
  lastRootVersion = -1
  lastTreeVersion = -1
  microtaskQueued = false
  pendingRootNotify = false
  pendingTreeNotify = false
}
