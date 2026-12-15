import { afterEach, describe, expect, test } from 'bun:test'
import React, { createElement, createRef, type Context } from 'react'
import { Text, View } from 'react-native'
import { decodeFlatMap, NucInlineFlag } from '@nucss/rn-shared/native/nativeRuntime'
import {
  NUC_ATTRS_PROP,
  NUC_INLINE_FLAGS_PROP,
  NUC_INLINE_KEYS_PROP,
  NUC_STYLE_CLASS_PROP,
  NUC_VARS_PROP,
} from '@nucss/rn-shared/native/props'
import { Fragment, jsx, jsxs } from '../jsx-runtime.ts'
import { jsxDEV } from '../jsx-dev-runtime.ts'
import { resetCssViewForTests, setCssViewNativeComponentForTests } from '../src/CssView.ts'
import { CssView, withCss } from '../src/index.ts'
import { resetRnViewCacheForTests, setRnViewForTests } from '../src/viewSubstitution.ts'

afterEach(() => {
  resetRnViewCacheForTests()
  resetCssViewForTests()
})

function renderCssViewDirect(props: Record<string, unknown>, ref: unknown = null) {
  const internals = (
    React as unknown as {
      __CLIENT_INTERNALS_DO_NOT_USE_OR_WARN_USERS_THEY_CANNOT_UPGRADE: { H: unknown }
    }
  ).__CLIENT_INTERNALS_DO_NOT_USE_OR_WARN_USERS_THEY_CANNOT_UPGRADE
  const prevH = internals.H
  const readContext = (ctx: Context<unknown>) => (ctx as unknown as { _currentValue: unknown })._currentValue
  internals.H = { readContext, useContext: readContext }
  try {
    const callProps = ref != null ? { ...props, ref } : props
    return (
      CssView as unknown as (p: Record<string, unknown>) => {
        type: unknown
        props: Record<string, unknown>
      }
    )(callProps)
  } finally {
    internals.H = prevH
  }
}

