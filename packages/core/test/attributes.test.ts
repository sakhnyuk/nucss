// Attributes from JSX props to the engine, through NitroUI's own renderer (its host config, unchanged) with the
// native layer stubbed. The first test is the canary of the one assumption `withAttributes` makes about NitroUI: a
// prop is applied by looking its setter up by name in the object given to `registerView` (`propSetters[key]`), so
// a name answered by the setters' prototype reaches it. If NitroUI starts checking own keys or iterating the
// setters, the test fails loudly. `bun test test/` in packages/core.
import { describe, expect, test } from 'bun:test'
import { createElement } from 'react'
import { Flag, attributeValue, controlSetters, isAttribute, withAttributes, type AttributeSink } from '../src/attributes'
import { A11yKey, a11yKey, type AccessibilitySink } from '../src/accessibility'

// NitroUI's host config imports nitro-ui-core, whose hybrid classes come from the native runtime: a stand-in for it.
import './native'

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

function setUp(type: string, withA11y = false) {
  const calls: Call[] = []
  const a11yCalls: [number, number, string | undefined][] = []
  const sink: AttributeSink = {
    setAttribute: (ptr, name, value) => calls.push(['attribute', ptr, name, value]),
    setFlags: (ptr, flags) => calls.push(['flags', ptr, flags]),
  }
  const a11y: AccessibilitySink | undefined = withA11y
    ? { set: (view, key, value) => a11yCalls.push([(view as { layoutNodePtr: number }).layoutNodePtr, key, value]) }
    : undefined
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
      className() {},
      ...controlSetters(
        sink,
        (view: { setGestureRecognizers(v: unknown): void }, value: unknown[] | undefined) =>
          view.setGestureRecognizers(value),
        a11y,
      ),
    },
    sink,
    a11y,
  )
  const root = fakeView(1)
  const renderer = createNitroRenderer(root as never)
  const container = renderer.reconciler.createContainer({ rootView: root }, 1, null, false, false, 'test-', console.error, console.error, console.error, () => {}, null)
  const render = (props: Record<string, unknown>) =>
    renderer.flushSync(() => renderer.reconciler.updateContainer(createElement(type, props), container))
  return { calls, a11yCalls, views, render }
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

