import { afterEach, describe, expect, test } from 'bun:test'
import { spawnSync } from 'node:child_process'
import { cpSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, symlinkSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import React, { createElement, forwardRef, type ReactElement } from 'react'
import * as nativeExports from '../src/index.ts'
import * as webExports from '../web/index.js'
import * as webBootstrap from '../web/bootstrap.js'
import * as webSheet from '../web/sheet.js'
import * as webJsxRuntime from '../web/jsx-runtime.js'
import * as webJsxDevRuntime from '../web/jsx-dev-runtime.js'

const packageRoot = resolve(import.meta.dir, '..')

// ---------------------------------------------------------------------------
// Mock DOM helpers (zero external DOM library dependencies).
// ---------------------------------------------------------------------------

interface MockDomElement {
  classList: {
    add(...names: string[]): void
    remove(...names: string[]): void
    toggle(name: string, force?: boolean): boolean
    contains(name: string): boolean
    replace(name: string, next: string): boolean
    readonly length: number
    item(index: number): string | null
    toString(): string
  }
  style: {
    colorScheme: string
    setProperty(name: string, value: string | null): void
    removeProperty(name: string): string
    getPropertyValue(name: string): string
  }
  className: string
  dir: string
  setAttribute(name: string, value: string): void
  getAttribute(name: string): string | null
  removeAttribute(name: string): void
  hasAttribute(name: string): boolean
  toggleAttribute(name: string, force?: boolean): boolean
  _computed: Map<string, string>
  _fontSize: string
}

function createMockElement(initialComputed: Record<string, string> = {}, fontSize = '16px'): MockDomElement {
  let classes: string[] = []
  const attrs = new Map<string, string>()
  const inline = new Map<string, string>()
  const computed = new Map<string, string>(Object.entries(initialComputed))

  const el: MockDomElement = {
    _computed: computed,
    _fontSize: fontSize,
    classList: {
      add(...names: string[]) {
        for (const n of names) {
          if (!classes.includes(n)) classes.push(n)
        }
      },
      remove(...names: string[]) {
        const gone = new Set(names)
        classes = classes.filter((c) => !gone.has(c))
      },
      toggle(name: string, force?: boolean) {
        const on = force ?? !classes.includes(name)
        if (on) {
          if (!classes.includes(name)) classes.push(name)
        } else {
          classes = classes.filter((c) => c !== name)
        }
        return on
      },
      contains(name: string) {
        return classes.includes(name)
      },
      replace(name: string, next: string) {
        const idx = classes.indexOf(name)
        if (idx < 0) return false
        classes[idx] = next
        return true
      },
      get length() {
        return classes.length
      },
      item(index: number) {
        return classes[index] ?? null
      },
      toString() {
        return classes.join(' ')
      },
    },
    style: {
      get colorScheme() {
        return inline.get('color-scheme') ?? ''
      },
      set colorScheme(val: string) {
        if (!val) inline.delete('color-scheme')
        else inline.set('color-scheme', val)
      },
      setProperty(name: string, value: string | null) {
        if (value == null || value === '') {
          inline.delete(name)
        } else {
          inline.set(name, value)
        }
      },
      removeProperty(name: string) {
        const prev = inline.get(name) ?? ''
        inline.delete(name)
        return prev
      },
      getPropertyValue(name: string) {
        return inline.get(name) ?? ''
      },
    },
    get className() {
      return classes.join(' ')
    },
    set className(val: string) {
      classes = [...new Set(val.split(/\s+/).filter(Boolean))]
    },
    get dir() {
      return attrs.get('dir') ?? ''
    },
    set dir(val: string) {
      attrs.set('dir', val)
    },
    setAttribute(name: string, value: string) {
      attrs.set(name.toLowerCase(), value)
    },
    getAttribute(name: string) {
      return attrs.get(name.toLowerCase()) ?? null
    },
    removeAttribute(name: string) {
      attrs.delete(name.toLowerCase())
    },
    hasAttribute(name: string) {
      return attrs.has(name.toLowerCase())
    },
    toggleAttribute(name: string, force?: boolean) {
      const key = name.toLowerCase()
      const on = force ?? !attrs.has(key)
      if (on && !attrs.has(key)) attrs.set(key, '')
      if (!on) attrs.delete(key)
      return on
    },
  }
  return el
}

interface MockDomEnv {
  docEl: MockDomElement
  setDark(dark: boolean): void
  triggerResize(): void
  triggerMutation(target: object): void
  activeObserverCount(): number
  resizeListenerCount(): number
  mediaListenerCount(): number
  cleanup(): void
}

function installMockDom(rootComputed: Record<string, string> = {}, rootFontSize = '16px'): MockDomEnv {
  const g = globalThis as Record<string, unknown>
  const prevDoc = g.document
  const prevWin = g.window
  const prevMO = g.MutationObserver

  const docEl = createMockElement(rootComputed, rootFontSize)
  let darkMode = false
  const mediaListeners = new Set<() => void>()
  const resizeListeners = new Set<() => void>()
  const observers = new Set<{ target?: object; cb: () => void }>()

  class MockMutationObserver {
    private entry: { target?: object; cb: () => void }
    constructor(cb: () => void) {
      this.entry = { cb }
    }
    observe(target: object) {
      this.entry.target = target
      observers.add(this.entry)
    }
    disconnect() {
      observers.delete(this.entry)
    }
  }

  g.MutationObserver = MockMutationObserver
  g.document = { documentElement: docEl }
  g.window = {
    getComputedStyle(el: MockDomElement) {
      return {
        fontSize: el._fontSize,
        getPropertyValue(name: string) {
          return el._computed.get(name) ?? el.style.getPropertyValue(name) ?? ''
        },
      }
    },
    matchMedia(_query: string) {
      return {
        get matches() {
          return darkMode
        },
        addEventListener(type: string, cb: () => void) {
          if (type === 'change') mediaListeners.add(cb)
        },
        removeEventListener(type: string, cb: () => void) {
          if (type === 'change') mediaListeners.delete(cb)
        },
      }
    },
    addEventListener(type: string, cb: () => void) {
      if (type === 'resize') resizeListeners.add(cb)
    },
    removeEventListener(type: string, cb: () => void) {
      if (type === 'resize') resizeListeners.delete(cb)
    },
  }

  return {
    docEl,
    setDark(dark: boolean) {
      darkMode = dark
      for (const cb of [...mediaListeners]) cb()
    },
    triggerResize() {
      for (const cb of [...resizeListeners]) cb()
    },
    triggerMutation(target: object) {
      for (const obs of [...observers]) {
        if (obs.target === target) obs.cb()
      }
    },
    activeObserverCount: () => observers.size,
    resizeListenerCount: () => resizeListeners.size,
    mediaListenerCount: () => mediaListeners.size,
    cleanup() {
      if (prevDoc === undefined) delete g.document
      else g.document = prevDoc
      if (prevWin === undefined) delete g.window
      else g.window = prevWin
      if (prevMO === undefined) delete g.MutationObserver
      else g.MutationObserver = prevMO
    },
  }
}

// ---------------------------------------------------------------------------
// Minimal synchronous React 19 test harness (supports SSR & client modes).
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
  effects: Array<{ hook: HookState; create: () => (() => void) | void }>
  storeSubs: Map<number, StoreSub>
  children: MountedNode[]
  hostElement?: MockDomElement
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
    if (typeof item === 'object' && 'type' in (item as Record<string, unknown>)) {
      out.push(item as ReactElement)
    }
  }
  visit(raw)
  return out
}

