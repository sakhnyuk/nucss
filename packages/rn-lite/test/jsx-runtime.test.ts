import { afterEach, describe, expect, mock, test } from 'bun:test'
import { Fragment, jsx, jsxs } from '../jsx-runtime.ts'
import { jsxDEV } from '../jsx-dev-runtime.ts'
import { withCss } from '@nucss/rn-shared/native/withCss'
import { decodeFlatMap, encodeFlatMap, NucInlineFlag } from '@nucss/rn-shared/native/nativeRuntime'
import {
  NUC_ATTRS_PROP,
  NUC_INLINE_FLAGS_PROP,
  NUC_INLINE_KEYS_PROP,
  NUC_STYLE_CLASS_PROP,
  NUC_STYLE_VARS_PROP,
  NUC_STYLE_INLINE_FLAGS_PROP,
  NUC_STYLE_INLINE_KEYS_PROP,
  NUC_VARS_PROP,
  resetPropsWarnings,
  transformNucProps,
} from '@nucss/rn-shared/native/props'

afterEach(() => {
  delete (globalThis as { __DEV__?: boolean }).__DEV__
  resetPropsWarnings()
})

describe('transformNucProps & jsx-runtime', () => {
  test('zero-allocation fast path when no CSS-relevant props are passed', () => {
    const plain = { testID: 'box', onPress: () => {} }
    expect(transformNucProps(plain)).toBe(plain)

    const onlyClassName = { className: 'p-4 flex' }
    expect(transformNucProps(onlyClassName)).toBe(onlyClassName)

    const el = jsx('View', plain) as { props: unknown }
    expect(el.props).toBe(plain)
  })

  test('passes Fragment and symbol types through untouched', () => {
    const props = { children: 'hello' }
    const frag = jsx(Fragment, props) as { type: unknown; props: unknown }
    expect(frag.type).toBe(Fragment)
    expect(frag.props).toBe(props)

    const devFrag = jsxDEV(Fragment, props, undefined, false) as { type: unknown; props: unknown }
    expect(devFrag.type).toBe(Fragment)
    expect(devFrag.props).toBe(props)
  })

  test('encodes data-*, aria-*, dir, role, disabled, inert into __nucAttrs while preserving original RN props', () => {
    const el = jsx('Pressable', {
      className: 'btn',
      'data-variant': 'primary',
      'data-expr': 'a=1;b=2',
      'data-count': 3,
      'aria-selected': true,
      dir: 'rtl',
      role: 'button',
      disabled: true,
      inert: true,
    }) as { props: Record<string, unknown> }

    expect(el.props.className).toBe('btn')
    expect(el.props['aria-selected']).toBe(true)
    expect(el.props.role).toBe('button')
    expect(el.props.disabled).toBe(true)

    const attrs = decodeFlatMap(el.props[NUC_ATTRS_PROP] as string)
    expect(attrs).toEqual({
      'data-variant': 'primary',
      'data-expr': 'a=1;b=2',
      'data-count': '3',
      'aria-selected': 'true',
      dir: 'rtl',
      role: 'button',
      disabled: '',
      inert: '',
    })

    const flags = el.props[NUC_INLINE_FLAGS_PROP] as number
    expect(flags & NucInlineFlag.HasDisabledProp).not.toBe(0)
    expect(flags & NucInlineFlag.Disabled).not.toBe(0)
    expect(flags & NucInlineFlag.Inert).not.toBe(0)
  })

  test('strips --* custom properties from flat style and nested style arrays without mutating plain styles', () => {
    const plainStyle = { paddingTop: 8, backgroundColor: '#fff' }
    const plainEl = jsx('View', { className: 'card', style: plainStyle }) as {
      props: Record<string, unknown>
    }
    // Style reference is preserved without cloning when no `--*` keys exist.
    expect(plainEl.props.style).toBe(plainStyle)
    expect(plainEl.props[NUC_VARS_PROP]).toBeUndefined()
    expect(plainEl.props[NUC_INLINE_KEYS_PROP]).toBe('backgroundColor,paddingTop')
    expect((plainEl.props[NUC_INLINE_FLAGS_PROP] as number) & NucInlineFlag.HasInlineStyle).not.toBe(0)

    // Style containing ONLY `--*` keys becomes `undefined` so RN dev mode never warns.
    const onlyVarsEl = jsx('View', {
      className: 'card',
      style: { '--accent': '#0a84ff', '--scale': 2, '--empty': '' },
    }) as { props: Record<string, unknown> }
    expect(onlyVarsEl.props.style).toBeUndefined()
    expect(decodeFlatMap(onlyVarsEl.props[NUC_VARS_PROP] as string)).toEqual({
      '--accent': '#0a84ff',
      '--scale': '2',
    })

    // Nested style array with mixed RN styles and `--*` vars.
    const base = { opacity: 0.9 }
    const nestedEl = jsxs('View', {
      style: [base, false, [{ '--gap': '12px', margin: 4 }, { '--gap': '16px', '--empty': null }]],
      children: [],
    }) as { props: Record<string, unknown> }
    expect(nestedEl.props.style).toEqual([base, false, [{ margin: 4 }]])
    expect(decodeFlatMap(nestedEl.props[NUC_VARS_PROP] as string)).toEqual({
      '--gap': '16px',
    })
    expect(nestedEl.props[NUC_INLINE_KEYS_PROP]).toBe('margin,opacity')
  })

  test('WeakMap forwards stripped --* vars through composite components that only forward style', () => {
    const outer = jsx('MyCard', {
      style: { backgroundColor: '#111', '--accent': '#ff0066' },
    }) as { props: Record<string, unknown> }

    // Simulate `const MyCard = ({ style }) => <View style={[styles.base, style]} />` dropping `...rest`
    const forwardedStyle = outer.props.style
    expect(forwardedStyle).toEqual({ backgroundColor: '#111' })

    const inner = jsxDEV(
      'View',
      {
        className: 'surface',
        style: [{ padding: 10 }, forwardedStyle],
      },
      undefined,
      false,
    ) as { props: Record<string, unknown> }

    expect(decodeFlatMap(inner.props[NUC_VARS_PROP] as string)).toEqual({
      '--accent': '#ff0066',
    })
    expect(inner.props[NUC_INLINE_KEYS_PROP]).toBe('backgroundColor,padding')
  })

  test('records ExplicitColor flag for style.color and non-currentColor color prop (Req #3)', () => {
    const textWithStyleColor = jsx('Text', {
      className: 'text-red-500',
      style: { color: '#00ff00', fontSize: 16 },
    }) as { props: Record<string, unknown> }
    expect(
      (textWithStyleColor.props[NUC_INLINE_FLAGS_PROP] as number) & NucInlineFlag.ExplicitColor,
    ).not.toBe(0)
    expect(textWithStyleColor.props[NUC_INLINE_KEYS_PROP]).toBe('color,fontSize')

    const svgWithColor = jsx('RNSVGSvgView', {
      className: 'text-blue-500',
      color: '#123456',
    }) as { props: Record<string, unknown> }
    expect(
      (svgWithColor.props[NUC_INLINE_FLAGS_PROP] as number) & NucInlineFlag.ExplicitColor,
    ).not.toBe(0)

    const svgCurrentColor = jsx('RNSVGSvgView', {
      className: 'text-blue-500',
      color: 'currentColor',
    }) as { props: Record<string, unknown> }
    expect(svgCurrentColor.props[NUC_INLINE_FLAGS_PROP]).toBeUndefined()

    // `style={{ color: 'currentColor' }}` and `style={{ color: null }}` must NOT set ExplicitColor.
    const styleCurrentColor = jsx('Text', {
      className: 'text-blue-500',
      style: { color: 'currentColor' },
    }) as { props: Record<string, unknown> }
    expect(
      ((styleCurrentColor.props[NUC_INLINE_FLAGS_PROP] as number) ?? 0) & NucInlineFlag.ExplicitColor,
    ).toBe(0)

    const styleNullColor = jsx('Text', {
      className: 'text-blue-500',
      style: { color: null },
    }) as { props: Record<string, unknown> }
    expect(
      ((styleNullColor.props[NUC_INLINE_FLAGS_PROP] as number) ?? 0) & NucInlineFlag.ExplicitColor,
    ).toBe(0)
  })

  test('resets forwarded __nuc* props and flags when overridden with false/null/undefined', () => {
    const outer = jsx('Pressable', {
      'data-open': 'true',
      'aria-busy': true,
      disabled: true,
      inert: true,
      style: { '--accent': '#ff0066' },
    }) as { props: Record<string, unknown> }

    // Child spreads outer props and overrides disabled/inert/data-*/aria-*/--accent.
    const cleared = jsx('Pressable', {
      ...outer.props,
      'data-open': null,
      'aria-busy': undefined,
      disabled: false,
      inert: false,
      style: { '--accent': null },
    }) as { props: Record<string, unknown> }

    expect(cleared.props[NUC_ATTRS_PROP]).toBeUndefined()
    expect(NUC_ATTRS_PROP in cleared.props).toBe(false)
    expect(cleared.props[NUC_VARS_PROP]).toBeUndefined()
    expect(NUC_VARS_PROP in cleared.props).toBe(false)

    const flags = cleared.props[NUC_INLINE_FLAGS_PROP] as number
    expect(flags & NucInlineFlag.HasDisabledProp).not.toBe(0)
    expect(flags & NucInlineFlag.Disabled).toBe(0)
    expect(flags & NucInlineFlag.Inert).toBe(0)

    // Clearing disabled to undefined also clears HasDisabledProp and deletes __nucInlineFlags.
    const allCleared = jsx('Pressable', {
      ...cleared.props,
      disabled: undefined,
    }) as { props: Record<string, unknown> }
    expect(allCleared.props[NUC_INLINE_FLAGS_PROP]).toBeUndefined()
    expect(NUC_INLINE_FLAGS_PROP in allCleared.props).toBe(false)

    // Overriding forwarded color / style clears ExplicitColor, HasInlineStyle, and __nucInlineKeys.
    const styledOuter = jsx('Text', {
      color: 'red',
      style: { color: 'red', opacity: 0.5 },
    }) as { props: Record<string, unknown> }
    expect(styledOuter.props[NUC_INLINE_KEYS_PROP]).toBe('color,opacity')

    const clearedInline = jsx('Text', {
      ...styledOuter.props,
      color: 'currentColor',
      style: undefined,
    }) as { props: Record<string, unknown> }
    expect(clearedInline.props[NUC_INLINE_FLAGS_PROP]).toBeUndefined()
    expect(NUC_INLINE_FLAGS_PROP in clearedInline.props).toBe(false)
    expect(clearedInline.props[NUC_INLINE_KEYS_PROP]).toBeUndefined()
    expect(NUC_INLINE_KEYS_PROP in clearedInline.props).toBe(false)

    const clearedStyleColor = jsx('Text', {
      ...styledOuter.props,
      color: undefined,
      style: { color: null },
    }) as { props: Record<string, unknown> }
    expect(
      ((clearedStyleColor.props[NUC_INLINE_FLAGS_PROP] as number) ?? 0) &
        NucInlineFlag.ExplicitColor,
    ).toBe(0)
    expect(clearedStyleColor.props[NUC_INLINE_KEYS_PROP]).toBe('color')
  })

  test('encodeFlatMap skips keys that become empty after separator sanitization', () => {
    expect(encodeFlatMap({ '': 'a', '\x1e': 'b', '\x1f\x1e': 'c' })).toBe('')
    expect(encodeFlatMap({ '\x1e': 'skip', ok: 'val\x1f1' })).toBe('ok\x1eval1')
  })

  test('ignores NaN/Infinity custom property values with one-time dev warning', () => {
    ;(globalThis as { __DEV__?: boolean }).__DEV__ = true
    const warnings: string[] = []
    const origWarn = console.warn
    console.warn = (...args: unknown[]) => warnings.push(String(args[0]))
    try {
      const el = jsx('View', {
        style: { '--bad': Number.NaN, '--inf': Number.POSITIVE_INFINITY, '--ok': 42 },
      }) as { props: Record<string, unknown> }
      expect(decodeFlatMap(el.props[NUC_VARS_PROP] as string)).toEqual({ '--ok': '42' })
      expect(warnings.length).toBe(2)
      expect(warnings[0]).toContain('non-finite')
    } finally {
      console.warn = origWarn
    }
  })
})

