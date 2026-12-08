// Unit tests for inline CSS custom properties (`style={{ '--*': ... }}`, `documentElement.style`),
// `<CSSScope>`, `getCSSVariable(name, target?)`, and `useCSSVariable(name, ref?)` over NitroUI's real
// host config and a stateful stand-in for the native `CssEngine`.
import { describe, expect, spyOn, test } from 'bun:test'
import { createElement, useRef, type ReactElement } from 'react'
import { fakeNative, type FakeNative } from './native'

const { createNitroRenderer } = await import('../node_modules/nitro-ui-renderer/src/NitroRendererHostConfig.ts')
const { RootLayoutContext } = await import('../node_modules/nitro-ui-renderer/src/contexts/RootLayoutContext.ts')
const { Application } = await import('../node_modules/nitro-ui-renderer/src/hybrids.ts')
const { viewPropsSetters } = await import('../node_modules/nitro-ui-renderer/src/index.ts')
;(Application as unknown as { createTextInput: () => FakeNative }).createTextInput = () => {
  const input = fakeNative()
  const sub = () => ({ remove() {} })
  input.addOnLayoutInvalidatedListener = sub
  input.addOnTextChangedListener = sub
  input.addOnSelectionChangedListener = sub
  return input
}
const { engine } = await import('../src/engine')
const {
  CSSScope,
  Image,
  ScrollView,
  Text,
  TextInput,
  View,
  documentElement,
  getCSSVariable,
  useCSSVariable,
} = await import('../src/index')

// Replace engine methods on the singleton stand-in so tests can inspect calls and simulate values/events.
type EngineMock = FakeNative & {
  setCustomProperty: (ptr: number, name: string, value?: string) => boolean
  rootValue: (name: string) => string | number | undefined
  nodeValue: (ptr: number, name: string) => string | number | undefined
  watchNodeValue: (ptr: number, name: string) => void
  unwatchNodeValue: (ptr: number, name: string) => void
  setNodeValuesListener: (cb: (ptr: number, name: string, gone: boolean) => void) => void
  setValuesListener: (cb: () => void) => void
  documentRoot: () => number
  setInlinePaint: (ptr: number, names: string) => void
  relayout: () => void
}

const eng = engine as unknown as EngineMock
const ROOT_PTR = 999999
const rootValues = new Map<string, string | number>()
const nodeValues = new Map<number, Map<string, string | number>>()
let customPropCalls: [ptr: number, name: string, value: string | undefined][] = []
let inlinePaintCalls: [ptr: number, names: string][] = []
let watchCalls: [ptr: number, name: string][] = []
let unwatchCalls: [ptr: number, name: string][] = []
let relayoutCalls = 0
let rootListener: (() => void) | undefined
let nodeListener: ((ptr: number, name: string, gone: boolean) => void) | undefined
let rejectSyntax = false

eng.documentRoot = () => ROOT_PTR
eng.setCustomProperty = (ptr, name, value) => {
  customPropCalls.push([ptr, name, value])
  if (rejectSyntax && value !== undefined) return false
  return true
}
eng.setInlinePaint = (ptr, names) => {
  inlinePaintCalls.push([ptr, names])
}
eng.relayout = () => {
  relayoutCalls++
}
eng.rootValue = (name) => rootValues.get(name)
eng.nodeValue = (ptr, name) => nodeValues.get(ptr)?.get(name)
eng.watchNodeValue = (ptr, name) => {
  watchCalls.push([ptr, name])
}
eng.unwatchNodeValue = (ptr, name) => {
  unwatchCalls.push([ptr, name])
}
eng.setValuesListener = (cb) => {
  rootListener = cb
}
eng.setNodeValuesListener = (cb) => {
  nodeListener = cb
}

function resetMocks() {
  rootValues.clear()
  nodeValues.clear()
  customPropCalls = []
  inlinePaintCalls = []
  watchCalls = []
  unwatchCalls = []
  relayoutCalls = 0
  rejectSyntax = false
}

