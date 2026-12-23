import { afterEach, describe, expect, spyOn, test } from 'bun:test'
import React, { createContext, createRef, type Context } from 'react'
import { decodeFlatMap, NucInlineFlag } from '@nucss/rn-shared/native/nativeRuntime'
import { NUC_ATTRS_PROP, NUC_INLINE_FLAGS_PROP, NUC_VARS_PROP } from '@nucss/rn-shared/native/props'
import { setScopeViewComponentForTests } from '@nucss/rn-shared/native/scope'
import {
  CssView,
  getNativeCssView,
  resetCssViewForTests,
  setCssViewLoaderForTests,
  setCssViewNativeComponentForTests,
  setTextAncestorContextForTests,
} from '../src/CssView.ts'
import { CSSScope } from '../src/index.ts'

afterEach(() => {
  resetCssViewForTests()
  setScopeViewComponentForTests(undefined)
})

type CssViewElement = { type: unknown; props: Record<string, unknown> }

function renderCssView(props: Record<string, unknown>): CssViewElement {
  return (CssView as unknown as (p: Record<string, unknown>) => CssViewElement)(props)
}

function renderWithContext<T>(
  fn: () => T,
  contextValues: Map<Context<unknown>, unknown> = new Map(),
): T {
  const internals = (
    React as unknown as {
      __CLIENT_INTERNALS_DO_NOT_USE_OR_WARN_USERS_THEY_CANNOT_UPGRADE: { H: unknown }
    }
  ).__CLIENT_INTERNALS_DO_NOT_USE_OR_WARN_USERS_THEY_CANNOT_UPGRADE
  const prevH = internals.H
  const readContext = (ctx: Context<unknown>) =>
    contextValues.has(ctx) ? contextValues.get(ctx) : (ctx as unknown as { _currentValue: unknown })._currentValue
  internals.H = {
    readContext,
    useContext: readContext,
    useRef: (init: unknown) => ({ current: init }),
    useCallback: (cb: unknown) => cb,
    useLayoutEffect: () => {},
  }
  try {
    return fn()
  } finally {
    internals.H = prevH
  }
}