describe('@nucss/rn transparent <View> -> <CssView> substitution', () => {
  test('substitutes <View className="grid"> and <View> without className with CssView without double-transforming props', () => {
    const FakeHost = () => null
    setCssViewNativeComponentForTests(FakeHost)

    const gridView = jsx(View, { className: 'grid grid-cols-3 gap-2', testID: 'g' }) as {
      type: unknown
      props: Record<string, unknown>
    }
    expect(gridView.type).toBe(CssView)
    expect(gridView.props.className).toBe('grid grid-cols-3 gap-2')
    expect(gridView.props.testID).toBe('g')

    // Plain <View> without className MUST also become CssView to preserve continuous Taffy islands.
    // jsx-runtime skips transformNucProps when resolvedType === CssView so CssView runs it exactly once.
    const plainProps = { style: { padding: 12 }, children: [] }
    const plainView = jsxs(View, plainProps) as {
      type: unknown
      props: Record<string, unknown>
    }
    expect(plainView.type).toBe(CssView)
    expect(plainView.props[NUC_INLINE_KEYS_PROP]).toBeUndefined()
    const renderedPlain = renderCssViewDirect(plainView.props)
    expect(renderedPlain.type).toBe(FakeHost)
    expect(renderedPlain.props.style).toEqual({ padding: 12 })
    expect(renderedPlain.props[NUC_INLINE_KEYS_PROP]).toBe('padding')
    expect((renderedPlain.props[NUC_INLINE_FLAGS_PROP] as number) & NucInlineFlag.HasInlineStyle).not.toBe(0)

    const devView = jsxDEV(
      View,
      { className: 'flex', 'data-state': 'open', style: { '--p': '8px' } },
      undefined,
      false,
    ) as { type: unknown; props: Record<string, unknown> }
    expect(devView.type).toBe(CssView)
    expect(devView.props[NUC_ATTRS_PROP]).toBeUndefined()
    expect(devView.props[NUC_VARS_PROP]).toBeUndefined()
    const renderedDev = renderCssViewDirect(devView.props)
    expect(decodeFlatMap(renderedDev.props[NUC_ATTRS_PROP] as string)).toEqual({ 'data-state': 'open' })
    expect(decodeFlatMap(renderedDev.props[NUC_VARS_PROP] as string)).toEqual({ '--p': '8px' })
  })

  test('does not recurse on <CssView> and leaves <Text>, foreign <LiquidGlassView>, Fragment, and strings untouched', () => {
    const explicit = jsx(CssView, { className: 'grid', 'data-x': '1' }) as {
      type: unknown
      props: Record<string, unknown>
    }
    expect(explicit.type).toBe(CssView)
    expect(explicit.props.className).toBe('grid')
    // CssView normalizes on render; jsx-runtime does not transform it a second time.
    expect(explicit.props[NUC_ATTRS_PROP]).toBeUndefined()

    // Non-CssView components (<Text>, <LiquidGlassView>) ARE normalized in jsx-runtime.
    const textEl = jsx(Text, { className: 'text-lg', 'data-role': 'title' }) as {
      type: unknown
      props: Record<string, unknown>
    }
    expect(textEl.type).toBe(Text)
    expect(textEl.props.className).toBe('text-lg')
    expect(decodeFlatMap(textEl.props[NUC_ATTRS_PROP] as string)).toEqual({ 'data-role': 'title' })

    function LiquidGlassView(): null {
      return null
    }
    const glass = jsx(LiquidGlassView, { className: 'rounded-2xl p-4', style: { '--blur': '12px' } }) as {
      type: unknown
      props: Record<string, unknown>
    }
    expect(glass.type).toBe(LiquidGlassView)
    expect(glass.props.className).toBe('rounded-2xl p-4')
    expect(decodeFlatMap(glass.props[NUC_VARS_PROP] as string)).toEqual({ '--blur': '12px' })

    const fragProps = { children: 'ok' }
    const frag = jsx(Fragment, fragProps) as { type: unknown; props: unknown }
    expect(frag.type).toBe(Fragment)
    expect(frag.props).toBe(fragProps)

    const intrinsic = jsx('View', { className: 'p-2' }) as { type: unknown }
    expect(intrinsic.type).toBe('View')
  })

  test('preserves ref, style, data-*, aria-* across substitution and keeps React.createElement / withCss neutral', () => {
    const ref = createRef<unknown>()
    const el = jsx(View, {
      ref,
      className: 'bg-red-500',
      'data-id': 'card-1',
      'aria-label': 'Card',
      style: { opacity: 0.9 },
    }) as { type: unknown; props: Record<string, unknown> }
    expect(el.type).toBe(CssView)
    expect(el.props.ref).toBe(ref)
    expect(el.props['aria-label']).toBe('Card')
    expect(el.props.style).toEqual({ opacity: 0.9 })

    // React.createElement bypasses jsx-runtime and leaves stock View intact.
    const raw = createElement(View as never, { testID: 'raw' }) as { type: unknown }
    expect(raw.type).toBe(View)

    // withCss(View) wraps the passed component without breaking its identity.
    const Wrapped = withCss(View as never)
    const rendered = (
      Wrapped as unknown as { render: (p: Record<string, unknown>, r: unknown) => { type: unknown } }
    ).render({ className: 'p-4' }, null)
    expect(rendered.type).toBe(View)
  })

  test('supports test override via setRnViewForTests', () => {
    function CustomMockView(): null {
      return null
    }
    setRnViewForTests(CustomMockView)
    const el = jsx(CustomMockView, { className: 'p-2' }) as { type: unknown }
    expect(el.type).toBe(CssView)
  })
})

describe('React Native composite hosts', () => {
  for (const name of ['TouchableOpacity', 'TouchableHighlight', 'Modal']) {
    test(`${name} carries className to its styled host`, () => {
      const Component = (require('react-native') as Record<string, () => null>)[name]
      const ref = createRef<unknown>()
      const Wrapped = withCss(Component) as unknown as { render: (props: unknown, ref: unknown) => unknown }
      for (const element of [
        jsx(Component, { className: 'card', ref }),
        jsxDEV(Component, { className: 'card', ref }, undefined, false),
        Wrapped.render({ className: 'card' }, ref),
      ]) {
        const { type, props } = element as { type: unknown; props: Record<string, unknown> }
        expect(type).toBe(Component)
        expect(props.ref).toBe(ref)
        expect('className' in props).toBe(false)
        expect(props.style).toEqual({ [NUC_STYLE_CLASS_PROP]: 'card' })
      }
    })
  }
})