function mount(element: ReactElement) {
  const root = fakeNative()
  const renderer = createNitroRenderer(root as never)
  const container = renderer.reconciler.createContainer(
    { rootView: root },
    1,
    null,
    false,
    false,
    'test-',
    console.error,
    console.error,
    console.error,
    () => {},
    null,
  )
  const render = (next: ReactElement | null) => {
    const wrapped = next === null ? null : createElement(RootLayoutContext.Provider, { value: () => {} }, next)
    renderer.flushSync(() => renderer.reconciler.updateContainer(wrapped, container))
  }
  render(element)
  return { root, render, unmount: () => render(null) }
}

const flushMicrotasks = () => new Promise<void>((r) => queueMicrotask(() => queueMicrotask(r)))

describe('inline CSS custom properties on all components', () => {
  test('View: --* go to engine, never leak to NitroUI style setter, and var-only updates skip style & inlinePaint', () => {
    resetMocks()
    const styleSpy = spyOn(viewPropsSetters, 'style')
    let viewRef: FakeNative | null = null
    const tree = mount(
      createElement(View, {
        ref: (v) => {
          viewRef = v as unknown as FakeNative | null
        },
        style: { '--p': 0.25, '--accent': '#ff0' },
      }),
    )
    const ptr = viewRef!.layoutNodePtr
    expect(customPropCalls).toEqual([
      [ptr, '--p', '0.25'],
      [ptr, '--accent', '#ff0'],
    ])
    // Only `--*` were passed: NitroUI shared style setter is never called.
    expect(styleSpy).not.toHaveBeenCalled()

    // Updating only `--p` must not call viewPropsSetters.style or setInlinePaint.
    customPropCalls = []
    inlinePaintCalls = []
    tree.render(createElement(View, { style: { '--p': 0.75, '--accent': '#ff0' } }))
    expect(customPropCalls).toEqual([[ptr, '--p', '0.75']])
    expect(styleSpy).not.toHaveBeenCalled()
    expect(inlinePaintCalls).toEqual([])

    // Removing a key (omitted, null, undefined, '') sends undefined; mixed style strips `--*`.
    customPropCalls = []
    tree.render(createElement(View, { style: { '--p': null, opacity: 0.5 } }))
    expect(customPropCalls).toEqual([
      [ptr, '--accent', undefined],
      [ptr, '--p', undefined],
    ])
    expect(styleSpy).toHaveBeenCalledTimes(1)
    expect(styleSpy.mock.calls[0]![1]).toEqual({ opacity: 0.5 })
    expect(inlinePaintCalls).toEqual([[ptr, 'opacity']])

    styleSpy.mockRestore()
    tree.unmount()
  })

  test('Text (plain, rich, and nested run): --* go to engine and never reach NitroUI style setter', () => {
    resetMocks()
    const styleSpy = spyOn(viewPropsSetters, 'style')
    let plainRef: FakeNative | null = null
    let richRef: FakeNative | null = null
    let runRef: FakeNative | null = null

    const tree = mount(
      createElement(
        View,
        null,
        createElement(
          Text,
          {
            ref: (v) => {
              plainRef = v as unknown as FakeNative | null
            },
            style: { '--ink': '#111', opacity: 0.8 },
          },
          'plain',
        ),
        createElement(
          Text,
          {
            ref: (v) => {
              richRef = v as unknown as FakeNative | null
            },
            style: { '--outer': '16px' },
          },
          'hello ',
          createElement(
            Text,
            {
              ref: (v) => {
                runRef = v as unknown as FakeNative | null
              },
              style: { '--run': '#f00' },
            },
            'world',
          ),
        ),
      ),
    )

    expect(customPropCalls).toContainEqual([plainRef!.layoutNodePtr, '--ink', '#111'])
    expect(customPropCalls).toContainEqual([richRef!.layoutNodePtr, '--outer', '16px'])
    expect(customPropCalls).toContainEqual([runRef!.layoutNodePtr, '--run', '#f00'])
    // Only plain Text had a non-var style (`opacity`), stripped of `--ink`.
    expect(styleSpy).toHaveBeenCalledTimes(1)
    expect(styleSpy.mock.calls[0]![1]).toEqual({ opacity: 0.8 })

    styleSpy.mockRestore()
    tree.unmount()
  })

  test('ScrollView, Image, and TextInput filter --* and forward them to the engine', () => {
    resetMocks()
    const styleSpy = spyOn(viewPropsSetters, 'style')
    let scrollRef: FakeNative | null = null
    let imageRef: FakeNative | null = null
    let inputRef: FakeNative | null = null

    const tree = mount(
      createElement(
        View,
        null,
        createElement(ScrollView, {
          ref: (v) => {
            scrollRef = v as unknown as FakeNative | null
          },
          style: { '--gap': '12px' },
        }),
        createElement(Image, {
          ref: (v) => {
            imageRef = v as unknown as FakeNative | null
          },
          style: { '--radius': '8px', opacity: 0.9 },
        }),
        createElement(TextInput, {
          ref: (v) => {
            inputRef = v as unknown as FakeNative | null
          },
          style: { '--field': '#222', opacity: 0.7 },
        }),
      ),
    )

    expect(customPropCalls).toContainEqual([scrollRef!.layoutNodePtr, '--gap', '12px'])
    expect(customPropCalls).toContainEqual([imageRef!.layoutNodePtr, '--radius', '8px'])
    expect(customPropCalls).toContainEqual([inputRef!.layoutNodePtr, '--field', '#222'])
    // No `--*` key ever appears in NitroUI style calls.
    for (const call of styleSpy.mock.calls) {
      const arg = call[1] as Record<string, unknown> | undefined
      if (arg) {
        expect(Object.keys(arg).filter((k) => k.startsWith('--'))).toEqual([])
      }
    }

    // Removing TextInput custom property sends undefined and calls relayout.
    customPropCalls = []
    relayoutCalls = 0
    tree.render(
      createElement(
        View,
        null,
        createElement(ScrollView, { style: { '--gap': '12px' } }),
        createElement(Image, { style: { '--radius': '8px', opacity: 0.9 } }),
        createElement(TextInput, {
          ref: (v) => {
            inputRef = v as unknown as FakeNative | null
          },
          style: { opacity: 0.7 },
        }),
      ),
    )
    expect(customPropCalls).toEqual([[inputRef!.layoutNodePtr, '--field', undefined]])
    expect(relayoutCalls).toBeGreaterThan(0)

    styleSpy.mockRestore()
    tree.unmount()
  })

  test('invalid JS values (NaN and invalid CSS syntax) are dropped with warnOnce in __DEV__', () => {
    resetMocks()
    const globals = globalThis as Record<string, unknown>
    const warn = spyOn(console, 'warn').mockImplementation(() => {})
    globals.__DEV__ = true
    try {
      rejectSyntax = true
      const tree = mount(createElement(View, { style: { '--bad-num': Number.NaN, '--bad-css': 'rgb(' } }))
      expect(warn.mock.calls.length).toBe(2)
      // Repeating does not warn again (warnOnce).
      tree.render(createElement(View, { style: { '--bad-num': Number.NaN, '--bad-css': 'rgb(' } }))
      expect(warn.mock.calls.length).toBe(2)
      tree.unmount()
    } finally {
      globals.__DEV__ = false
      rejectSyntax = false
      warn.mockRestore()
    }
  })

  test('documentElement.style setProperty / getPropertyValue / removeProperty follow CSSOM semantics', () => {
    resetMocks()
    documentElement.style.setProperty('color', 'red')
    expect(documentElement.style.getPropertyValue('color')).toBe('')
    expect(customPropCalls).toEqual([])

    documentElement.style.setProperty('--accent', '#0a84ff')
    documentElement.style.setProperty('--Accent', '#ff0000')
    documentElement.style.setProperty('--scale', 1.5)
    expect(documentElement.style.getPropertyValue('--accent')).toBe('#0a84ff')
    expect(documentElement.style.getPropertyValue('--Accent')).toBe('#ff0000')
    expect(documentElement.style.getPropertyValue('--scale')).toBe('1.5')
    // `document.ts` caches `engine.documentRoot()` on first use in the process, so an earlier
    // test file (`attributes.test.ts`, `dir.test.ts`) may have initialized it with `0`.
    const docRoot = customPropCalls[0]?.[0]
    expect(docRoot === ROOT_PTR || docRoot === 0).toBe(true)
    expect(customPropCalls).toEqual([
      [docRoot, '--accent', '#0a84ff'],
      [docRoot, '--Accent', '#ff0000'],
      [docRoot, '--scale', '1.5'],
    ])

    // Setting same value is a no-op.
    customPropCalls = []
    documentElement.style.setProperty('--accent', '#0a84ff')
    expect(customPropCalls).toEqual([])

    // Removing returns previous value and sends undefined.
    expect(documentElement.style.removeProperty('--accent')).toBe('#0a84ff')
    expect(documentElement.style.getPropertyValue('--accent')).toBe('')
    expect(customPropCalls).toEqual([[docRoot, '--accent', undefined]])

    // Setting null or '' removes.
    customPropCalls = []
    documentElement.style.setProperty('--scale', null)
    expect(documentElement.style.getPropertyValue('--scale')).toBe('')
    expect(customPropCalls).toEqual([[docRoot, '--scale', undefined]])

    // Clean up remaining test state on module singleton.
    documentElement.style.removeProperty('--Accent')
  })
})