function createWebHarness(options: { ssr?: boolean } = {}) {
  const isSsr = options.ssr === true
  let rootNode: MountedNode | null = null
  const renderedDivs: Array<{ props: Record<string, unknown>; el: MockDomElement }> = []

  const scheduleRerender = (node: MountedNode) => {
    node.dirty = true
    flushUpdates()
  }

  const renderNode = (
    element: ReactElement,
    existing: MountedNode | undefined,
    contextMap: Map<unknown, unknown>,
  ): MountedNode => {
    const props = (element.props ?? {}) as Record<string, unknown>
    const node: MountedNode =
      existing && existing.type === element.type
        ? existing
        : {
            type: element.type,
            props,
            hooks: [],
            effects: [],
            storeSubs: new Map(),
            children: [],
            dirty: false,
            contextMap,
          }
    node.props = props
    node.contextMap = contextMap
    node.dirty = false
    node.effects = []

    const typeObj = element.type as { $$typeof?: symbol; render?: Function; _context?: unknown }

    if ((element.type as unknown) === FRAGMENT_TYPE) {
      reconcileChildren(node, flattenChildren(props.children), contextMap)
      return node
    }

    if (typeof element.type === 'object' && element.type !== null && (typeObj.$$typeof === PROVIDER_TYPE || typeObj.$$typeof === CONTEXT_TYPE)) {
      const ctx = typeObj.$$typeof === PROVIDER_TYPE ? typeObj._context : element.type
      const nextCtx = new Map(contextMap)
      nextCtx.set(ctx, props.value)
      reconcileChildren(node, flattenChildren(props.children), nextCtx)
      return node
    }

    if (typeof element.type === 'string') {
      if (!isSsr && node.hostElement === undefined) {
        const computed: Record<string, string> = {}
        const style = props.style as Record<string, unknown> | undefined
        if (style && typeof style === 'object') {
          for (const [k, v] of Object.entries(style)) {
            if (k.startsWith('--') && (typeof v === 'string' || typeof v === 'number')) {
              computed[k] = String(v)
            }
          }
        }
        node.hostElement = createMockElement(computed)
        renderedDivs.push({ props, el: node.hostElement })
      }
      reconcileChildren(node, flattenChildren(props.children), contextMap)
      if (!isSsr && node.hostElement !== undefined) {
        const nextRef = props.ref
        if (nextRef !== node.appliedRef) {
          if (node.refCleanup) node.refCleanup()
          else if (typeof node.appliedRef === 'function') (node.appliedRef as Function)(null)
          else if (node.appliedRef && typeof node.appliedRef === 'object') {
            ;(node.appliedRef as { current: unknown }).current = null
          }
          node.appliedRef = nextRef
          node.refCleanup = undefined
          if (typeof nextRef === 'function') {
            const ret = (nextRef as Function)(node.hostElement)
            if (typeof ret === 'function') node.refCleanup = ret as () => void
          } else if (nextRef && typeof nextRef === 'object') {
            ;(nextRef as { current: unknown }).current = node.hostElement
          }
        }
      }
      return node
    }

    let hookIndex = 0
    const nextHook = (init?: () => unknown): HookState => {
      const idx = hookIndex++
      let h = node.hooks[idx]
      if (!h) {
        h = { memoized: init ? init() : undefined }
        node.hooks[idx] = h
      }
      return h
    }

    const recordEffect = (create: () => (() => void) | void, deps?: unknown[]) => {
      const h = nextHook()
      if (isSsr) return
      if (deps === undefined || h.deps === undefined || !depsEqual(h.deps, deps)) {
        h.deps = deps
        node.effects.push({ hook: h, create })
      }
    }

    const dispatcher: Record<string, unknown> = {
      useContext: (ctx: { _currentValue?: unknown }) =>
        contextMap.has(ctx) ? contextMap.get(ctx) : ctx._currentValue,
      useRef: (initial: unknown) => nextHook(() => ({ current: initial })).memoized,
      useCallback: (fn: unknown, deps: unknown[]) => {
        const h = nextHook()
        if (!depsEqual(h.deps, deps)) {
          h.memoized = fn
          h.deps = deps
        }
        return h.memoized
      },
      useReducer: (reducer: (s: unknown, a: unknown) => unknown, init: unknown) => {
        const h = nextHook(() => init)
        const dispatch = (action: unknown) => {
          const next = reducer(h.memoized, action)
          if (!Object.is(next, h.memoized)) {
            h.memoized = next
            scheduleRerender(node)
          }
        }
        return [h.memoized, dispatch]
      },
      useLayoutEffect: (create: () => (() => void) | void, deps?: unknown[]) => {
        if (isSsr) {
          throw new Error('useLayoutEffect must not be called during SSR')
        }
        recordEffect(create, deps)
      },
      useEffect: recordEffect,
      useSyncExternalStore: (
        subscribe: (cb: () => void) => () => void,
        getSnapshot: () => unknown,
        getServerSnapshot?: () => unknown,
      ) => {
        const idx = hookIndex
        const h = nextHook()
        const value = isSsr && getServerSnapshot ? getServerSnapshot() : getSnapshot()
        h.memoized = value
        if (!isSsr) {
          const existingSub = node.storeSubs.get(idx)
          if (!existingSub || existingSub.subscribe !== subscribe) {
            existingSub?.unsub?.()
            const sub: StoreSub = {
              subscribe,
              getSnapshot,
              lastValue: value,
            }
            sub.unsub = subscribe(() => {
              const nextVal = sub.getSnapshot()
              if (!Object.is(nextVal, sub.lastValue)) {
                sub.lastValue = nextVal
                scheduleRerender(node)
              }
            })
            node.storeSubs.set(idx, sub)
          } else {
            existingSub.getSnapshot = getSnapshot
            existingSub.lastValue = value
          }
        }
        return value
      },
    }

    const prevH = REACT_INTERNALS.H
    REACT_INTERNALS.H = dispatcher
    let rendered: unknown
    try {
      if (typeof element.type === 'function') {
        rendered = (element.type as Function)(props)
      } else if (typeObj?.$$typeof === FORWARD_REF_TYPE && typeof typeObj.render === 'function') {
        const { ref, ...rest } = props
        rendered = typeObj.render(rest, ref ?? null)
      }
    } finally {
      REACT_INTERNALS.H = prevH
    }

    reconcileChildren(node, flattenChildren(rendered), contextMap)
    for (const eff of node.effects) {
      eff.hook.cleanup?.()
      const cleanup = eff.create()
      eff.hook.cleanup = typeof cleanup === 'function' ? cleanup : undefined
    }
    return node
  }

  const reconcileChildren = (
    parent: MountedNode,
    nextElements: ReactElement[],
    contextMap: Map<unknown, unknown>,
  ) => {
    const nextNodes: MountedNode[] = []
    for (let i = 0; i < nextElements.length; i++) {
      const el = nextElements[i]!
      const prev = parent.children[i]
      if (prev && prev.type !== el.type) unmountNode(prev)
      nextNodes.push(renderNode(el, prev, contextMap))
    }
    for (let i = nextElements.length; i < parent.children.length; i++) {
      unmountNode(parent.children[i]!)
    }
    parent.children = nextNodes
  }

  const unmountNode = (node: MountedNode) => {
    for (const c of node.children) unmountNode(c)
    if (node.refCleanup) node.refCleanup()
    else if (typeof node.appliedRef === 'function') (node.appliedRef as Function)(null)
    else if (node.appliedRef && typeof node.appliedRef === 'object') {
      ;(node.appliedRef as { current: unknown }).current = null
    }
    for (const sub of node.storeSubs.values()) sub.unsub?.()
    node.storeSubs.clear()
    for (const h of node.hooks) h.cleanup?.()
  }

  const flushUpdates = () => {
    const visit = (node: MountedNode) => {
      if (node.dirty) {
        renderNode(createElement(node.type as never, node.props), node, node.contextMap)
        return
      }
      for (const c of node.children) visit(c)
    }
    if (rootNode) visit(rootNode)
  }

  return {
    mount(el: ReactElement) {
      rootNode = renderNode(el, rootNode ?? undefined, new Map())
      flushUpdates()
    },
    unmount() {
      if (rootNode) {
        unmountNode(rootNode)
        rootNode = null
      }
    },
    renderedDivs,
  }
}

let activeDom: MockDomEnv | undefined
const tempDirs: string[] = []

afterEach(() => {
  webExports.setColorScheme?.('system')
  activeDom?.cleanup()
  activeDom = undefined
  for (const dir of tempDirs.splice(0)) {
    rmSync(dir, { recursive: true, force: true })
  }
})