describe('<CssView> & NucCssView spec', () => {
  test('lazily resolves CssViewNativeComponent with name NucCssView and interfaceOnly: true', () => {
    const g = globalThis as { __nucTestCodegenCalls?: Array<{ name: string; options: unknown }> }
    const host = getNativeCssView()
    expect(host).toBe('NucCssView')
    expect(g.__nucTestCodegenCalls).toContainEqual({
      name: 'NucCssView',
      options: { interfaceOnly: true },
    })
  })

  test('propagates real require/codegen errors instead of silently falling back to a bare string', () => {
    setCssViewLoaderForTests(() => {
      throw new Error('simulated codegen load failure')
    })
    expect(() => getNativeCssView()).toThrow(/simulated codegen load failure/)
  })

  test('is a plain React 19 function component that forwards ref without cloning fast-path props', () => {
    const FakeNativeHost = () => null
    setCssViewNativeComponentForTests(FakeNativeHost)

    expect(typeof CssView).toBe('function')
    expect(CssView.displayName).toBe('CssView')

    const ref = createRef<unknown>()
    const fastProps = { className: 'flex p-4', ref, children: 'fast' }
    const fastRendered = renderWithContext(() => renderCssView(fastProps))
    expect(fastRendered.type).toBe(FakeNativeHost)
    expect(fastRendered.props).toBe(fastProps)
    expect(fastRendered.props.ref).toBe(ref)

    const rendered = renderWithContext(() =>
      renderCssView({
        ref,
        className: 'grid grid-cols-2 gap-4',
        testID: 'grid-root',
        'data-active': 'true',
        style: { padding: 8, '--accent': '#0a84ff' },
        children: 'hello',
      }),
    )

    expect(rendered.type).toBe(FakeNativeHost)
    expect(rendered.props.ref).toBe(ref)
    expect(rendered.props.className).toBe('grid grid-cols-2 gap-4')
    expect(rendered.props.testID).toBe('grid-root')
    expect(rendered.props.style).toEqual({ padding: 8 })
    expect(decodeFlatMap(rendered.props[NUC_ATTRS_PROP] as string)).toEqual({ 'data-active': 'true' })
    expect(decodeFlatMap(rendered.props[NUC_VARS_PROP] as string)).toEqual({ '--accent': '#0a84ff' })
    expect((rendered.props[NUC_INLINE_FLAGS_PROP] as number) & NucInlineFlag.HasInlineStyle).not.toBe(0)
    expect(rendered.props.children).toBe('hello')
  })

  test('keeps the React key on the wrapper without spreading its warning getter into JSX', () => {
    setCssViewNativeComponentForTests('NucCssView')
    const element = React.createElement(CssView, { key: 'row', className: 'item' })
    const error = spyOn(console, 'error').mockImplementation(() => {})
    try {
      const host = renderWithContext(() => renderCssView(element.props as Record<string, unknown>))
      expect(error).not.toHaveBeenCalled()
      expect(element.key).toBe('row')
      expect(host.props.className).toBe('item')
      expect(Object.hasOwn(host.props, 'key')).toBe(false)
    } finally {
      error.mockRestore()
    }
  })

  test('maps aria-*, id, and tabIndex like stock RN View.js while keeping __nucAttrs encoded', () => {
    const FakeNativeHost = () => null
    setCssViewNativeComponentForTests(FakeNativeHost)

    const rendered = renderWithContext(() =>
      renderCssView({
        className: 'card',
        id: 'hero',
        tabIndex: 0,
        'aria-label': 'Hero section',
        'aria-labelledby': 'title, subtitle',
        'aria-live': 'off',
        'aria-hidden': true,
        'aria-disabled': true,
        'aria-checked': true,
        'aria-valuenow': 50,
        'aria-valuemax': 100,
      }),
    )

    expect(rendered.props.nativeID).toBe('hero')
    expect(rendered.props.focusable).toBe(true)
    expect(rendered.props.accessibilityLabel).toBe('Hero section')
    expect(rendered.props.accessibilityLabelledBy).toEqual(['title', 'subtitle'])
    expect(rendered.props.accessibilityLiveRegion).toBe('none')
    expect(rendered.props.accessibilityElementsHidden).toBe(true)
    expect(rendered.props.importantForAccessibility).toBe('no-hide-descendants')
    expect(rendered.props.accessibilityState).toEqual({
      busy: undefined,
      checked: true,
      disabled: true,
      expanded: undefined,
      selected: undefined,
    })
    expect(rendered.props.accessibilityValue).toEqual({
      max: 100,
      min: undefined,
      now: 50,
      text: undefined,
    })
    // Encoded CSS selector attributes remain intact for Fabric matching.
    const attrs = decodeFlatMap(rendered.props[NUC_ATTRS_PROP] as string)
    expect(attrs['aria-disabled']).toBe('true')
    expect(attrs['aria-checked']).toBe('true')
    expect(attrs.disabled).toBe('')

    // Nullish `aria-*` overrides still map like stock RN View.js even when `__nucAttrs` is absent.
    const nullOverride = renderWithContext(() =>
      renderCssView({
        accessibilityLabel: 'Fallback',
        'aria-label': null,
      }),
    )
    expect(nullOverride.props.accessibilityLabel).toBeNull()
  })

  test('resets TextAncestorContext to false when rendered inside <Text> and skips wrapper outside <Text>', () => {
    const FakeNativeHost = () => null
    setCssViewNativeComponentForTests(FakeNativeHost)
    const TextAncestorCtx = createContext(false)
    setTextAncestorContextForTests(TextAncestorCtx)

    // Inside <Text> (`TextAncestorContext === true`): wraps NucCssView in Provider value={false}.
    const insideText = renderWithContext(
      () => renderCssView({ className: 'inline-badge', children: 'nested text' }),
      new Map([[TextAncestorCtx as Context<unknown>, true]]),
    )
    expect(insideText.type).toBe(TextAncestorCtx.Provider)
    expect(insideText.props.value).toBe(false)
    const innerHost = insideText.props.children as { type: unknown; props: Record<string, unknown> }
    expect(innerHost.type).toBe(FakeNativeHost)
    expect(innerHost.props.className).toBe('inline-badge')

    // Outside <Text> (`TextAncestorContext === false`): returns NucCssView directly without extra Provider.
    const outsideText = renderWithContext(
      () => renderCssView({ className: 'box' }),
      new Map([[TextAncestorCtx as Context<unknown>, false]]),
    )
    expect(outsideText.type).toBe(FakeNativeHost)

    // Switching test overrides dynamically updates the active cached Host and TextAncestorContext.
    const AltHost = () => null
    setCssViewNativeComponentForTests(AltHost)
    const altRendered = renderWithContext(() => renderCssView({ className: 'box' }))
    expect(altRendered.type).toBe(AltHost)
  })

  test('CSSScope in @nucss/rn renders CssView by default to preserve the Taffy island', () => {
    const rendered = renderWithContext(() =>
      (
        CSSScope as unknown as {
          render: (p: Record<string, unknown>, r: unknown) => { props: { children: { type: unknown } } }
        }
      ).render({ className: 'grid', children: 'inside' }, null),
    )
    expect(CSSScope.displayName).toBe('CSSScope')
    expect(rendered.props.children.type).toBe(CssView)
  })
})