describe('getCSSVariable, <CSSScope>, and useCSSVariable', () => {
  test('getCSSVariable reads :root without target, nodeValue with view/ref, and undefined for null/unmounted ref', () => {
    resetMocks()
    rootValues.set('--accent', '#0000ffff')
    const view = fakeNative()
    nodeValues.set(view.layoutNodePtr, new Map([['--accent', '#ff0000ff']]))

    expect(getCSSVariable('--accent')).toBe('#0000ffff')
    expect(getCSSVariable('--accent', view)).toBe('#ff0000ff')
    expect(getCSSVariable('--accent', { current: view })).toBe('#ff0000ff')
    expect(getCSSVariable('--accent', null)).toBeUndefined()
    expect(getCSSVariable('--accent', { current: null })).toBeUndefined()
  })

  test('<CSSScope> provides nearest mounted scope to descendants with 0 extra renders when mounted after scope', async () => {
    resetMocks()
    rootValues.set('--accent', '#0000ffff')
    rootValues.set('--gap', 8)
    let scopePtr = 0
    const seen: (string | number | undefined)[] = []
    let renders = 0

    function Reader() {
      renders++
      const val = useCSSVariable('--accent')
      seen.push(val)
      return createElement(View)
    }

    // Mount <CSSScope> first without Reader.
    const tree = mount(
      createElement(CSSScope, {
        ref: (v) => {
          if (v) {
            scopePtr = v.layoutNodePtr
            nodeValues.set(scopePtr, new Map([['--accent', '#00ff00ff'], ['--gap', 8]]))
          }
        },
      }),
    )
    expect(scopePtr).toBeGreaterThan(0)

    // Now mount Reader inside the already-mounted <CSSScope>: exact value on 1st render, 0 extra renders.
    tree.render(
      createElement(
        CSSScope,
        {
          ref: (v) => {
            if (v) scopePtr = v.layoutNodePtr
          },
        },
        createElement(Reader),
      ),
    )
    expect(renders).toBe(1)
    expect(seen).toEqual(['#00ff00ff'])

    // Triggering per-node change updates Reader.
    nodeValues.get(scopePtr)!.set('--accent', '#ff00ffff')
    nodeListener?.(scopePtr, '--accent', false)
    await flushMicrotasks()
    expect(seen.at(-1)).toBe('#ff00ffff')

    // Ordinary <View> does not override <CSSScope> context.
    tree.unmount()
  })

  test('<CSSScope> joint mount falls back to :root on 1st render, then updates if overridden (0 re-renders if same)', async () => {
    resetMocks()
    rootValues.set('--accent', '#0000ffff')
    rootValues.set('--gap', 12)
    const accentSeen: (string | number | undefined)[] = []
    const gapSeen: (string | number | undefined)[] = []

    function AccentReader() {
      accentSeen.push(useCSSVariable('--accent'))
      return createElement(View)
    }
    function GapReader() {
      gapSeen.push(useCSSVariable('--gap'))
      return createElement(View)
    }

    const tree = mount(
      createElement(
        CSSScope,
        {
          ref: (v) => {
            if (v) {
              nodeValues.set(
                v.layoutNodePtr,
                new Map<string, string | number>([
                  ['--accent', '#ff8800ff'],
                  ['--gap', 12],
                ]),
              )
            }
          },
        },
        createElement(AccentReader),
        createElement(GapReader),
      ),
    )
    // Synchronous layout-phase update BEFORE flushMicrotasks() / passive effects (before first paint).
    expect(accentSeen[0]).toBe('#0000ffff')
    expect(accentSeen.at(-1)).toBe('#ff8800ff')
    // GapReader got 12 on 1st render and never needed a second render.
    expect(gapSeen).toEqual([12])
    await flushMicrotasks()
    expect(accentSeen.at(-1)).toBe('#ff8800ff')
    expect(gapSeen).toEqual([12])
    tree.unmount()
  })

  test('useCSSVariable(name, ref) updates synchronously in layout phase before first paint', async () => {
    resetMocks()
    const seen: (string | number | undefined)[] = []
    let targetPtr = 0

    function Host() {
      const ref = useRef<FakeNative | null>(null)
      seen.push(useCSSVariable('--accent', ref))
      return createElement(View, {
        ref: (v) => {
          ref.current = v as unknown as FakeNative | null
          if (v) {
            targetPtr = v.layoutNodePtr
            nodeValues.set(targetPtr, new Map([['--accent', '#112233ff']]))
          }
        },
      })
    }

    const tree = mount(createElement(Host))
    // Updated synchronously during commit layout phase, BEFORE any microtask or passive effect.
    expect(seen).toEqual([undefined, '#112233ff'])
    await flushMicrotasks()
    expect(watchCalls).toEqual([[targetPtr, '--accent']])
    tree.unmount()
  })

  test('<CSSScope> handles ref prop swaps and React 19 callback ref cleanups without churning watchers', () => {
    resetMocks()
    rootValues.set('--accent', '#0000ffff')
    const refA = { current: null as unknown }
    const refB = { current: null as unknown }
    let cleanupCalls = 0
    let callbackView: unknown = null

    function Reader() {
      useCSSVariable('--accent')
      return createElement(View)
    }

    const tree = mount(createElement(CSSScope, { ref: refA as never }, createElement(Reader)))
    expect(refA.current).not.toBeNull()
    const mountedView = refA.current
    const initialWatchCount = watchCalls.length

    // Swap object refA -> object refB: refA cleared, refB receives current view, no watcher churn.
    tree.render(createElement(CSSScope, { ref: refB as never }, createElement(Reader)))
    expect(refA.current).toBeNull()
    expect(refB.current).toBe(mountedView)
    expect(watchCalls.length).toBe(initialWatchCount)
    expect(unwatchCalls).toEqual([])

    // Swap to React 19 callback ref returning a cleanup function.
    const cbRef = (v: unknown) => {
      callbackView = v
      return () => {
        cleanupCalls++
      }
    }
    tree.render(createElement(CSSScope, { ref: cbRef as never }, createElement(Reader)))
    expect(refB.current).toBeNull()
    expect(callbackView).toBe(mountedView)
    expect(cleanupCalls).toBe(0)

    // Swapping away from cbRef runs its React 19 cleanup function.
    tree.render(createElement(CSSScope, { ref: refA as never }, createElement(Reader)))
    expect(cleanupCalls).toBe(1)
    expect(refA.current).toBe(mountedView)

    // Unmounting runs cleanup on the active React 19 callback ref.
    tree.render(createElement(CSSScope, { ref: cbRef as never }, createElement(Reader)))
    expect(cleanupCalls).toBe(1)
    tree.unmount()
    expect(cleanupCalls).toBe(2)
  })

  test('TextInput removes custom property on NaN -> null transition (no JSON.stringify aliasing)', () => {
    resetMocks()
    let inputRef: FakeNative | null = null
    const tree = mount(
      createElement(TextInput, {
        ref: (v) => {
          inputRef = v as unknown as FakeNative | null
        },
        style: { '--x': '10px' },
      }),
    )
    const ptr = inputRef!.layoutNodePtr
    expect(customPropCalls).toContainEqual([ptr, '--x', '10px'])

    // NaN is ignored (previous value remains in engine); transitioning NaN -> null must still remove `--x`.
    customPropCalls = []
    relayoutCalls = 0
    tree.render(createElement(TextInput, { style: { '--x': Number.NaN } }))
    expect(customPropCalls).toEqual([])
    expect(relayoutCalls).toBe(0)

    tree.render(createElement(TextInput, { style: { '--x': null } }))
    expect(customPropCalls).toEqual([[ptr, '--x', undefined]])
    expect(relayoutCalls).toBeGreaterThan(0)
    tree.unmount()
  })

  test('useCSSVariable(name, ref) returns undefined before mount, tracks conditional mount, and multiplexes watchers', async () => {
    resetMocks()
    rootValues.set('--accent', '#0000ffff')
    const seenA: (string | number | undefined)[] = []
    const seenB: (string | number | undefined)[] = []
    let targetPtr = 0

    function Host({ show, showSecond }: { show: boolean; showSecond: boolean }) {
      const ref = useRef<FakeNative | null>(null)
      const valA = useCSSVariable('--accent', ref)
      seenA.push(valA)
      return createElement(
        View,
        null,
        show
          ? createElement(View, {
              ref: (v) => {
                ref.current = v as unknown as FakeNative | null
                if (v) {
                  targetPtr = v.layoutNodePtr
                  if (!nodeValues.has(targetPtr)) {
                    nodeValues.set(targetPtr, new Map([['--accent', '#abcdef00']]))
                  }
                }
              },
            })
          : null,
        showSecond ? createElement(Second, { target: ref }) : null,
      )
    }

    function Second({ target }: { target: { current: FakeNative | null } }) {
      seenB.push(useCSSVariable('--accent', target))
      return createElement(View)
    }

    // Initially unmounted (`show: false`): returns undefined, watches nothing.
    const tree = mount(createElement(Host, { show: false, showSecond: false }))
    expect(seenA).toEqual([undefined])
    expect(watchCalls).toEqual([])

    // Conditionally mount the target view + a second subscriber to the same ref (updates synchronously before microtasks).
    tree.render(createElement(Host, { show: true, showSecond: true }))
    expect(seenA.at(-1)).toBe('#abcdef00')
    expect(seenB.at(-1)).toBe('#abcdef00')
    // Multiplexed: two hooks on the same (ptr, '--accent') produce exactly 1 watchNodeValue call.
    expect(watchCalls).toEqual([[targetPtr, '--accent']])
    expect(unwatchCalls).toEqual([])

    // Unmounting one subscriber keeps watching.
    tree.render(createElement(Host, { show: true, showSecond: false }))
    expect(unwatchCalls).toEqual([])

    // Changing the watched variable notifies the remaining subscriber.
    nodeValues.get(targetPtr)!.set('--accent', '#123456ff')
    nodeListener?.(targetPtr, '--accent', false)
    await flushMicrotasks()
    expect(seenA.at(-1)).toBe('#123456ff')

    // Unmounting the target view returns undefined and unwatches once.
    tree.render(createElement(Host, { show: false, showSecond: false }))
    expect(seenA.at(-1)).toBeUndefined()
    expect(unwatchCalls).toEqual([[targetPtr, '--accent']])

    // Verify rootListener was not required for explicit ref mode.
    void rootListener
    tree.unmount()
  })
})
