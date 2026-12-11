import { afterEach, describe, expect, test } from 'bun:test'
import React, { createElement, type ReactElement, type ReactNode } from 'react'
import { documentElement, resetDocumentElementForTests } from '@nucss/rn-shared/native/document'
import {
  connectEnvironment,
  getColorSchemePreference,
  resetEnvironmentForTests,
  setColorScheme,
  type EnvironmentHost,
} from '@nucss/rn-shared/native/environment'
import {
  NUC_RN_JSI_ABI_VERSION,
  type NucRnRuntime,
} from '@nucss/rn-shared/native/nativeRuntime'
import {
  CSSScope,
  setScopeViewComponentForTests,
  type CSSVariableTarget,
} from '@nucss/rn-shared/native/scope'
import {
  registerEncodedStyles,
  registerStyles,
  resetRegisteredStyles,
} from '../src/sheet.ts'
import {
  getCSSVariable,
  resetValuesStateForTests,
  subscribeCSSValues,
  useColorScheme,
  useCSSVariable,
  type CSSVariableRef,
  type CSSVariableValue,
} from '@nucss/rn-shared/native/values'

// ---------------------------------------------------------------------------
// Minimal synchronous React 19 test harness (zero external renderer deps).
// Supports Function components, forwardRef, Context.Provider, host elements
// with ref (including React 19 cleanup functions), useContext, useRef,
// useCallback, useReducer, useLayoutEffect, and useSyncExternalStore with
// exact Object.is bailout semantics.
// ---------------------------------------------------------------------------

interface HookState {
  memoized: unknown
  deps?: unknown[]
  cleanup?: (() => void) | undefined
}

interface StoreSub {
  subscribe: (cb: () => void) => () => void
  getSnapshot: () => unknown
  lastValue: unknown
  unsub?: () => void
}

interface MountedNode {
  type: unknown
  props: Record<string, unknown>
  hooks: HookState[]
  layoutEffects: Array<{ hook: HookState; create: () => (() => void) | void }>
  storeSubs: Map<number, StoreSub>
  children: MountedNode[]
  hostInstance?: CSSVariableTarget
  refCleanup?: (() => void) | undefined
  appliedRef?: unknown
  dirty: boolean
  contextMap: Map<unknown, unknown>
}

interface ReactInternals {
  H: Record<string, unknown> | null
}

const REACT_INTERNALS = (
  React as unknown as {
    __CLIENT_INTERNALS_DO_NOT_USE_OR_WARN_USERS_THEY_CANNOT_UPGRADE: ReactInternals
  }
).__CLIENT_INTERNALS_DO_NOT_USE_OR_WARN_USERS_THEY_CANNOT_UPGRADE

const FORWARD_REF_TYPE = Symbol.for('react.forward_ref')
const CONTEXT_TYPE = Symbol.for('react.context')
const PROVIDER_TYPE = Symbol.for('react.provider')
const FRAGMENT_TYPE = Symbol.for('react.fragment')

function depsEqual(a: unknown[] | undefined, b: unknown[] | undefined): boolean {
  if (a === undefined || b === undefined || a.length !== b.length) return false
  for (let i = 0; i < a.length; i++) {
    if (!Object.is(a[i], b[i])) return false
  }
  return true
}

function flattenChildren(raw: unknown): ReactElement[] {
  const out: ReactElement[] = []
  const visit = (item: unknown) => {
    if (item == null || typeof item === 'boolean' || typeof item === 'string' || typeof item === 'number') {
      return
    }
    if (Array.isArray(item)) {
      for (const c of item) visit(c)
      return
    }
    if (typeof item === 'object' && 'type' in item) {
      out.push(item as ReactElement)
    }
  }
  visit(raw)
  return out
}

interface HostInstanceFactory {
  create(type: string, props: Record<string, unknown>): CSSVariableTarget
}