describe('React Native composite hosts', () => {
  // React Native's ActivityIndicator gives `style` to an outer View and spreads the rest onto
  // the native indicator; ImageBackground gives `style` to an outer View and the rest to an Image.
  function ActivityIndicator(): null {
    return null
  }
  function ImageBackground(): null {
    return null
  }
  function TouchableOpacity() { return null }
  function TouchableHighlight() { return null }
  function Modal() { return null }
  function TouchableWithoutFeedback() { return null }
  function TouchableNativeFeedback() { return null }
  function Pressable() { return null }

  mock.module('react-native', () => ({
    TurboModuleRegistry: { get: () => null },
    ActivityIndicator,
    ImageBackground,
    TouchableOpacity,
    TouchableHighlight,
    Modal,
    TouchableWithoutFeedback,
    TouchableNativeFeedback,
    Pressable,
  }))

  for (const Component of [TouchableOpacity, TouchableHighlight, Modal]) {
    test(`${Component.name} carries className to its styled host`, () => {
      type Props = Record<string, unknown>
      type Element = { type: unknown; props: Props }
      const ref = { current: null }
      const onPress = () => {}
      const style = [{ width: 48 }, [false, { padding: 4, '--gap': '6px' }]]
      const input = { className: '  card  ', style, onPress }
      const Wrapped = withCss(Component) as unknown as { render: (p: Props, r: unknown) => Element }
      for (const element of [
        jsx(Component, { ...input, ref }) as Element,
        jsxDEV(Component, { ...input, ref }, undefined, false) as Element,
        Wrapped.render(input, ref),
      ]) {
        expect(element.type).toBe(Component)
        const { props } = element
        expect(props.ref).toBe(ref)
        expect(props.onPress).toBe(onPress)
        expect('className' in props).toBe(false)
        expect(props[NUC_VARS_PROP]).toBeUndefined()
        expect(props[NUC_INLINE_KEYS_PROP]).toBeUndefined()
        expect(props.style).toEqual([
          {
            [NUC_STYLE_CLASS_PROP]: 'card',
            [NUC_STYLE_VARS_PROP]: encodeFlatMap({ '--gap': '6px' }),
            [NUC_STYLE_INLINE_FLAGS_PROP]: NucInlineFlag.HasInlineStyle,
            [NUC_STYLE_INLINE_KEYS_PROP]: 'padding,width',
          },
          [{ width: 48 }, [false, { padding: 4 }]],
        ])
      }
      const next = jsx(Component, { className: 'row' }) as Element
      expect(next.props.style).toEqual({ [NUC_STYLE_CLASS_PROP]: 'row' })
      const inline = { width: 48 }
      const cleared = jsx(Component, { className: '', style: inline }) as Element
      expect(cleared.props.style).toBe(inline)
      expect('className' in cleared.props).toBe(false)
      const varsOnly = jsx(Component, { style: { '--gap': '2px' } }) as Element
      expect(varsOnly.props.style).toEqual({ [NUC_STYLE_VARS_PROP]: encodeFlatMap({ '--gap': '2px' }) })
    })
  }

  test('the single child of a feedback touchable keeps its own props', () => {
    for (const Wrapper of [TouchableWithoutFeedback, TouchableNativeFeedback]) {
      const ref = { current: null }
      const onPress = () => {}
      const onLayout = () => {}
      const style = { width: 40 }
      const child = jsx('View', { className: 'child', ref, style, onLayout, accessibilityLabel: 'Open' }) as {
        props: Record<string, unknown>
      }
      const el = jsx(Wrapper, { children: child, onPress }) as { props: Record<string, unknown> }
      expect(el.props.onPress).toBe(onPress)
      expect(el.props.children).toBe(child)
      expect(child.props.className).toBe('child')
      expect(child.props.style).toBe(style)
      expect(child.props.ref).toBe(ref)
      expect(child.props.onLayout).toBe(onLayout)
      expect(child.props.accessibilityLabel).toBe('Open')
    }
  })

  test('Pressable and a user component named TouchableOpacity keep the class prop', () => {
    const User = function TouchableOpacity() { return null }
    for (const Component of [Pressable, User]) {
      const el = jsx(Component, { className: 'card', style: { margin: 2 } }) as { props: Record<string, unknown> }
      expect(el.props.className).toBe('card')
      expect(el.props.style).toEqual({ margin: 2 })
    }
  })

  test('className travels inside style, where React Native applies style', () => {
    const spinner = jsx(ActivityIndicator, {
      className: 'absolute inset-0 text-white',
      style: { margin: 2 },
      size: 'small',
    }) as { props: Record<string, unknown> }
    expect(spinner.props.className).toBeUndefined()
    expect(spinner.props.size).toBe('small')
    // Outer `style`'s inline keys travel only inside the style carrier, not on `...rest` (inner host).
    expect(spinner.props[NUC_INLINE_KEYS_PROP]).toBeUndefined()
    expect(spinner.props[NUC_INLINE_FLAGS_PROP]).toBeUndefined()
    expect(spinner.props.style).toEqual([
      {
        [NUC_STYLE_CLASS_PROP]: 'absolute inset-0 text-white',
        [NUC_STYLE_INLINE_FLAGS_PROP]: NucInlineFlag.HasInlineStyle,
        [NUC_STYLE_INLINE_KEYS_PROP]: 'margin',
      },
      { margin: 2 },
    ])

    // Non-style props on the inner host (e.g. `color` on ActivityIndicator) still normalize normally.
    const coloredSpinner = jsx(ActivityIndicator, {
      className: 'p-2',
      style: { margin: 2 },
      color: '#ff0000',
    }) as { props: Record<string, unknown> }
    expect(coloredSpinner.props[NUC_INLINE_KEYS_PROP]).toBeUndefined()
    expect(coloredSpinner.props[NUC_INLINE_FLAGS_PROP]).toBe(NucInlineFlag.ExplicitColor)

    const background = jsxDEV(ImageBackground, { className: 'size-10', source: 1 }, undefined, false) as {
      props: Record<string, unknown>
    }
    expect(background.props.className).toBeUndefined()
    expect(background.props.style).toEqual({ [NUC_STYLE_CLASS_PROP]: 'size-10' })

    // ImageBackground with both outer className/style and inner imageClassName/imageStyle:
    // className+style go to the outer View via style carrier; imageClassName+imageStyle go to the
    // inner Image via imageStyle carrier without outer style keys leaking into __nucInlineKeys.
    const styledBg = jsx(ImageBackground, {
      className: 'w-full h-40',
      style: { margin: 8 },
      imageClassName: 'rounded-xl opacity-80',
      imageStyle: { tintColor: '#ff0000' },
      source: 1,
    }) as { props: Record<string, unknown> }
    expect(styledBg.props.className).toBeUndefined()
    expect('imageClassName' in styledBg.props).toBe(false)
    expect(styledBg.props[NUC_INLINE_KEYS_PROP]).toBeUndefined()
    expect(styledBg.props[NUC_INLINE_FLAGS_PROP]).toBeUndefined()
    expect(styledBg.props.style).toEqual([
      {
        [NUC_STYLE_CLASS_PROP]: 'w-full h-40',
        [NUC_STYLE_INLINE_FLAGS_PROP]: NucInlineFlag.HasInlineStyle,
        [NUC_STYLE_INLINE_KEYS_PROP]: 'margin',
      },
      { margin: 8 },
    ])
    expect(styledBg.props.imageStyle).toEqual([
      {
        [NUC_STYLE_CLASS_PROP]: 'rounded-xl opacity-80',
        [NUC_STYLE_INLINE_FLAGS_PROP]: NucInlineFlag.HasInlineStyle,
        [NUC_STYLE_INLINE_KEYS_PROP]: 'tintColor',
      },
      { tintColor: '#ff0000' },
    ])

    // ImageBackground with outer style + imageClassName (no outer className): outer style keys
    // must still not leak into __nucInlineKeys on the inner Image.
    const imageClassOnlyBg = jsx(ImageBackground, {
      style: { opacity: 1 },
      imageClassName: 'opacity-50',
      source: 1,
    }) as { props: Record<string, unknown> }
    expect('imageClassName' in imageClassOnlyBg.props).toBe(false)
    expect(imageClassOnlyBg.props[NUC_INLINE_KEYS_PROP]).toBeUndefined()
    expect(imageClassOnlyBg.props[NUC_INLINE_FLAGS_PROP]).toBeUndefined()
    expect(imageClassOnlyBg.props.style).toEqual({ opacity: 1 })
    expect(imageClassOnlyBg.props.imageStyle).toEqual({ [NUC_STYLE_CLASS_PROP]: 'opacity-50' })

    const WrappedBg = withCss(ImageBackground)
    const wrappedBg = (WrappedBg as unknown as { render: (p: unknown, r: unknown) => { props: Record<string, unknown> } })
      .render({ className: 'h-32', imageClassName: 'rounded-lg', source: 1 }, null)
    expect(wrappedBg.props.className).toBeUndefined()
    expect('imageClassName' in wrappedBg.props).toBe(false)
    expect(wrappedBg.props.style).toEqual({ [NUC_STYLE_CLASS_PROP]: 'h-32' })
    expect(wrappedBg.props.imageStyle).toEqual({ [NUC_STYLE_CLASS_PROP]: 'rounded-lg' })

    const Wrapped = withCss(ActivityIndicator)
    const wrapped = (Wrapped as unknown as { render: (p: unknown, r: unknown) => { props: Record<string, unknown> } })
      .render({ className: 'absolute' }, null)
    expect(wrapped.props.className).toBeUndefined()
    expect(wrapped.props.style).toEqual({ [NUC_STYLE_CLASS_PROP]: 'absolute' })
  })

  test('other components keep className as a prop', () => {
    function Card(): null {
      return null
    }
    const view = jsx('View', { className: 'p-4' }) as { props: Record<string, unknown> }
    expect(view.props.className).toBe('p-4')
    const card = jsxs(Card, { className: 'p-4', style: { margin: 2 } }) as { props: Record<string, unknown> }
    expect(card.props.className).toBe('p-4')
    expect(card.props.style).toEqual({ margin: 2 })
  })
})
