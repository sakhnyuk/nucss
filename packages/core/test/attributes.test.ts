// Attributes from JSX props to the engine, through NitroUI's own renderer (its host config, unchanged) with the
// native layer stubbed. The first test is the canary of the one assumption `withAttributes` makes about NitroUI: a
// prop is applied by looking its setter up by name in the object given to `registerView` (`propSetters[key]`), so
// a name answered by the setters' prototype reaches it. If NitroUI starts checking own keys or iterating the
// setters, the test fails loudly. `bun test test/` in packages/core.
import { describe, expect, test } from 'bun:test'
import { createElement } from 'react'
import { Flag, attributeValue, controlSetters, withAttributes, type AttributeSink } from '../src/attributes'

;(globalThis as Record<string, unknown>).__DEV__ = false
// NitroUI's host config imports nitro-ui-core, whose hybrid classes come from the native runtime: a stand-in for it.
const { version } = await import('../node_modules/nitro-core/js/lib/commonjs/version.js')
;(globalThis as Record<string, unknown>).NitroModulesProxy = { version, getHybridClass: () => ({}) }
;(globalThis as Record<string, unknown>).nitroLayout = new Proxy(
  {},
  { get: (_target, key) => (key === 'NLNodeFromHandle' ? (ptr: number) => ptr : () => 0) },
)

const { createNitroRenderer } = await import('../node_modules/nitro-ui-renderer/src/NitroRendererHostConfig.ts')
const { viewRegistry } = await import('../node_modules/nitro-ui-renderer/src/ViewRegistry.ts')

/** A stand-in for a native view: every method NitroUI calls does nothing, except what the test reads. */
function fakeView(ptr: number) {
  const own = {
    layoutNodePtr: ptr,
    recognizers: undefined as unknown,
    afterUpdates: 0,
    getFrame: () => ({ x: 0, y: 0, width: 100, height: 100 }),
  }
  return new Proxy(own, {
    get(target, key) {
      if (key in target) return target[key as keyof typeof target]
      if (key === 'setGestureRecognizers') return (value: unknown) => { target.recognizers = value }
      if (key === 'afterUpdate') return () => { target.afterUpdates++ }
      return () => undefined
    },
  })
}

type Call = [string, number, ...unknown[]]

function setUp(type: string) {
  const calls: Call[] = []
  const sink: AttributeSink = {
    setAttribute: (ptr, name, value) => calls.push(['attribute', ptr, name, value]),
    setFlags: (ptr, flags) => calls.push(['flags', ptr, flags]),
  }
  const views: ReturnType<typeof fakeView>[] = []
  const registry = viewRegistry as unknown as {
    factories: Record<string, () => unknown>
    propSetters: Record<string, object>
  }
  registry.factories[type] = () => {
    const v = fakeView(100 + views.length)
    views.push(v)
    return v
  }
  registry.propSetters[type] = withAttributes(
    {
      layout() {},
      ...controlSetters(sink, (view: { setGestureRecognizers(v: unknown): void }, value: unknown[] | undefined) =>
        view.setGestureRecognizers(value),
      ),
    },
    sink,
  )
  const root = fakeView(1)
  const renderer = createNitroRenderer(root as never)
  const container = renderer.reconciler.createContainer({ rootView: root }, 1, null, false, false, 'test-', console.error, console.error, console.error, () => {}, null)
  const render = (props: Record<string, unknown>) =>
    renderer.flushSync(() => renderer.reconciler.updateContainer(createElement(type, props), container))
  return { calls, views, render }
}

describe('attributes through NitroUI', () => {
  test('NitroUI finds a setter by name in the setters object, its prototype included (the canary)', () => {
    const { calls, render } = setUp('CanaryView')
    render({ 'data-state': 'open', 'aria-checked': true, title: 'not an attribute CSS reads' })
    expect(calls).toEqual([
      ['attribute', 100, 'data-state', 'open'],
      ['attribute', 100, 'aria-checked', 'true'],
    ])
  })

  test('a changed value is set, a removed attribute removed, an equal one left', () => {
    const { calls, render } = setUp('UpdateView')
    render({ 'data-state': 'open', 'data-n': 1 })
    calls.length = 0
    render({ 'data-state': 'closed', 'data-n': 1, 'aria-hidden': false })
    expect(calls).toEqual([
      ['attribute', 100, 'data-state', 'closed'],
      ['attribute', 100, 'aria-hidden', 'false'],
    ])
    calls.length = 0
    render({ 'data-n': 1 })
    expect(calls.sort()).toEqual([
      ['attribute', 100, 'aria-hidden', undefined],
      ['attribute', 100, 'data-state', undefined],
    ])
  })

  // NitroUI calls a view's `afterUpdate` when it is created and after an update in which a setter ran. Our native
  // classes finish a prop update there (a text with nested texts builds its string's attributes), so an attribute's
  // setter, which only the prototype answers for, must count as one; and nothing of ours waits for an `afterUpdate`
  // after an update that changed no prop with a setter.
  test('afterUpdate follows an update in which a setter ran, an attribute among them, and no other', () => {
    const { views, render } = setUp('AfterUpdateView')
    render({ 'data-state': 'open' })
    expect(views[0].afterUpdates).toBe(1)
    render({ 'data-state': 'closed' })
    expect(views[0].afterUpdates).toBe(2)
    const layout = { width: 1 }
    render({ 'data-state': 'closed', layout })
    expect(views[0].afterUpdates).toBe(3)
    render({ layout })
    expect(views[0].afterUpdates).toBe(4)
    // New props, none with a setter that has work: a prop without a setter beside an unchanged one.
    render({ layout, title: 'no setter' })
    expect(views[0].afterUpdates).toBe(4)
  })

  test('inert and disabled are flags', () => {
    const { calls, render } = setUp('FlagView')
    render({ inert: true })
    render({ inert: true, disabled: false })
    render({ disabled: true })
    render({})
    expect(calls).toEqual([
      ['flags', 100, Flag.Inert],
      ['flags', 100, Flag.Inert | Flag.Control],
      // NitroUI removes the props that went first.
      ['flags', 100, Flag.Control],
      ['flags', 100, Flag.Control | Flag.Disabled],
      ['flags', 100, 0],
    ])
  })

  test("a disabled view's own gesture recognizers are detached, and the author's last list comes back", () => {
    const { views, render } = setUp('GestureView')
    const a = [{ name: 'tap' }]
    const b = [{ name: 'long press' }]
    render({ gestureRecognizers: a })
    expect(views[0].recognizers).toBe(a)
    render({ gestureRecognizers: a, disabled: true })
    expect(views[0].recognizers).toEqual([])
    // The author changes the list while the view is disabled: it stays detached.
    render({ gestureRecognizers: b, disabled: true })
    expect(views[0].recognizers).toEqual([])
    render({ gestureRecognizers: b, disabled: false })
    expect(views[0].recognizers).toBe(b)
  })
})

test("attribute values as React DOM writes them", () => {
  expect([attributeValue('x'), attributeValue(2), attributeValue(true), attributeValue(false), attributeValue(null), attributeValue(undefined)]).toEqual([
    'x', '2', 'true', 'false', undefined, undefined,
  ])
})