function createTestRenderer(factory: HostInstanceFactory) {
  let rootNode: MountedNode | null = null
  let currentElement: ReactElement | null = null
  let pendingPassiveSubscribes: Array<() => void> = []
  let pendingLayoutEffects: Array<() => void> = []
  let flushing = false

  function scheduleRerender(node: MountedNode): void {
    node.dirty = true
    if (!flushing && currentElement !== null) {
      flush()
    }
  }

  function runHooks<T>(node: MountedNode, fn: () => T): T {
    let idx = 0
    const prevDispatcher = REACT_INTERNALS.H

    const nextHook = (): HookState => {
      let h = node.hooks[idx]
      if (h === undefined) {
        h = { memoized: undefined }
        node.hooks[idx] = h
      }
      idx++
      return h
    }

    REACT_INTERNALS.H = {
      useContext: (ctx: { _currentValue?: unknown }) => {
        if (node.contextMap.has(ctx)) return node.contextMap.get(ctx)
        return ctx._currentValue
      },
      useRef: (init: unknown) => {
        const h = nextHook()
        if (h.memoized === undefined) h.memoized = { current: init }
        return h.memoized
      },
      useCallback: (cb: unknown, deps?: unknown[]) => {
        const h = nextHook()
        if (h.memoized === undefined || !depsEqual(h.deps, deps)) {
          h.memoized = cb
          h.deps = deps
        }
        return h.memoized
      },
      useMemo: (create: () => unknown, deps?: unknown[]) => {
        const h = nextHook()
        if (h.memoized === undefined || !depsEqual(h.deps, deps)) {
          h.memoized = create()
          h.deps = deps
        }
        return h.memoized
      },
      useReducer: (reducer: (s: unknown, a: unknown) => unknown, init: unknown) => {
        const h = nextHook()
        if (h.memoized === undefined) {
          const dispatch = (action: unknown) => {
            const state = h.memoized as { value: unknown; dispatch: (a: unknown) => void }
            const next = reducer(state.value, action)
            if (!Object.is(next, state.value)) {
              state.value = next
              scheduleRerender(node)
            }
          }
          h.memoized = { value: init, dispatch }
        }
        const entry = h.memoized as { value: unknown; dispatch: (a: unknown) => void }
        return [entry.value, entry.dispatch]
      },
      useLayoutEffect: (create: () => (() => void) | void, deps?: unknown[]) => {
        const h = nextHook()
        const shouldRun = h.memoized === undefined || deps === undefined || !depsEqual(h.deps, deps)
        h.memoized = true
        h.deps = deps
        if (shouldRun) {
          node.layoutEffects.push({ hook: h, create })
        }
      },
      useSyncExternalStore: (
        subscribe: (cb: () => void) => () => void,
        getSnapshot: () => unknown,
      ) => {
        const hookIndex = idx
        const h = nextHook()
        const value = getSnapshot()
        h.memoized = value

        const existing = node.storeSubs.get(hookIndex)
        if (existing === undefined) {
          const sub: StoreSub = { subscribe, getSnapshot, lastValue: value }
          node.storeSubs.set(hookIndex, sub)
          pendingPassiveSubscribes.push(() => {
            if (node.storeSubs.get(hookIndex) !== sub) return
            sub.unsub = sub.subscribe(() => {
              const nextVal = sub.getSnapshot()
              if (!Object.is(nextVal, sub.lastValue)) {
                sub.lastValue = nextVal
                scheduleRerender(node)
              }
            })
            // Re-check tear between render and passive subscribe (mirrors React).
            const checkVal = sub.getSnapshot()
            if (!Object.is(checkVal, sub.lastValue)) {
              sub.lastValue = checkVal
              scheduleRerender(node)
            }
          })
        } else {
          existing.lastValue = value
          existing.getSnapshot = getSnapshot
          if (existing.subscribe !== subscribe) {
            const oldUnsub = existing.unsub
            existing.subscribe = subscribe
            pendingPassiveSubscribes.push(() => {
              oldUnsub?.()
              if (node.storeSubs.get(hookIndex) !== existing) return
              existing.unsub = existing.subscribe(() => {
                const nextVal = existing.getSnapshot()
                if (!Object.is(nextVal, existing.lastValue)) {
                  existing.lastValue = nextVal
                  scheduleRerender(node)
                }
              })
            })
          }
        }
        return value
      },
    }

    try {
      return fn()
    } finally {
      REACT_INTERNALS.H = prevDispatcher
    }
  }

  function detachHostRef(node: MountedNode): void {
    const cleanup = node.refCleanup
    const prev = node.appliedRef
    node.refCleanup = undefined
    node.appliedRef = undefined
    if (cleanup !== undefined) {
      cleanup()
    } else if (typeof prev === 'function') {
      ;(prev as (x: unknown) => void)(null)
    } else if (prev && typeof prev === 'object' && 'current' in prev) {
      ;(prev as { current: unknown }).current = null
    }
  }

  function unmountNode(node: MountedNode): void {
    for (const child of node.children) unmountNode(child)
    detachHostRef(node)
    for (const hook of node.hooks) {
      hook.cleanup?.()
      hook.cleanup = undefined
    }
    for (const sub of node.storeSubs.values()) {
      sub.unsub?.()
    }
    node.storeSubs.clear()
  }

  function reconcile(
    prev: MountedNode | null,
    el: ReactElement,
    contextMap: Map<unknown, unknown>,
  ): MountedNode {
    const sameType = prev !== null && prev.type === el.type
    if (prev !== null && !sameType) {
      unmountNode(prev)
    }
    const node: MountedNode = sameType
      ? prev!
      : {
          type: el.type,
          props: {},
          hooks: [],
          layoutEffects: [],
          storeSubs: new Map(),
          children: [],
          dirty: true,
          contextMap,
        }

    const props = (el.props ?? {}) as Record<string, unknown>
    node.props = props
    node.contextMap = contextMap
    node.dirty = false
    node.layoutEffects = []

    const elType = el.type as unknown
    let nextChildElements: ReactElement[] = []
    let childContext = contextMap

    if (typeof elType === 'string') {
      const isNewHost = node.hostInstance === undefined
      if (isNewHost) {
        node.hostInstance = factory.create(elType, props)
      }
      nextChildElements = flattenChildren(props.children)
      const nextRef = props.ref
      if (isNewHost || nextRef !== node.appliedRef) {
        const instance = node.hostInstance!
        pendingLayoutEffects.push(() => {
          if (!isNewHost) detachHostRef(node)
          node.appliedRef = nextRef
          if (typeof nextRef === 'function') {
            const ret = (nextRef as (v: CSSVariableTarget) => (() => void) | void)(instance)
            node.refCleanup = typeof ret === 'function' ? ret : undefined
          } else if (nextRef && typeof nextRef === 'object' && 'current' in nextRef) {
            ;(nextRef as { current: unknown }).current = instance
          }
        })
      }
    } else if (elType === FRAGMENT_TYPE) {
      nextChildElements = flattenChildren(props.children)
    } else if (
      typeof elType === 'object' &&
      elType !== null &&
      '$$typeof' in elType &&
      ((elType as { $$typeof: symbol }).$$typeof === PROVIDER_TYPE ||
        (elType as { $$typeof: symbol }).$$typeof === CONTEXT_TYPE)
    ) {
      const ctxObj =
        (elType as { _context?: unknown })._context ?? elType
      childContext = new Map(contextMap)
      childContext.set(ctxObj, props.value)
      nextChildElements = flattenChildren(props.children)
    } else if (
      typeof elType === 'object' &&
      elType !== null &&
      '$$typeof' in elType &&
      (elType as { $$typeof: symbol }).$$typeof === FORWARD_REF_TYPE
    ) {
      const renderFn = (
        elType as unknown as { render: (p: Record<string, unknown>, r: unknown) => ReactNode }
      ).render
      const { ref, ...restProps } = props
      const rendered = runHooks(node, () => renderFn(restProps, ref ?? null))
      nextChildElements = flattenChildren(rendered)
    } else if (typeof elType === 'function') {
      const rendered = runHooks(node, () => (elType as (p: Record<string, unknown>) => ReactNode)(props))
      nextChildElements = flattenChildren(rendered)
    }

    const prevChildren = node.children
    const nextChildren: MountedNode[] = []
    for (let i = 0; i < nextChildElements.length; i++) {
      const prevChild = i < prevChildren.length ? prevChildren[i]! : null
      nextChildren.push(reconcile(prevChild, nextChildElements[i]!, childContext))
    }
    for (let i = nextChildElements.length; i < prevChildren.length; i++) {
      unmountNode(prevChildren[i]!)
    }
    node.children = nextChildren

    if (node.layoutEffects.length > 0) {
      const effects = [...node.layoutEffects]
      pendingLayoutEffects.push(() => {
        for (const eff of effects) {
          eff.hook.cleanup?.()
          const ret = eff.create()
          eff.hook.cleanup = typeof ret === 'function' ? ret : undefined
        }
      })
    }

    return node
  }

  function hasDirty(node: MountedNode | null): boolean {
    if (node === null) return false
    if (node.dirty) return true
    return node.children.some(hasDirty)
  }

  function flush(): void {
    if (currentElement === null) return
    flushing = true
    try {
      let guard = 0
      do {
        if (++guard > 25) throw new Error('Test renderer exceeded max synchronous commit passes')
        pendingLayoutEffects = []
        rootNode = reconcile(rootNode, currentElement, new Map())
        const layouts = pendingLayoutEffects
        pendingLayoutEffects = []
        for (const fn of layouts) fn()
      } while (hasDirty(rootNode))

      // Run passive effects (useSyncExternalStore subscriptions).
      const passives = pendingPassiveSubscribes
      pendingPassiveSubscribes = []
      for (const fn of passives) fn()

      if (hasDirty(rootNode)) {
        flushing = false
        flush()
      }
    } finally {
      flushing = false
    }
  }

  return {
    render(el: ReactElement) {
      currentElement = el
      flush()
    },
    unmount() {
      if (rootNode !== null) {
        unmountNode(rootNode)
        rootNode = null
      }
      currentElement = null
    },
  }
}