describe('accessibility bridge routing', () => {
  test('role and supported aria-* go to both engine and accessibility; data-* and unsupported aria-* only to engine', () => {
    const { calls, a11yCalls, render } = setUp('A11yRoutingView', true)
    render({
      role: 'button',
      'aria-label': 'Save',
      'aria-checked': 'mixed',
      'aria-controls': 'panel-1',
      'aria-labelledby': 'heading-1',
      'data-id': '42',
    })
    expect(calls).toEqual([
      ['attribute', 100, 'role', 'button'],
      ['attribute', 100, 'aria-label', 'Save'],
      ['attribute', 100, 'aria-checked', 'mixed'],
      ['attribute', 100, 'aria-controls', 'panel-1'],
      ['attribute', 100, 'aria-labelledby', 'heading-1'],
      ['attribute', 100, 'data-id', '42'],
    ])
    expect(a11yCalls).toEqual([
      [100, A11yKey.Role, 'button'],
      [100, A11yKey.Label, 'Save'],
      [100, A11yKey.Checked, 'mixed'],
    ])
  })

  test('disabled and inert forward to accessibility and clear on false/undefined', () => {
    const { a11yCalls, render } = setUp('A11yFlagsView', true)
    render({ disabled: true, inert: true })
    expect(a11yCalls).toEqual([
      [100, A11yKey.Disabled, 'true'],
      [100, A11yKey.Inert, 'true'],
    ])
    a11yCalls.length = 0
    render({ disabled: false, inert: false })
    expect(a11yCalls).toEqual([
      [100, A11yKey.Disabled, undefined],
      [100, A11yKey.Inert, undefined],
    ])
  })

  test('clearing all a11y props on the same instance (List cell reuse) sends undefined for every cleared key', () => {
    const { a11yCalls, render } = setUp('A11yReuseView', true)
    render({ role: 'tab', 'aria-label': 'Inbox', 'aria-selected': true, inert: true, disabled: true })
    a11yCalls.length = 0
    render({ className: 'plain' })
    expect(a11yCalls.sort((a, b) => a[1] - b[1])).toEqual([
      [100, A11yKey.Role, undefined],
      [100, A11yKey.Label, undefined],
      [100, A11yKey.Disabled, undefined],
      [100, A11yKey.Inert, undefined],
      [100, A11yKey.Selected, undefined],
    ])
  })

  test('a view without a11y props makes zero accessibility calls', () => {
    const { a11yCalls, render } = setUp('A11yZeroCostView', true)
    render({ className: 'card', layout: { width: 100 }, 'data-k': 'v' })
    expect(a11yCalls).toEqual([])
  })

  test('isAttribute recognizes role, data-*, and aria-*', () => {
    expect(isAttribute('role')).toBe(true)
    expect(isAttribute('data-x')).toBe(true)
    expect(isAttribute('aria-label')).toBe(true)
    expect(isAttribute('title')).toBe(false)
    expect(a11yKey('role')).toBe(A11yKey.Role)
    expect(a11yKey('ARIA-LABEL')).toBe(A11yKey.Label)
    expect(a11yKey('aria-controls')).toBeUndefined()
  })

  test('documentElement accepts role attribute', async () => {
    const { documentElement } = await import('../src/document')
    documentElement.setAttribute('role', 'application')
    expect(documentElement.getAttribute('role')).toBe('application')
    expect(documentElement.hasAttribute('role')).toBe(true)
    documentElement.removeAttribute('role')
    expect(documentElement.getAttribute('role')).toBeNull()
  })

  test('CssTextRun routes role and aria-* to engine only and never touches CssAccessibility', async () => {
    const a11yModule = await import('../src/accessibility')
    const { spyOn } = await import('bun:test')
    const spy = spyOn(a11yModule.accessibility, 'set')
    try {
      await import('../src/textRuns')
      const registry = viewRegistry as unknown as { propSetters: Record<string, Record<string, (v: unknown, val: unknown) => void>> }
      const runSetters = registry.propSetters.CssTextRun!
      const fake = fakeView(500)
      runSetters.role!(fake, 'link')
      runSetters['aria-label']!(fake, 'Nested')
      runSetters.inert!(fake, true)
      expect(spy).not.toHaveBeenCalled()
    } finally {
      spy.mockRestore()
    }
  })

  test('TextInput diffs a11y props/flags and re-applies aria-label when placeholder changes', async () => {
    const a11yModule = await import('../src/accessibility')
    const { TextInput } = await import('../src/TextInput')
    const { RootLayoutContext } = await import('../node_modules/nitro-ui-renderer/src/contexts/RootLayoutContext.ts')
    const { spyOn } = await import('bun:test')

    const calls: [number, string | undefined][] = []
    const spy = spyOn(a11yModule.accessibility, 'set').mockImplementation((_view, key, value) => {
      calls.push([key, value])
    })

    const registry = viewRegistry as unknown as {
      factories: Record<string, (props?: unknown) => unknown>
    }
    const prevFactory = registry.factories.TextInput
    registry.factories.TextInput = () => {
      const base = fakeView(700)
      return new Proxy(base, {
        get(target, key) {
          if (key === 'addOnLayoutInvalidatedListener' || key === 'addOnTextChangedListener' || key === 'addOnSelectionChangedListener') {
            return () => ({ remove() {} })
          }
          return target[key as keyof typeof target]
        },
      })
    }

    const root = fakeView(2)
    const renderer = createNitroRenderer(root as never)
    const container = renderer.reconciler.createContainer(
      { rootView: root }, 1, null, false, false, 'ti-', console.error, console.error, console.error, () => {}, null,
    )
    const renderInput = (props: Record<string, unknown>) =>
      renderer.flushSync(() =>
        renderer.reconciler.updateContainer(
          createElement(RootLayoutContext.Provider, { value: () => {} }, createElement(TextInput, props)),
          container,
        ),
      )

    try {
      renderInput({
        role: 'searchbox',
        'aria-label': 'Query',
        'aria-required': true,
        disabled: true,
        readOnly: true,
        inert: true,
        placeholder: 'First',
      })
      expect(calls).toEqual([
        [A11yKey.Role, 'searchbox'],
        [A11yKey.Label, 'Query'],
        [A11yKey.Required, 'true'],
        [A11yKey.Disabled, 'true'],
        [A11yKey.ReadOnly, 'true'],
        [A11yKey.Inert, 'true'],
      ])

      // Updating only some props sends only the diffed keys (removed -> undefined, changed -> new, unchanged -> skipped).
      calls.length = 0
      renderInput({
        role: 'searchbox',
        'aria-label': 'Filter',
        disabled: false,
        readOnly: true,
        inert: true,
        placeholder: 'First',
      })
      expect(calls).toEqual([
        [A11yKey.Required, undefined],
        [A11yKey.Label, 'Filter'],
        [A11yKey.Disabled, undefined],
      ])

      // Changing placeholder while aria-label is active re-applies aria-label so MultilineTextInputView cannot clobber it.
      calls.length = 0
      renderInput({
        role: 'searchbox',
        'aria-label': 'Filter',
        disabled: false,
        readOnly: true,
        inert: true,
        placeholder: 'Second',
      })
      expect(calls).toEqual([[A11yKey.Label, 'Filter']])

      // Removing aria-label clears it, and subsequent placeholder changes do not re-apply Label.
      calls.length = 0
      renderInput({
        role: 'searchbox',
        disabled: false,
        readOnly: true,
        inert: true,
        placeholder: 'Second',
      })
      expect(calls).toEqual([[A11yKey.Label, undefined]])

      calls.length = 0
      renderInput({
        role: 'searchbox',
        disabled: false,
        readOnly: true,
        inert: true,
        placeholder: 'Third',
      })
      expect(calls).toEqual([])
    } finally {
      if (prevFactory !== undefined) registry.factories.TextInput = prevFactory
      spy.mockRestore()
    }
  })

  test('notifyLiveTextChanged forwards descendant text updates once any live region is active', async () => {
    const a11yModule = await import('../src/accessibility')
    const ancestor = fakeView(600)
    const childText = fakeView(601)
    a11yModule.accessibility.set(ancestor, A11yKey.Live, 'polite')
    expect(a11yModule.hasLive).toBe(true)
    const nativeBridge = a11yModule._accessibilityBridge() as unknown as { calls: unknown[][] }
    nativeBridge.calls.length = 0
    a11yModule.notifyLiveTextChanged(childText)
    expect(nativeBridge.calls).toEqual([['notifyTextChanged', childText]])
  })
})