describe('@nucss/rn-lite/web pass-through', () => {
  test('1:1 export parity with packages/rn-lite/src/index.ts', () => {
    const nativeKeys = Object.keys(nativeExports).sort()
    const webKeys = Object.keys(webExports).sort()
    expect(webKeys).toEqual(nativeKeys)
    expect(webKeys.length).toBeGreaterThanOrEqual(40)
  })

  test('web/** is pure ESM .js + .d.ts with zero value imports from src/, react-native, react-native-web, or @nucss/nitro-ui and zero bridge tokens', () => {
    const webDir = join(packageRoot, 'web')
    const allFiles = readdirSync(webDir).sort()
    expect(allFiles).toEqual([
      'bootstrap.d.ts',
      'bootstrap.js',
      'index.d.ts',
      'index.js',
      'jsx-dev-runtime.d.ts',
      'jsx-dev-runtime.js',
      'jsx-runtime.d.ts',
      'jsx-runtime.js',
      'sheet.d.ts',
      'sheet.js',
    ])
    for (const file of allFiles) {
      const content = readFileSync(join(webDir, file), 'utf8')
      expect(content).not.toMatch(/\bbridge\b/i)
      expect(content).not.toMatch(/['"]@nucss\/(?:core|layout|nitro-ui)/)
      expect(content).not.toMatch(/^\s*import\s+(?!type\b).*['"]\.\.\/src\//m)
      expect(content).not.toMatch(/^\s*import\s+(?!type\b).*['"]react-native(?:-web)?['"]/m)
    }
    const sharedWebDir = resolve(packageRoot, '../rn-shared/web')
    for (const file of readdirSync(sharedWebDir).sort()) {
      const content = readFileSync(join(sharedWebDir, file), 'utf8')
      expect(content).not.toMatch(/\bbridge\b/i)
      expect(content).not.toMatch(/['"]@nucss\/(?:core|layout|nitro-ui)/)
      expect(content).not.toMatch(/^\s*import\s+(?!type\b).*['"]\.\.\/src\//m)
      expect(content).not.toMatch(/^\s*import\s+(?!type\b).*['"]react-native(?:-web)?['"]/m)
    }
  })

  test('stock Node.js imports @nucss/rn-lite and @nucss/rn-lite/web/jsx-runtime directly from physical node_modules/ (M1)', () => {
    const projectDir = mkdtempSync(join(tmpdir(), 'nucss-rn-lite-web-nm-'))
    tempDirs.push(projectDir)

    const sharedRoot = resolve(packageRoot, '../rn-shared')
    const sharedDir = join(projectDir, 'node_modules/@nucss/rn-shared')
    mkdirSync(join(sharedDir, 'web'), { recursive: true })
    cpSync(resolve(sharedRoot, 'package.json'), join(sharedDir, 'package.json'))
    for (const f of readdirSync(resolve(sharedRoot, 'web'))) {
      cpSync(resolve(sharedRoot, 'web', f), join(sharedDir, 'web', f))
    }

    const pkgDir = join(projectDir, 'node_modules/@nucss/rn-lite')
    mkdirSync(join(pkgDir, 'web'), { recursive: true })
    cpSync(resolve(packageRoot, 'package.json'), join(pkgDir, 'package.json'))
    for (const f of readdirSync(resolve(packageRoot, 'web'))) {
      cpSync(resolve(packageRoot, 'web', f), join(pkgDir, 'web', f))
    }
    symlinkSync(resolve(packageRoot, 'node_modules/react'), join(projectDir, 'node_modules/react'))

    const script = `
      (async () => {
        const mod = await import('@nucss/rn-lite');
        const jsxRt = await import('@nucss/rn-lite/web/jsx-runtime');
        const jsxDevRt = await import('@nucss/rn-lite/web/jsx-dev-runtime');
        const defaultJsxRt = await import('@nucss/rn-lite/jsx-runtime');
        const boot = await import('@nucss/rn-lite/bootstrap');
        const sheet = await import('@nucss/rn-lite/sheet');
        const FakeCard = () => null;
        const FakeRnwTarget = () => null;
        mod.registerCssTarget(FakeRnwTarget);
        const cardEl = jsxRt.jsx(FakeCard, { className: 'card p-4', style: { color: 'red' }, 'data-state': 'open' });
        const targetEl = jsxRt.jsx(FakeRnwTarget, { className: 'p-4 bg-red-500', 'data-state': 'open' });
        const divEl = jsxRt.jsx('div', { className: 'p-4', 'data-state': 'open' });
        console.log(JSON.stringify({
          exportCount: Object.keys(mod).length,
          sameJsxRt: jsxRt.jsx === defaultJsxRt.jsx,
          hasJsxDev: typeof jsxDevRt.jsxDEV === 'function',
          bootFalse: boot.bootstrapRnLite() === false,
          sheetFalse: sheet.registerEncodedStyles('SGVsbG8=') === false,
          cardUntouched: !Array.isArray(cardEl.props.style) && cardEl.props.style.color === 'red' && cardEl.props.dataSet === undefined,
          targetHasCss: targetEl.props.style?.$$css === true && targetEl.props.style['$$nuc:p-4'] === 'p-4',
          targetDataSet: targetEl.props.dataSet,
          divUntouched: divEl.props.style === undefined && divEl.props.dataSet === undefined,
        }));
      })().catch((err) => { console.error(err); process.exit(1); });
    `
    const run = spawnSync('node', ['-e', script], { cwd: projectDir, encoding: 'utf8' })
    expect(run.status, run.stderr).toBe(0)
    expect(JSON.parse(run.stdout.trim())).toEqual({
      exportCount: Object.keys(nativeExports).length,
      sameJsxRt: true,
      hasJsxDev: true,
      bootFalse: true,
      sheetFalse: true,
      cardUntouched: true,
      targetHasCss: true,
      targetDataSet: { state: 'open' },
      divUntouched: true,
    })
  })

  test('web/jsx-runtime leaves DOM and custom user components untouched and adapts only RNW host and registered targets (N2)', () => {
    const onTransitionEnd = () => {}
    const onAnimationEnd = () => {}
    const props = {
      className: 'flex p-4 dark:bg-zinc-900',
      'data-state': 'open',
      'aria-disabled': true,
      dir: 'rtl',
      role: 'button',
      style: { '--accent': '#0a84ff', opacity: 0.9 },
      onTransitionEnd,
      onAnimationEnd,
    }

    // String DOM elements pass through completely untouched.
    const el = webJsxRuntime.jsx('div', props) as ReactElement<Record<string, unknown>>
    expect(el.props.className).toBe('flex p-4 dark:bg-zinc-900')
    expect(el.props['data-state']).toBe('open')
    expect(el.props['aria-disabled']).toBe(true)
    expect(el.props.dir).toBe('rtl')
    expect(el.props.role).toBe('button')
    expect(el.props.style).toEqual({ '--accent': '#0a84ff', opacity: 0.9 })
    expect('dataSet' in el.props).toBe(false)
    expect(el.props.onTransitionEnd).toBe(onTransitionEnd)
    expect(el.props.onAnimationEnd).toBe(onAnimationEnd)
    expect('__nucAttrs' in el.props).toBe(false)
    expect('__nucVars' in el.props).toBe(false)
    expect('__nucInlineFlags' in el.props).toBe(false)
    expect('__nucInlineKeys' in el.props).toBe(false)

    const devEl = webJsxDevRuntime.jsxDEV('div', props, undefined, false) as ReactElement<Record<string, unknown>>
    expect(devEl.props.className).toBe('flex p-4 dark:bg-zinc-900')
    expect('dataSet' in devEl.props).toBe(false)
    expect('__nucAttrs' in devEl.props).toBe(false)
    expect('__nucVars' in devEl.props).toBe(false)

    // Fragment passes through untouched.
    const fragEl = webJsxRuntime.jsx(webJsxRuntime.Fragment, { children: null }) as ReactElement<Record<string, unknown>>
    expect(fragEl.type).toBe(webJsxRuntime.Fragment)

    // Custom user DOM components (function Card, forwardRef Card, { ...style } spread, CSSScope)
    // MUST receive untouched className, plain object style, and raw data-* (NO $$css array, NO dataSet).
    function Card(p: { className?: string; style?: Record<string, unknown>; 'data-state'?: string }) {
      return createElement('div', { className: p.className, style: { ...p.style, margin: 0 } })
    }
    const cardEl = webJsxRuntime.jsx(Card, {
      className: 'card p-4',
      style: { color: 'red' },
      'data-state': 'open',
    }) as ReactElement<Record<string, unknown>>
    expect(cardEl.props.className).toBe('card p-4')
    expect(cardEl.props.style).toEqual({ color: 'red' })
    expect(Array.isArray(cardEl.props.style)).toBe(false)
    expect(cardEl.props['data-state']).toBe('open')
    expect('dataSet' in cardEl.props).toBe(false)

    const UserFwdCard = forwardRef<unknown, Record<string, unknown>>(function UserFwdCard(p, _ref) {
      return createElement('div', p)
    })
    UserFwdCard.displayName = 'Card'
    const fwdCardEl = webJsxDevRuntime.jsxDEV(
      UserFwdCard,
      { className: 'card', style: { color: 'blue' }, 'data-x': '1' },
      undefined,
      false,
    ) as ReactElement<Record<string, unknown>>
    expect(fwdCardEl.props.style).toEqual({ color: 'blue' })
    expect('dataSet' in fwdCardEl.props).toBe(false)

    // CSSScope itself passes through untouched (no synthetic $$css / dataSet injection).
    const scopeEl = webJsxRuntime.jsx(webExports.CSSScope, {
      className: 'theme',
      style: { color: 'green' },
      'data-theme': 'dark',
    }) as ReactElement<Record<string, unknown>>
    expect(scopeEl.props.style).toEqual({ color: 'green' })
    expect('dataSet' in scopeEl.props).toBe(false)

    // Explicitly registered Web targets via `registerCssTarget(Component)` DO get $$css + dataSet.
    function CustomRnwTarget(_p: Record<string, unknown>) {
      return null
    }
    webExports.registerCssTarget(CustomRnwTarget)
    const rnwEl = webJsxRuntime.jsx(CustomRnwTarget, {
      className: 'flex p-4 bg-red-500',
      contentContainerClassName: 'gap-2',
      columnWrapperClassName: 'items-center',
      imageClassName: 'rounded-xl',
      ListHeaderComponentClassName: 'mb-2',
      ListFooterComponentClassName: 'mt-4',
      style: { flex: 1, opacity: 0.5 },
      contentContainerStyle: { paddingBottom: 12 },
      imageStyle: { opacity: 0.8 },
      ListHeaderComponentStyle: { paddingHorizontal: 8 },
      'data-state': 'open',
      'data-foo-bar': 'baz',
      dataSet: { existing: '1' },
    }) as ReactElement<Record<string, unknown>>
    expect(rnwEl.props.style).toEqual([
      { $$css: true, '$$nuc:flex': 'flex', '$$nuc:p-4': 'p-4', '$$nuc:bg-red-500': 'bg-red-500' },
      { flex: 1, opacity: 0.5 },
    ])
    expect(rnwEl.props.contentContainerStyle).toEqual([
      { $$css: true, '$$nuc:gap-2': 'gap-2' },
      { paddingBottom: 12 },
    ])
    expect(rnwEl.props.columnWrapperStyle).toEqual({
      $$css: true,
      '$$nuc:items-center': 'items-center',
    })
    expect(rnwEl.props.imageStyle).toEqual([
      { $$css: true, '$$nuc:rounded-xl': 'rounded-xl' },
      { opacity: 0.8 },
    ])
    expect(rnwEl.props.ListHeaderComponentStyle).toEqual([
      { $$css: true, '$$nuc:mb-2': 'mb-2' },
      { paddingHorizontal: 8 },
    ])
    expect(rnwEl.props.ListFooterComponentStyle).toEqual({
      $$css: true,
      '$$nuc:mt-4': 'mt-4',
    })
    // Processed composite *ClassName props are stripped so RNW/DOM never logs unknown-prop warnings.
    expect('contentContainerClassName' in rnwEl.props).toBe(false)
    expect('columnWrapperClassName' in rnwEl.props).toBe(false)
    expect('imageClassName' in rnwEl.props).toBe(false)
    expect('ListHeaderComponentClassName' in rnwEl.props).toBe(false)
    expect('ListFooterComponentClassName' in rnwEl.props).toBe(false)
    expect(rnwEl.props.dataSet).toEqual({
      existing: '1',
      state: 'open',
      fooBar: 'baz',
    })
    expect('__nucAttrs' in rnwEl.props).toBe(false)
    expect('__nucVars' in rnwEl.props).toBe(false)

    // Empty / undefined composite *ClassName props are also stripped without creating style arrays.
    const emptyCompositeEl = webJsxRuntime.jsx(CustomRnwTarget, {
      contentContainerClassName: '',
      imageClassName: undefined,
      ListHeaderComponentClassName: '   ',
      ListFooterComponentClassName: undefined,
      columnWrapperClassName: '',
      imageStyle: { opacity: 0.9 },
    }) as ReactElement<Record<string, unknown>>
    expect('contentContainerClassName' in emptyCompositeEl.props).toBe(false)
    expect('columnWrapperClassName' in emptyCompositeEl.props).toBe(false)
    expect('imageClassName' in emptyCompositeEl.props).toBe(false)
    expect('ListHeaderComponentClassName' in emptyCompositeEl.props).toBe(false)
    expect('ListFooterComponentClassName' in emptyCompositeEl.props).toBe(false)
    expect(emptyCompositeEl.props.imageStyle).toEqual({ opacity: 0.9 })
    expect(emptyCompositeEl.props.contentContainerStyle).toBeUndefined()

    // Function style (e.g. Pressable) on a registered/RNW target wraps the callback so $$css precedes returned style.
    const pressableEl = webJsxDevRuntime.jsxDEV(
      CustomRnwTarget,
      {
        className: 'btn active:opacity-80',
        style: ({ pressed }: { pressed: boolean }) => ({ opacity: pressed ? 0.5 : 1 }),
        'data-pressed': 'false',
      },
      undefined,
      false,
    ) as ReactElement<Record<string, unknown>>
    expect(typeof pressableEl.props.style).toBe('function')
    expect((pressableEl.props.style as (s: { pressed: boolean }) => unknown)({ pressed: true })).toEqual([
      { $$css: true, '$$nuc:btn': 'btn', '$$nuc:active:opacity-80': 'active:opacity-80' },
      { opacity: 0.5 },
    ])
    expect(pressableEl.props.dataSet).toEqual({ pressed: 'false' })

    // Simulated react-native-web Image & View host components are auto-detected without registration.
    const MockRnwImage = Object.assign(
      forwardRef<unknown, Record<string, unknown>>(function Image(p, _ref) {
        return createElement('div', { style: p.style })
      }),
      { displayName: 'Image', getSize: () => {}, prefetch: () => {} },
    )
    const imgEl = webJsxRuntime.jsx(MockRnwImage, {
      className: 'filter rounded-lg',
      style: { width: 100, height: 100 },
      'data-img': 'hero',
    }) as ReactElement<Record<string, unknown>>
    expect(imgEl.props.style).toEqual([
      { $$css: true, '$$nuc:filter': 'filter', '$$nuc:rounded-lg': 'rounded-lg' },
      { width: 100, height: 100 },
    ])
    expect(imgEl.props.dataSet).toEqual({ img: 'hero' })

    // withCss(MockRnwImage) adapts props even without jsxImportSource.
    const StyledRnwImage = webExports.withCss(MockRnwImage)
    const wrappedImgEl = (StyledRnwImage as unknown as { render: Function }).render(
      { className: 'rounded-lg', style: { width: 48 }, 'data-kind': 'avatar' },
      null,
    ) as ReactElement<Record<string, unknown>>
    expect(wrappedImgEl.props.style).toEqual([
      { $$css: true, '$$nuc:rounded-lg': 'rounded-lg' },
      { width: 48 },
    ])
    expect(wrappedImgEl.props.dataSet).toEqual({ kind: 'avatar' })

    // Native bootstrap was never triggered.
    expect(webBootstrap.bootstrapRnLite()).toBe(false)
    expect(webExports.transformNucProps(props)).toBe(props)
  })

  test('SSR safety without document/window: safe no-ops and zero useLayoutEffect calls', () => {
    expect((globalThis as { document?: unknown }).document).toBeUndefined()
    expect((globalThis as { window?: unknown }).window).toBeUndefined()

    expect(webExports.documentElement.className).toBe('')
    expect(webExports.documentElement.dir).toBe('')
    expect(webExports.documentElement.classList.contains('dark')).toBe(false)
    expect(webExports.documentElement.classList.length).toBe(0)
    expect(webExports.documentElement.classList.item(0)).toBeNull()
    expect(webExports.documentElement.classList.toString()).toBe('')
    webExports.documentElement.classList.add('dark')
    webExports.documentElement.style.setProperty('--brand', '#0a84ff')
    expect(webExports.documentElement.style.getPropertyValue('--brand')).toBe('')
    expect(webExports.documentElement.getAttribute('data-theme')).toBeNull()
    expect(webExports.getCSSVariable('--brand')).toBeUndefined()

    const unsub = webExports.subscribeCSSValues(() => {})
    expect(typeof unsub).toBe('function')
    unsub()

    // Token validation still rejects whitespace/empty class names.
    expect(() => webExports.documentElement.classList.add('')).toThrow(/not a class name/)
    expect(() => webExports.documentElement.classList.add('a b')).toThrow(/not a class name/)

    // SSR hooks return server snapshots without invoking useLayoutEffect.
    let ssrVar: webExports.CSSVariableValue = 'sentinel'
    let ssrScheme: webExports.ColorSchemeName | undefined
    function SsrProbe() {
      ssrVar = webExports.useCSSVariable('--brand')
      ssrScheme = webExports.useColorScheme()
      return null
    }
    const harness = createWebHarness({ ssr: true })
    harness.mount(
      createElement(webExports.CSSScope, { className: 'theme' }, createElement(SsrProbe)),
    )
    expect(ssrVar).toBeUndefined()
    expect(ssrScheme).toBe('light')
    harness.unmount()
  })

  test('documentElement delegates to DOM classList, dir, attributes, and --* style properties', () => {
    activeDom = installMockDom()
    const { documentElement } = webExports

    documentElement.classList.add('dark', 'compact')
    expect(activeDom.docEl.className).toBe('dark compact')
    expect(documentElement.classList.contains('dark')).toBe(true)
    expect(documentElement.classList.length).toBe(2)
    expect(documentElement.classList.item(1)).toBe('compact')
    expect(documentElement.classList.replace('compact', 'dense')).toBe(true)
    expect(documentElement.classList.toString()).toBe('dark dense')
    expect(documentElement.classList.toggle('dark')).toBe(false)
    expect(documentElement.className).toBe('dense')

    documentElement.dir = 'RTL'
    expect(documentElement.dir).toBe('rtl')
    documentElement.dir = 'invalid'
    expect(documentElement.dir).toBe('')

    documentElement.setAttribute('data-theme', 'ocean')
    documentElement.setAttribute('aria-label', 'app')
    documentElement.setAttribute('id', 'ignored')
    // Pre-existing non-document attributes on `<html>` (lang, class, style) are invisible and protected (m3).
    activeDom.docEl.setAttribute('lang', 'en')
    activeDom.docEl.setAttribute('style', 'color-scheme: dark')
    expect(documentElement.getAttribute('data-theme')).toBe('ocean')
    expect(documentElement.hasAttribute('aria-label')).toBe(true)
    expect(documentElement.getAttribute('id')).toBeNull()
    expect(documentElement.getAttribute('lang')).toBeNull()
    expect(documentElement.hasAttribute('lang')).toBe(false)
    expect(documentElement.hasAttribute('style')).toBe(false)
    documentElement.removeAttribute('lang')
    documentElement.removeAttribute('style')
    expect(activeDom.docEl.getAttribute('lang')).toBe('en')
    expect(activeDom.docEl.getAttribute('style')).toBe('color-scheme: dark')
    documentElement.removeAttribute('data-theme')
    expect(documentElement.getAttribute('data-theme')).toBeNull()
    expect(documentElement.toggleAttribute('data-compact')).toBe(true)
    expect(documentElement.hasAttribute('data-compact')).toBe(true)
    expect(documentElement.toggleAttribute('data-compact')).toBe(false)

    documentElement.style.setProperty('--gap', 12)
    documentElement.style.setProperty('--bad', Number.NaN)
    documentElement.style.setProperty('color', 'red')
    expect(documentElement.style.getPropertyValue('--gap')).toBe('12')
    expect(documentElement.style.getPropertyValue('--bad')).toBe('')
    expect(documentElement.style.getPropertyValue('color')).toBe('')
    expect(documentElement.style.removeProperty('--gap')).toBe('12')
    expect(documentElement.style.getPropertyValue('--gap')).toBe('')
  })

  test('getCSSVariable parses numbers, px/rem/em lengths, hex/rgb/hsl/hwb/oklch/oklab/named/light-dark/canvas colors, and strings (M2)', () => {
    activeDom = installMockDom(
      {
        '--num': '1.5',
        '--px': '24px',
        '--rem': '2rem',
        '--em': '1.5em',
        '--hex3': '#f0a',
        '--hex4': '#0f8c',
        '--hex6': '#0A84FF',
        '--hex8': '#0A84FF80',
        '--rgb': 'rgb(10, 132, 255)',
        '--rgba': 'rgba(255, 0, 128, 0.5)',
        '--rgb-pct': 'rgb(100%, 50%, 0%)',
        '--rgb-mixed-legacy': 'rgb(10%, 20, 30)',
        '--rgb4': 'rgb(10 132 255 / 50%)',
        '--hsl': 'hsl(120, 100%, 50%)',
        '--hsla': 'hsla(240, 100%, 50%, 0.5)',
        '--hsl4': 'hsl(0.5turn 100% 50% / 25%)',
        '--hwb': 'hwb(0deg 0% 0%)',
        '--oklch-red500': 'oklch(63.7% 0.237 25.331)',
        '--oklch-alpha': 'oklch(0.623 0.214 259.815 / 50%)',
        '--oklab-white': 'oklab(100% 0 0)',
        '--named': 'rebeccapurple',
        '--transparent': 'transparent',
        '--light-dark': 'light-dark(#112233, oklch(63.7% 0.237 25.331))',
        '--font': '"Inter", sans-serif',
        '--pct': '50%',
        '--keyword': 'currentColor',
        '--empty': '   ',
      },
      '20px',
    )

    expect(webExports.getCSSVariable('--num')).toBe(1.5)
    expect(webExports.getCSSVariable('--px')).toBe(24)
    expect(webExports.getCSSVariable('--rem')).toBe(40)
    expect(webExports.getCSSVariable('--em')).toBe(30)
    expect(webExports.getCSSVariable('--hex3')).toBe('#ff00aaff')
    expect(webExports.getCSSVariable('--hex4')).toBe('#00ff88cc')
    expect(webExports.getCSSVariable('--hex6')).toBe('#0a84ffff')
    expect(webExports.getCSSVariable('--hex8')).toBe('#0a84ff80')
    expect(webExports.getCSSVariable('--rgb')).toBe('#0a84ffff')
    expect(webExports.getCSSVariable('--rgba')).toBe('#ff008080')
    expect(webExports.getCSSVariable('--rgb-pct')).toBe('#ff8000ff')
    expect(webExports.getCSSVariable('--rgb-mixed-legacy')).toBe('rgb(10%, 20, 30)')
    expect(webExports.getCSSVariable('--rgb4')).toBe('#0a84ff80')
    expect(webExports.getCSSVariable('--hsl')).toBe('#00ff00ff')
    expect(webExports.getCSSVariable('--hsla')).toBe('#0000ff80')
    expect(webExports.getCSSVariable('--hsl4')).toBe('#00ffff40')
    expect(webExports.getCSSVariable('--hwb')).toBe('#ff0000ff')
    expect(webExports.getCSSVariable('--oklch-red500')).toBe('#fb2c36ff')
    expect(webExports.getCSSVariable('--oklch-alpha')).toBe('#2b7fff80')
    expect(webExports.getCSSVariable('--oklab-white')).toBe('#ffffffff')
    expect(webExports.getCSSVariable('--named')).toBe('#663399ff')
    expect(webExports.getCSSVariable('--transparent')).toBe('#00000000')
    expect(webExports.getCSSVariable('--light-dark')).toBe('#112233ff')
    activeDom.setDark(true)
    expect(webExports.getCSSVariable('--light-dark')).toBe('#fb2c36ff')
    activeDom.setDark(false)
    expect(webExports.getCSSVariable('--font')).toBe('"Inter", sans-serif')
    expect(webExports.getCSSVariable('--pct')).toBe('50%')
    expect(webExports.getCSSVariable('--keyword')).toBe('currentColor')
    expect(webExports.getCSSVariable('--empty')).toBeUndefined()
    expect(webExports.getCSSVariable('--missing')).toBeUndefined()
    expect(webExports.getCSSVariable('color')).toBeUndefined()

    // Canvas 2D fallback resolves browser-evaluated expressions like color-mix(...) and rejects non-colors.
    const docObj = (globalThis as unknown as { document: Record<string, unknown> }).document
    docObj.createElement = (tag: string) => {
      if (tag !== 'canvas') return {}
      let fill = '#000000'
      const validColors: Record<string, [number, number, number, number]> = {
        '#010203': [1, 2, 3, 255],
        '#040506': [4, 5, 6, 255],
        'color-mix(in srgb, red 50%, blue)': [128, 0, 128, 255],
      }
      return {
        width: 1,
        height: 1,
        getContext() {
          return {
            get fillStyle() {
              return fill
            },
            set fillStyle(val: string) {
              if (val in validColors) fill = val
            },
            clearRect() {},
            fillRect() {},
            getImageData() {
              const rgba = validColors[fill] ?? [0, 0, 0, 0]
              return { data: new Uint8ClampedArray(rgba) }
            },
          }
        },
      }
    }
    activeDom.docEl._computed.set('--mix', 'color-mix(in srgb, red 50%, blue)')
    expect(webExports.getCSSVariable('--mix')).toBe('#800080ff')
    expect(webExports.getCSSVariable('--font')).toBe('"Inter", sans-serif')
    expect(webExports.getCSSVariable('--pct')).toBe('50%')

    // Scoped DOM element & ref handling.
    const scoped = createMockElement({ '--em': '2em', '--local': 'rgb(0, 255, 0)' }, '10px')
    expect(webExports.getCSSVariable('--em', scoped)).toBe(20)
    expect(webExports.getCSSVariable('--local', { current: scoped })).toBe('#00ff00ff')
    expect(webExports.getCSSVariable('--local', { current: null })).toBeUndefined()
  })

  test('subscribeCSSValues coalesces notifications per microtask and tears down observers on unsubscribe', async () => {
    activeDom = installMockDom()
    let calls = 0
    const unsub = webExports.subscribeCSSValues(() => {
      calls += 1
    })

    expect(activeDom.activeObserverCount()).toBe(1)
    expect(activeDom.resizeListenerCount()).toBe(1)
    expect(activeDom.mediaListenerCount()).toBe(1)

    // Multiple mutations in one turn coalesce into a single microtask notification.
    webExports.documentElement.classList.add('dark')
    activeDom.triggerMutation(activeDom.docEl)
    activeDom.triggerResize()
    await Promise.resolve()
    expect(calls).toBe(1)

    activeDom.setDark(true)
    await Promise.resolve()
    expect(calls).toBe(2)

    unsub()
    expect(activeDom.activeObserverCount()).toBe(0)
    expect(activeDom.resizeListenerCount()).toBe(0)
    expect(activeDom.mediaListenerCount()).toBe(0)
  })

  test('useCSSVariable, <CSSScope>, and useColorScheme react to DOM and matchMedia updates', async () => {
    activeDom = installMockDom({ '--brand': '#0a84ff' })
    const harness = createWebHarness()

    let rootBrand: webExports.CSSVariableValue
    let scopedAccent: webExports.CSSVariableValue
    let scheme = 'light' as webExports.ColorSchemeName

    function RootConsumer() {
      rootBrand = webExports.useCSSVariable('--brand')
      scheme = webExports.useColorScheme()
      return null
    }
    function ScopedConsumer() {
      scopedAccent = webExports.useCSSVariable('--accent')
      return null
    }

    harness.mount(
      createElement(
        React.Fragment,
        null,
        createElement(RootConsumer),
        createElement(
          webExports.CSSScope,
          {
            className: 'panel',
            style: [{ '--accent': '#ff0000' }, false, { opacity: 0.8 }] as unknown as webExports.CSSScopeProps['style'],
          },
          createElement(ScopedConsumer),
        ),
      ),
    )

    expect(rootBrand).toBe('#0a84ffff')
    expect(scopedAccent).toBe('#ff0000ff')
    expect(scheme).toBe('light')
    // CSSScope preserves React Native flex-column default and flattens style arrays.
    expect(harness.renderedDivs.length).toBe(1)
    expect(harness.renderedDivs[0]!.props.style).toEqual({
      display: 'flex',
      flexDirection: 'column',
      '--accent': '#ff0000',
      opacity: 0.8,
    })

    // Mutate root var via documentElement -> RootConsumer updates.
    activeDom.docEl._computed.set('--brand', '#34c759')
    webExports.documentElement.classList.add('green')
    await Promise.resolve()
    expect(rootBrand).toBe('#34c759ff')

    // Mutate scoped element via MutationObserver -> ScopedConsumer updates.
    const scopeEl = harness.renderedDivs[0]!.el
    scopeEl._computed.set('--accent', 'rgb(0, 128, 255)')
    activeDom.triggerMutation(scopeEl)
    expect(scopedAccent).toBe('#0080ffff')

    // Toggle prefers-color-scheme -> useColorScheme updates.
    activeDom.setDark(true)
    expect(scheme).toBe('dark')

    harness.unmount()
    expect(activeDom.activeObserverCount()).toBe(0)
    expect(activeDom.mediaListenerCount()).toBe(0)
  })

  test('<CSSScope> maps safe RN props, expands spacing shorthands, preserves flex-column default, and strips RN-only props (M3)', () => {
    activeDom = installMockDom()
    const harness = createWebHarness()
    harness.mount(
      createElement(webExports.CSSScope, {
        className: 'panel',
        'data-theme': 'dark',
        testID: 'scope-box',
        nativeID: 'scope-root',
        accessibilityLabel: 'Theme container',
        accessibilityRole: 'region',
        accessibilityHint: 'Wraps scoped variables',
        accessibilityState: { disabled: true, expanded: false },
        accessibilityValue: { min: 0, max: 100, now: 50 },
        accessibilityActions: [{ name: 'activate' }],
        onAccessibilityAction: () => {},
        onAccessibilityTap: () => {},
        onMagicTap: () => {},
        onAccessibilityEscape: () => {},
        accessibilityLanguage: 'en-US',
        accessibilityIgnoresInvertColors: true,
        pointerEvents: 'none',
        onLayout: () => {},
        collapsable: false,
        needsOffscreenAlphaCompositing: true,
        renderToHardwareTextureAndroid: true,
        shouldRasterizeIOS: true,
        style: [
          { $$css: true, '$$nuc:panel': 'panel' },
          { paddingHorizontal: 16, paddingVertical: 8, marginHorizontal: 4, marginVertical: 12 },
          {
            flexDirection: 'row',
            shadowColor: '#000',
            shadowOffset: { width: 0, height: 2 },
            shadowOpacity: 0.25,
            shadowRadius: 4,
            elevation: 6,
            transform: [{ translateX: 10 }],
          },
        ] as unknown as webExports.CSSScopeProps['style'],
      } as unknown as webExports.CSSScopeProps),
    )

    expect(harness.renderedDivs.length).toBe(1)
    const divProps = harness.renderedDivs[0]!.props
    expect(divProps.className).toBe('panel')
    expect(divProps['data-theme']).toBe('dark')
    expect(divProps['data-testid']).toBe('scope-box')
    expect(divProps.id).toBe('scope-root')
    expect(divProps['aria-label']).toBe('Theme container')
    expect(divProps.role).toBe('region')
    expect(divProps['aria-disabled']).toBe(true)
    expect(divProps['aria-expanded']).toBe(false)
    expect(divProps.style).toEqual({
      display: 'flex',
      flexDirection: 'row',
      paddingLeft: 16,
      paddingRight: 16,
      paddingTop: 8,
      paddingBottom: 8,
      marginLeft: 4,
      marginRight: 4,
      marginTop: 12,
      marginBottom: 12,
      pointerEvents: 'none',
    })
    for (const stripped of [
      'testID',
      'nativeID',
      'onLayout',
      'accessibilityLabel',
      'accessibilityRole',
      'accessibilityHint',
      'accessibilityState',
      'accessibilityValue',
      'accessibilityActions',
      'onAccessibilityAction',
      'onAccessibilityTap',
      'onMagicTap',
      'onAccessibilityEscape',
      'accessibilityLanguage',
      'accessibilityIgnoresInvertColors',
      'pointerEvents',
      'collapsable',
      'needsOffscreenAlphaCompositing',
      'renderToHardwareTextureAndroid',
      'shouldRasterizeIOS',
      'dataSet',
    ]) {
      expect(stripped in divProps, `expected ${stripped} to be stripped`).toBe(false)
    }
    harness.unmount()

    // RN-only pointerEvents ('box-none' / 'box-only') are omitted instead of emitting invalid CSS,
    // while string CSS transforms are preserved.
    const harness2 = createWebHarness()
    harness2.mount(
      createElement(webExports.CSSScope, {
        pointerEvents: 'box-none',
        style: { transform: 'translateX(8px)', pointerEvents: 'box-only' } as unknown as webExports.CSSScopeProps['style'],
      } as unknown as webExports.CSSScopeProps),
    )
    expect(harness2.renderedDivs[0]!.props.style).toEqual({
      display: 'flex',
      flexDirection: 'column',
      transform: 'translateX(8px)',
    })
    harness2.unmount()
  })

  test('withCss, sheet helpers, and silent no-op native runtime behave cleanly on Web', () => {
    const Box = forwardRef<unknown, { className?: string; style?: Record<string, unknown> }>(
      function Box(props, _ref) {
        return createElement('div', props)
      },
    )
    const StyledBox = webExports.withCss(Box)
    expect(StyledBox.displayName).toBe('withCss(Box)')

    const el = (StyledBox as unknown as { render: Function }).render(
      { className: 'card', 'data-x': '1', style: { '--p': '8px' } },
      null,
    ) as ReactElement<Record<string, unknown>>
    expect(el.props.className).toBe('card')
    expect(el.props['data-x']).toBe('1')
    expect(el.props.style).toEqual({ '--p': '8px' })
    expect('__nucAttrs' in el.props).toBe(false)
    expect('__nucVars' in el.props).toBe(false)

    // Sheet helpers match decodeBase64 and no-op registrations.
    expect(Array.from(webSheet.decodeBase64('SGVsbG8='))).toEqual([72, 101, 108, 108, 111])
    expect(webSheet.registerStyles('SGVsbG8=')).toBe(false)
    expect(webSheet.registerEncodedStyles('SGVsbG8=')).toBe(false)

    // getNativeRuntime never logs a dev warning on Web.
    const prevDev = (globalThis as { __DEV__?: boolean }).__DEV__
    const origWarn = console.warn
    const warns: string[] = []
    ;(globalThis as { __DEV__?: boolean }).__DEV__ = true
    console.warn = (...args: unknown[]) => warns.push(args.join(' '))
    try {
      expect(webExports.tryGetNativeRuntime()).toBeUndefined()
      expect(webExports.getNativeRuntime().abiVersion).toBe(1)
      expect(warns).toEqual([])
    } finally {
      ;(globalThis as { __DEV__?: boolean }).__DEV__ = prevDev
      console.warn = origWarn
    }

    expect(() => webExports.resolveRnPrivateInterface()).toThrow(/unavailable on Web/)
  })

  test('auto-detects RNW Animated.* components in web JSX runtime (R3-1)', () => {
    function AnimatedComponent(p: Record<string, unknown>) {
      return createElement('div', p)
    }
    const AnimatedView = forwardRef<unknown, Record<string, unknown>>(function AnimatedViewRender(props, ref) {
      return createElement(AnimatedComponent, { ...props, forwardedRef: ref })
    })
    AnimatedView.displayName = 'Animated(View)'

    const el = webJsxRuntime.jsx(AnimatedView, {
      className: 'p-4 opacity-50',
      'data-anim': 'yes',
      style: { opacity: 0.8 },
    }) as ReactElement<Record<string, unknown>>
    expect(Array.isArray(el.props.style)).toBe(true)
    const styles = el.props.style as Array<Record<string, unknown>>
    expect(styles[0]).toEqual({
      $$css: true,
      '$$nuc:p-4': 'p-4',
      '$$nuc:opacity-50': 'opacity-50',
    })
    expect(styles[1]).toEqual({ opacity: 0.8 })
    expect(el.props.dataSet).toEqual({ anim: 'yes' })
  })

  test('auto-detects RNW ImageBackground, SafeAreaView, KeyboardAvoidingView, Touchable*, Lists, and RefreshControl without false positives', () => {
    const MockImageBg = Object.assign(
      forwardRef<unknown, Record<string, unknown>>(function ImageBackground(props, _ref) {
        return createElement('div', { style: props.imageStyle })
      }),
      { displayName: 'ImageBackground' },
    )
    const MockSafeArea = Object.assign(
      forwardRef<unknown, Record<string, unknown>>(function SafeAreaView(props, _ref) {
        const styles = { root: {} }
        return createElement('div', { style: [styles.root, props.style] })
      }),
      { displayName: 'SafeAreaView' },
    )
    class MockKeyboardAvoidingView extends React.Component<Record<string, unknown>> {
      relativeKeyboardHeight() {
        return 0
      }
      onKeyboardChange() {}
      render() {
        return null
      }
    }
    class MockList extends React.Component<Record<string, unknown>> {
      getScrollResponder() {
        return null
      }
      scrollToEnd() {}
      render() {
        return null
      }
    }
    const MockTouchableHighlight = Object.assign(
      React.memo(function TouchableHighlight(props: Record<string, unknown>) {
        const { underlayColor: _u, delayLongPress: _d } = props
        return null
      }),
      { displayName: 'TouchableHighlight' },
    )
    const MockTouchableWithoutFeedback = Object.assign(
      React.memo(function TouchableWithoutFeedback(props: Record<string, unknown>) {
        const { delayPressIn: _d, rejectResponderTermination: _r } = props
        return null
      }),
      { displayName: 'TouchableWithoutFeedback' },
    )
    // RNW 0.21.2 RefreshControl is a plain function component (not forwardRef, no displayName).
    function MockRefreshControl(props: Record<string, unknown>) {
      const { progressViewOffset: _o, progressBackgroundColor: _b, onRefresh: _r, ...rest } = props
      return createElement('div', rest)
    }
    const FakeUserRefreshControl = Object.assign(
      forwardRef<unknown, Record<string, unknown>>(function RefreshControl(props, _ref) {
        const { onRefresh: _r, ...rest } = props
        return createElement('div', rest)
      }),
      { displayName: 'RefreshControl' },
    )

    const bgEl = webJsxRuntime.jsx(MockImageBg, {
      className: 'w-full',
      imageClassName: 'rounded-lg',
    }) as ReactElement<Record<string, unknown>>
    expect(bgEl.props.style).toEqual({ $$css: true, '$$nuc:w-full': 'w-full' })
    expect(bgEl.props.imageStyle).toEqual({ $$css: true, '$$nuc:rounded-lg': 'rounded-lg' })
    expect('imageClassName' in bgEl.props).toBe(false)

    const listEl = webJsxRuntime.jsx(MockList, {
      className: 'flex-1',
      contentContainerClassName: 'p-4',
      ListHeaderComponentClassName: 'mb-2',
      ListFooterComponentClassName: 'mt-2',
    }) as ReactElement<Record<string, unknown>>
    expect(listEl.props.contentContainerStyle).toEqual({ $$css: true, '$$nuc:p-4': 'p-4' })
    expect(listEl.props.ListHeaderComponentStyle).toEqual({ $$css: true, '$$nuc:mb-2': 'mb-2' })
    expect(listEl.props.ListFooterComponentStyle).toEqual({ $$css: true, '$$nuc:mt-2': 'mt-2' })
    expect('ListHeaderComponentClassName' in listEl.props).toBe(false)
    expect('ListFooterComponentClassName' in listEl.props).toBe(false)

    const kavEl = webJsxRuntime.jsx(MockKeyboardAvoidingView, {
      className: 'flex-1',
      contentContainerClassName: 'p-3',
    }) as ReactElement<Record<string, unknown>>
    expect(kavEl.props.style).toEqual({ $$css: true, '$$nuc:flex-1': 'flex-1' })
    expect(kavEl.props.contentContainerStyle).toEqual({ $$css: true, '$$nuc:p-3': 'p-3' })
    expect('contentContainerClassName' in kavEl.props).toBe(false)

    for (const Comp of [MockSafeArea, MockTouchableHighlight, MockTouchableWithoutFeedback, MockRefreshControl]) {
      const el = webJsxRuntime.jsx(Comp, { className: 'p-2' }) as ReactElement<Record<string, unknown>>
      expect(el.props.style).toEqual({ $$css: true, '$$nuc:p-2': 'p-2' })
    }

    // User component with displayName 'RefreshControl' (not RNW) is left untouched.
    const userEl = webJsxRuntime.jsx(FakeUserRefreshControl, {
      className: 'p-2',
      style: { color: 'red' },
    }) as ReactElement<Record<string, unknown>>
    expect(userEl.props.style).toEqual({ color: 'red' })
  })

  test('setColorScheme / getColorSchemePreference syncs style.colorScheme, data-color-scheme, useColorScheme, subscribeCSSValues, light-dark(), and SSR', async () => {
    // 1. SSR mode (no document / window).
    expect((globalThis as { document?: unknown }).document).toBeUndefined()
    expect(webExports.getColorSchemePreference()).toBe('system')
    webExports.setColorScheme('dark')
    expect(webExports.getColorSchemePreference()).toBe('dark')

    let ssrScheme: webExports.ColorSchemeName | undefined
    function SsrSchemeProbe() {
      ssrScheme = webExports.useColorScheme()
      return null
    }
    const ssrHarness = createWebHarness({ ssr: true })
    ssrHarness.mount(createElement(SsrSchemeProbe))
    expect(ssrScheme).toBe('dark')
    ssrHarness.unmount()

    webExports.setColorScheme('system')
    const ssrHarnessLight = createWebHarness({ ssr: true })
    ssrHarnessLight.mount(createElement(SsrSchemeProbe))
    expect(ssrScheme).toBe('light')
    ssrHarnessLight.unmount()

    // 2. Client DOM mode.
    activeDom = installMockDom({ '--fg': 'light-dark(#111111, #eeeeee)' })
    let subCalls = 0
    const unsub = webExports.subscribeCSSValues(() => {
      subCalls += 1
    })

    let observed = 'light' as webExports.ColorSchemeName
    let renders = 0
    function SchemeProbe() {
      renders += 1
      observed = webExports.useColorScheme()
      return null
    }
    const harness = createWebHarness()
    harness.mount(createElement(SchemeProbe))
    expect(observed).toBe('light')
    expect(renders).toBe(1)
    expect(webExports.getCSSVariable('--fg')).toBe('#111111ff')

    // Override to dark.
    webExports.setColorScheme('dark')
    expect(webExports.getColorSchemePreference()).toBe('dark')
    expect(activeDom.docEl.style.colorScheme).toBe('dark')
    expect(activeDom.docEl.getAttribute('data-color-scheme')).toBe('dark')
    expect(observed).toBe('dark')
    expect(renders).toBe(2)
    expect(webExports.getCSSVariable('--fg')).toBe('#eeeeeeff')
    await Promise.resolve()
    expect(subCalls).toBe(1)

    // Repeating setColorScheme('dark') is deduplicated (no extra root notifications).
    webExports.setColorScheme('dark')
    await Promise.resolve()
    expect(subCalls).toBe(1)

    // System matchMedia change while override is active does not re-render useColorScheme.
    activeDom.setDark(true)
    expect(observed).toBe('dark')
    expect(renders).toBe(2)

    // Override to light while OS is dark.
    webExports.setColorScheme('light')
    expect(activeDom.docEl.style.colorScheme).toBe('light')
    expect(activeDom.docEl.getAttribute('data-color-scheme')).toBe('light')
    expect(observed).toBe('light')
    expect(renders).toBe(3)
    expect(webExports.getCSSVariable('--fg')).toBe('#111111ff')

    // Reset to system: clears style.colorScheme and data-color-scheme, returns to OS dark.
    webExports.setColorScheme('system')
    expect(webExports.getColorSchemePreference()).toBe('system')
    expect(activeDom.docEl.style.colorScheme).toBe('')
    expect(activeDom.docEl.getAttribute('data-color-scheme')).toBeNull()
    expect(observed).toBe('dark')
    expect(renders).toBe(4)

    // Pre-existing author inline color-scheme is preserved when setColorScheme('system') is called
    // without a prior DOM override (both deduplicated no-op and SSR-set -> client-reset).
    activeDom.docEl.style.setProperty('color-scheme', 'dark light')
    webExports.setColorScheme('system')
    expect(activeDom.docEl.style.getPropertyValue('color-scheme')).toBe('dark light')

    activeDom.cleanup()
    activeDom = undefined
    webExports.setColorScheme('dark')
    activeDom = installMockDom()
    activeDom.docEl.style.setProperty('color-scheme', 'dark light')
    webExports.setColorScheme('system')
    expect(activeDom.docEl.style.getPropertyValue('color-scheme')).toBe('dark light')

    // Stale pre-existing `data-color-scheme` on `<html>` is cleared even when JS preference is
    // already `'system'` (m5), and a fresh module seeds preference from pre-set DOM attribute.
    activeDom.docEl.setAttribute('data-color-scheme', 'dark')
    webExports.setColorScheme('system')
    expect(activeDom.docEl.getAttribute('data-color-scheme')).toBeNull()

    const freshWebPath = resolve(import.meta.dir, '../web/index.js')
    const seedRun = spawnSync(
      'node',
      [
        '-e',
        `const attrs = new Map([['data-color-scheme', 'dark']]);
         const styleProps = new Map();
         globalThis.document = {
           documentElement: {
             getAttribute: (k) => attrs.get(k) ?? null,
             hasAttribute: (k) => attrs.has(k),
             setAttribute: (k, v) => attrs.set(k, v),
             removeAttribute: (k) => attrs.delete(k),
             style: {
               setProperty: (k, v) => styleProps.set(k, v),
               removeProperty: (k) => styleProps.delete(k),
             },
           },
         };
         import(${JSON.stringify(freshWebPath)}).then((m) => {
           const seeded = m.getColorSchemePreference();
           m.setColorScheme('system');
           console.log(JSON.stringify({ seeded, afterPref: m.getColorSchemePreference(), hasAttr: attrs.has('data-color-scheme') }));
         });`,
      ],
      { encoding: 'utf8' },
    )
    expect(seedRun.status, seedRun.stderr).toBe(0)
    expect(JSON.parse(seedRun.stdout.trim())).toEqual({
      seeded: 'dark',
      afterPref: 'system',
      hasAttr: false,
    })

    // Invalid input throws TypeError.
    expect(() => webExports.setColorScheme('auto' as never)).toThrow(TypeError)
    expect(webExports.getColorSchemePreference()).toBe('system')

    unsub()
    harness.unmount()
    expect(activeDom.mediaListenerCount()).toBe(0)
  })
})