// ---------------------------------------------------------------------------
// Stateful native mock for `global.__nucRn`
// ---------------------------------------------------------------------------

interface MockNativeEnv {
  rootVars: Map<string, CSSVariableValue>
  nodeVars: Map<number, Map<string, CSSVariableValue>>
  wrapperToTag: WeakMap<object, { surfaceId: number; tag: number }>
  dark: boolean
  rootVersion: number
  treeVersion: number
  listenerActive: boolean
  listenerToggleLog: boolean[]
  lastGetVarArgs: unknown[][]
  emitNativeChange: (opts?: { root?: boolean; tree?: boolean }) => void
}

function installMockNative(): MockNativeEnv {
  const env: MockNativeEnv = {
    rootVars: new Map(),
    nodeVars: new Map(),
    wrapperToTag: new WeakMap(),
    dark: false,
    rootVersion: 1,
    treeVersion: 1,
    listenerActive: false,
    listenerToggleLog: [],
    lastGetVarArgs: [],
    emitNativeChange(opts) {
      if (opts?.root) env.rootVersion++
      if (opts?.tree) env.treeVersion++
      if (!env.listenerActive) return
      const cb = (globalThis as Record<string, unknown>).__nucRnValuesCallback as
        | ((r: number, t: number) => void)
        | undefined
      cb?.(env.rootVersion, env.treeVersion)
    },
  }

  const runtime: NucRnRuntime = {
    abiVersion: NUC_RN_JSI_ABI_VERSION,
    registerStyles: () => true,
    setNodeMeta: () => {},
    setRootClasses: () => {},
    setRootAttr: () => {},
    setRootVar: (name, value) => {
      if (value === null) env.rootVars.delete(name)
      else env.rootVars.set(name, value)
      return true
    },
    setEnvironment: (e) => {
      env.dark = e.colorScheme === 'dark'
    },
    setSafeAreaInsets: () => {},
    getMetrics: () => ({
      abiVersion: NUC_RN_JSI_ABI_VERSION,
      ruleCount: 0,
      surfaceCount: 0,
      nodeCount: 0,
      metaCount: 0,
      lastCommits: [],
    }),
    getVar: (name, targetOrTag?, surfaceId?) => {
      env.lastGetVarArgs.push([name, targetOrTag, surfaceId])
      if (targetOrTag === undefined) {
        return env.rootVars.get(name)
      }
      let tag: number | undefined
      if (typeof targetOrTag === 'number') {
        tag = targetOrTag
      } else if (typeof targetOrTag === 'object' && targetOrTag !== null) {
        tag = env.wrapperToTag.get(targetOrTag)?.tag
      }
      if (tag === undefined) return undefined
      const local = env.nodeVars.get(tag)
      if (local !== undefined && local.has(name)) {
        return local.get(name)
      }
      return env.rootVars.get(name)
    },
    isDark: () => env.dark,
    setValuesListenerActive: (active) => {
      env.listenerActive = active
      env.listenerToggleLog.push(active)
    },
    getValuesVersion: () => ({ root: env.rootVersion, tree: env.treeVersion }),
  }

  globalThis.__nucRn = runtime
  return env
}

function flushMicrotasks(): Promise<void> {
  return Promise.resolve().then(() => Promise.resolve())
}

function makeFabricHostInstance(
  env: MockNativeEnv,
  tag: number,
  surfaceId = 1,
): {
  instance: CSSVariableTarget
  stateNode: { node: object }
  replaceShadowNode: (newTag?: number) => object
} {
  const initialWrapper = { __shadowWrapper: true, tag, surfaceId }
  env.wrapperToTag.set(initialWrapper, { surfaceId, tag })
  const stateNode = { node: initialWrapper }
  const instance: CSSVariableTarget = {
    __nativeTag: tag,
    __internalInstanceHandle: { stateNode },
  }
  return {
    instance,
    stateNode,
    replaceShadowNode(newTag = tag) {
      const nextWrapper = { __shadowWrapper: true, tag: newTag, surfaceId }
      env.wrapperToTag.set(nextWrapper, { surfaceId, tag: newTag })
      stateNode.node = nextWrapper
      return nextWrapper
    },
  }
}

afterEach(() => {
  delete globalThis.__nucRn
  setScopeViewComponentForTests(undefined)
  resetValuesStateForTests()
  resetDocumentElementForTests()
  resetEnvironmentForTests()
  resetRegisteredStyles()
})

describe('getCSSVariable & subscribeCSSValues', () => {
  test('reads :root, Fabric ShadowNodeWrapper, __nativeTag, ScrollView ref, explicit surfaceId/tag, and handles unmounted/invalid', () => {
    const env = installMockNative()
    env.rootVars.set('--brand', '#5b8defff')
    env.rootVars.set('--gap', 16)
    env.rootVars.set('--font', '"Inter", sans-serif')
    env.nodeVars.set(42, new Map<string, CSSVariableValue>([['--brand', '#ff0000ff']]))
    env.nodeVars.set(77, new Map<string, CSSVariableValue>([['--gap', 24]]))
    env.nodeVars.set(88, new Map<string, CSSVariableValue>([['--brand', '#00ff00ff']]))

    // :root types.
    expect(getCSSVariable('--brand')).toBe('#5b8defff')
    expect(getCSSVariable('--gap')).toBe(16)
    expect(getCSSVariable('--font')).toBe('"Inter", sans-serif')
    expect(getCSSVariable('--unset')).toBeUndefined()
    expect(getCSSVariable('color')).toBeUndefined()

    // Fabric host instance with __internalInstanceHandle.stateNode.node (preferred path).
    const fabric = makeFabricHostInstance(env, 42, 11)
    expect(getCSSVariable('--brand', { current: fabric.instance })).toBe('#ff0000ff')
    expect(env.lastGetVarArgs[env.lastGetVarArgs.length - 1]).toEqual([
      '--brand',
      fabric.stateNode.node,
      undefined,
    ])

    // Zero ShadowNode retention: updating stateNode.node in-place reads the NEW wrapper immediately.
    const nextWrapper = fabric.replaceShadowNode(88)
    expect(getCSSVariable('--brand', { current: fabric.instance })).toBe('#00ff00ff')
    expect(env.lastGetVarArgs[env.lastGetVarArgs.length - 1]).toEqual([
      '--brand',
      nextWrapper,
      undefined,
    ])

    // Fallback: __nativeTag without ShadowNodeWrapper.
    expect(getCSSVariable('--gap', { __nativeTag: 77 })).toBe(24)

    // ScrollView wrapper via getNativeScrollRef().
    expect(
      getCSSVariable('--gap', {
        current: { getNativeScrollRef: () => ({ __nativeTag: 77 }) },
      }),
    ).toBe(24)

    // Explicit { surfaceId, tag }.
    expect(getCSSVariable('--gap', { surfaceId: 3, tag: 77 })).toBe(24)
    expect(env.lastGetVarArgs[env.lastGetVarArgs.length - 1]).toEqual(['--gap', 77, 3])

    // Unmounted ref / null returns undefined.
    expect(getCSSVariable('--brand', { current: null })).toBeUndefined()
    expect(getCSSVariable('--brand', null)).toBeUndefined()
  })

  test('subscribeCSSValues coalesces notifications, ignores pure tree commits, toggles native listener, and fires on sheet/documentElement updates', async () => {
    const env = installMockNative()
    let calls = 0
    const unsub = subscribeCSSValues(() => calls++)

    expect(env.listenerActive).toBe(true)
    expect(env.listenerToggleLog).toEqual([true])

    // Multiple root changes in one turn coalesce into 1 microtask call.
    documentElement.classList.add('dark')
    documentElement.setAttribute('data-theme', 'ocean')
    env.emitNativeChange({ root: true })
    env.emitNativeChange({ root: true })
    expect(calls).toBe(0)
    await flushMicrotasks()
    expect(calls).toBe(1)

    // Pure tree commit MUST NOT wake root subscribers.
    env.emitNativeChange({ tree: true })
    await flushMicrotasks()
    expect(calls).toBe(1)

    // Stylesheet hot-reload notifies root subscribers.
    registerStyles(new Uint8Array([1, 2, 3]))
    await flushMicrotasks()
    expect(calls).toBe(2)

    registerEncodedStyles('AQID')
    await flushMicrotasks()
    expect(calls).toBe(3)

    // Unsubscribing last listener deactivates native CallInvoker delivery.
    unsub()
    expect(env.listenerActive).toBe(false)
    expect(env.listenerToggleLog).toEqual([true, false])
  })
})

describe('useCSSVariable, <CSSScope>, and useColorScheme', () => {
  test('useCSSVariable on :root re-renders ONLY when its watched variable changes (0 extra renders)', async () => {
    const env = installMockNative()
    env.rootVars.set('--brand', '#112233ff')
    env.rootVars.set('--other', 10)

    let renders = 0
    let observed: CSSVariableValue
    function Probe() {
      renders++
      observed = useCSSVariable('--brand')
      return null
    }

    const renderer = createTestRenderer({ create: () => ({ __nativeTag: 1 }) })
    renderer.render(createElement(Probe))
    expect(renders).toBe(1)
    expect(observed).toBe('#112233ff')

    // Changing an unrelated variable -> 0 extra renders!
    env.rootVars.set('--other', 20)
    env.emitNativeChange({ root: true })
    await flushMicrotasks()
    expect(renders).toBe(1)

    // Pure tree commit -> 0 extra renders!
    env.emitNativeChange({ tree: true })
    await flushMicrotasks()
    expect(renders).toBe(1)

    // Changing watched --brand -> exactly +1 render!
    env.rootVars.set('--brand', '#445566ff')
    env.emitNativeChange({ root: true })
    await flushMicrotasks()
    expect(renders).toBe(2)
    expect(observed).toBe('#445566ff')

    renderer.unmount()
    expect(env.listenerActive).toBe(false)
  })

  test('<CSSScope> supports joint mount, nested scopes, late children (0 extra renders), ref swap without flap, and unmount cleanup', async () => {
    const env = installMockNative()
    setScopeViewComponentForTests('MockView')
    env.rootVars.set('--brand', '#000000ff')

    let nextTag = 100
    const createdByTag = new Map<number, ReturnType<typeof makeFabricHostInstance>>()
    const renderer = createTestRenderer({
      create: (_type, props) => {
        const tag = typeof props['data-tag'] === 'number' ? props['data-tag'] : ++nextTag
        const fabric = makeFabricHostInstance(env, tag)
        createdByTag.set(tag, fabric)
        return fabric.instance
      },
    })

    // Tag 201 overrides --brand; tag 202 overrides --brand further.
    env.nodeVars.set(201, new Map<string, CSSVariableValue>([['--brand', '#1111ffff']]))
    env.nodeVars.set(202, new Map<string, CSSVariableValue>([['--brand', '#ff1111ff']]))

    let outerObserved: CSSVariableValue
    let innerObserved: CSSVariableValue
    let outerRenders = 0
    let lateRenders = 0
    let lateObserved: CSSVariableValue

    function OuterReader() {
      outerRenders++
      outerObserved = useCSSVariable('--brand')
      return null
    }
    function InnerReader() {
      innerObserved = useCSSVariable('--brand')
      return null
    }
    function LateChild() {
      lateRenders++
      lateObserved = useCSSVariable('--brand')
      return null
    }

    const userRefA: { current: CSSVariableTarget | null } = { current: null }
    const userRefB: { current: CSSVariableTarget | null } = { current: null }

    // Joint mount of nested scopes + readers.
    renderer.render(
      createElement(
        CSSScope,
        { 'data-tag': 201, ref: userRefA },
        createElement(OuterReader),
        createElement(
          CSSScope,
          { 'data-tag': 202 },
          createElement(InnerReader),
        ),
      ),
    )

    // Synchronous layout effect ensures scoped values are settled before first paint.
    expect(outerObserved).toBe('#1111ffff')
    expect(innerObserved).toBe('#ff1111ff')
    expect(userRefA.current).toBe(createdByTag.get(201)!.instance)

    // Swap external ref prop while scope stays mounted -> userRefA detached, userRefB attached,
    // no spurious flapping of scope target.
    const rendersBeforeSwap = outerRenders
    renderer.render(
      createElement(
        CSSScope,
        { 'data-tag': 201, ref: userRefB },
        createElement(OuterReader),
        createElement(LateChild),
      ),
    )
    expect(userRefA.current).toBeNull()
    expect(userRefB.current).toBe(createdByTag.get(201)!.instance)
    // Late child mounted inside an already-mounted scope reads exact value in 1 render (0 extra!).
    expect(lateRenders).toBe(1)
    expect(lateObserved).toBe('#1111ffff')
    expect(outerRenders).toBe(rendersBeforeSwap + 1)

    // Updating scoped variable notifies via treeVersion without waking unrelated readers.
    env.nodeVars.get(201)!.set('--brand', '#22cc44ff')
    env.emitNativeChange({ tree: true })
    await flushMicrotasks()
    expect(outerObserved).toBe('#22cc44ff')
    expect(lateObserved).toBe('#22cc44ff')

    renderer.unmount()
    expect(userRefB.current).toBeNull()
  })

  test('useCSSVariable(name, ref) transitions from undefined to mounted value and updates targetedly', async () => {
    const env = installMockNative()
    env.nodeVars.set(301, new Map<string, CSSVariableValue>([['--local', 42], ['--other', 1]]))

    const cardRef: { current: CSSVariableTarget | null } = { current: null }
    let renders = 0
    let observed: CSSVariableValue

    function CardProbe() {
      renders++
      observed = useCSSVariable('--local', cardRef as CSSVariableRef)
      return createElement('MockCard', { ref: cardRef })
    }

    const fabric = makeFabricHostInstance(env, 301)
    const renderer = createTestRenderer({ create: () => fabric.instance })

    renderer.render(createElement(CardProbe))
    // Before host ref attached on first render -> undefined, then layout effect updates synchronously to 42.
    expect(observed).toBe(42)
    const settledRenders = renders

    // Changing unrelated variable on node 301 -> 0 extra renders.
    env.nodeVars.get(301)!.set('--other', 2)
    env.emitNativeChange({ tree: true })
    await flushMicrotasks()
    expect(renders).toBe(settledRenders)

    // Changing --local -> +1 render.
    env.nodeVars.get(301)!.set('--local', 99)
    env.emitNativeChange({ tree: true })
    await flushMicrotasks()
    expect(observed).toBe(99)
    expect(renders).toBe(settledRenders + 1)

    renderer.unmount()
  })

  test('useColorScheme reflects isDark() and reacts to Appearance changes', async () => {
    const env = installMockNative()
    let schemeListener: ((p: { colorScheme?: string | null }) => void) | undefined
    const host: EnvironmentHost = {
      Appearance: {
        getColorScheme: () => 'light',
        addChangeListener: (fn) => {
          schemeListener = fn
          return { remove: () => {} }
        },
      },
      Dimensions: {
        get: () => ({ width: 390, height: 844, scale: 3, fontScale: 1 }),
      },
    }
    connectEnvironment(host)

    let renders = 0
    let observed = 'light' as 'light' | 'dark'
    function SchemeProbe() {
      renders++
      observed = useColorScheme()
      return null
    }

    const renderer = createTestRenderer({ create: () => ({ __nativeTag: 1 }) })
    renderer.render(createElement(SchemeProbe))
    expect(observed).toBe('light')
    expect(renders).toBe(1)

    // Unrelated root variable change -> 0 extra renders for useColorScheme!
    env.rootVars.set('--brand', '#123456ff')
    env.emitNativeChange({ root: true })
    await flushMicrotasks()
    expect(renders).toBe(1)

    // Appearance switch to dark -> updates to 'dark' with +1 render.
    schemeListener?.({ colorScheme: 'dark' })
    await flushMicrotasks()
    expect(observed).toBe('dark')
    expect(renders).toBe(2)

    // Manual setColorScheme('light') overrides OS 'dark' -> +1 render.
    setColorScheme('light')
    await flushMicrotasks()
    expect(getColorSchemePreference()).toBe('light')
    expect(observed).toBe('light')
    expect(renders).toBe(3)

    // Repeating same override -> 0 extra renders.
    setColorScheme('light')
    await flushMicrotasks()
    expect(renders).toBe(3)

    // OS change while override active -> 0 extra renders.
    schemeListener?.({ colorScheme: 'dark' })
    await flushMicrotasks()
    expect(observed).toBe('light')
    expect(renders).toBe(3)

    // Returning to 'system' -> restores OS 'dark' with +1 render.
    setColorScheme('system')
    await flushMicrotasks()
    expect(getColorSchemePreference()).toBe('system')
    expect(observed).toBe('dark')
    expect(renders).toBe(4)

    renderer.unmount()
  })

  test('subscribeCSSValues does not fire twice when native CallInvoker echoes the same rootVersion (M4)', async () => {
    const env = installMockNative()
    // Simulate real native behavior: setRootClasses increments rootVersion and schedules async native callback.
    const runtime = globalThis.__nucRn!
    const origSetRootClasses = runtime.setRootClasses
    runtime.setRootClasses = (classes: string) => {
      origSetRootClasses?.(classes)
      env.rootVersion++
      const ver = env.rootVersion
      const treeVer = env.treeVersion
      setTimeout(() => {
        const cb = (globalThis as Record<string, unknown>).__nucRnValuesCallback as
          | ((r: number, t: number) => void)
          | undefined
        cb?.(ver, treeVer)
      }, 0)
    }

    let calls = 0
    const unsub = subscribeCSSValues(() => calls++)

    documentElement.classList.add('dark')
    await flushMicrotasks()
    expect(calls).toBe(1)

    // Let the echoed native callback fire on the next timer tick: must be deduplicated.
    await new Promise((r) => setTimeout(r, 10))
    await flushMicrotasks()
    expect(calls).toBe(1)

    // A genuinely new native-only rootVersion increment still fires.
    env.emitNativeChange({ root: true })
    await flushMicrotasks()
    expect(calls).toBe(2)

    unsub()
  })
})
