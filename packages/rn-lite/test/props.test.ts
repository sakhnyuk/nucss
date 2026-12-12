import { afterEach, describe, expect, test } from 'bun:test'
import type {
  ActivityIndicatorProps,
  FlatListProps,
  ImageBackgroundProps,
  KeyboardAvoidingViewProps,
  RefreshControlProps,
  SafeAreaViewProps,
  ScrollViewProps,
  SectionListProps,
  SwitchProps,
  TouchableHighlightProps,
  TouchableNativeFeedbackProps,
  TouchableWithoutFeedbackProps,
  VirtualizedListProps,
} from 'react-native'
import { decodeFlatMap, NucInlineFlag } from '@nucss/rn-shared/native/nativeRuntime'
import {
  NUC_ATTRS_PROP,
  NUC_INLINE_FLAGS_PROP,
  NUC_INLINE_KEYS_PROP,
  NUC_STYLE_CLASS_PROP,
  NUC_STYLE_INLINE_FLAGS_PROP,
  NUC_STYLE_INLINE_KEYS_PROP,
  NUC_STYLE_VARS_PROP,
  resetPropsWarnings,
  transformNucProps,
} from '@nucss/rn-shared/native/props'
import { registerCssTarget, resetCssTargetsForTest } from '@nucss/rn-shared/native/targets'

afterEach(() => {
  delete (globalThis as { __DEV__?: boolean }).__DEV__
  resetPropsWarnings()
  resetCssTargetsForTest()
})

describe('props.ts Wave 2 (composite props, states, direct target props)', () => {
  test('contentContainerClassName injects memoized frozen carrier into contentContainerStyle and preserves inline priority', () => {
    const first = transformNucProps({
      contentContainerClassName: 'p-4 gap-3',
      contentContainerStyle: { paddingBottom: 24, '--gap': '12px' },
    }) as Record<string, unknown>

    expect('contentContainerClassName' in first).toBe(false)
    expect(Array.isArray(first.contentContainerStyle)).toBe(true)
    const [carrier1, cleaned1] = first.contentContainerStyle as [
      Record<string, unknown>,
      Record<string, unknown>,
    ]
    expect(Object.isFrozen(carrier1)).toBe(true)
    expect(carrier1[NUC_STYLE_CLASS_PROP]).toBe('p-4 gap-3')
    expect(decodeFlatMap(carrier1[NUC_STYLE_VARS_PROP] as string)).toEqual({ '--gap': '12px' })
    expect(carrier1[NUC_STYLE_INLINE_KEYS_PROP]).toBe('paddingBottom')
    expect((carrier1[NUC_STYLE_INLINE_FLAGS_PROP] as number) & NucInlineFlag.HasInlineStyle).not.toBe(0)
    expect(cleaned1).toEqual({ paddingBottom: 24 })

    // Second render with identical className / inline keys reuses the exact carrier object reference.
    const second = transformNucProps({
      contentContainerClassName: 'p-4 gap-3',
      contentContainerStyle: { paddingBottom: 24, '--gap': '12px' },
    }) as Record<string, unknown>
    const [carrier2] = second.contentContainerStyle as [Record<string, unknown>]
    expect(carrier2).toBe(carrier1)

    // Without contentContainerStyle, contentContainerStyle becomes the carrier directly.
    const classOnly = transformNucProps({
      contentContainerClassName: 'px-6',
    }) as Record<string, unknown>
    expect(classOnly.contentContainerStyle).toEqual({
      [NUC_STYLE_CLASS_PROP]: 'px-6',
    })

    // Clearing contentContainerClassName to undefined strips the prop and leaves plain style untouched.
    const plainStyle = { paddingTop: 8 }
    const cleared = transformNucProps({
      contentContainerClassName: undefined,
      contentContainerStyle: plainStyle,
    }) as Record<string, unknown>
    expect('contentContainerClassName' in cleared).toBe(false)
    expect(cleared.contentContainerStyle).toBe(plainStyle)

    // Zero-allocation fast path when only plain contentContainerStyle is passed.
    const plainOnly = { contentContainerStyle: plainStyle }
    expect(transformNucProps(plainOnly)).toBe(plainOnly)

    // M3 regression: re-running transformNucProps on inner ScrollContentView/FlatList style
    // containing the frozen carrier must NOT pollute __nucInlineKeys or HasInlineStyle.
    const innerWithPlain = transformNucProps({
      style: [carrier1, { paddingBottom: 12 }],
    }) as Record<string, unknown>
    expect(innerWithPlain[NUC_INLINE_KEYS_PROP]).toBe('paddingBottom')
    expect(
      ((innerWithPlain[NUC_INLINE_FLAGS_PROP] as number) ?? 0) & NucInlineFlag.HasInlineStyle,
    ).not.toBe(0)
    expect(innerWithPlain.style).toEqual([carrier1, { paddingBottom: 12 }])

    const carrierOnlyProps = { style: carrier1 }
    const innerCarrierOnly = transformNucProps(carrierOnlyProps) as Record<string, unknown>
    expect(innerCarrierOnly).toBe(carrierOnlyProps)
    expect(NUC_INLINE_KEYS_PROP in innerCarrierOnly).toBe(false)
    expect(NUC_INLINE_FLAGS_PROP in innerCarrierOnly).toBe(false)
  })

  test('columnWrapperClassName injects carrier for numColumns > 1 and warns/ignores when numColumns <= 1', () => {
    const multi = transformNucProps({
      numColumns: 2,
      columnWrapperClassName: 'gap-3 justify-between',
      columnWrapperStyle: { marginBottom: 8 },
    }) as Record<string, unknown>
    expect('columnWrapperClassName' in multi).toBe(false)
    expect(Array.isArray(multi.columnWrapperStyle)).toBe(true)
    const [carrier, style] = multi.columnWrapperStyle as [
      Record<string, unknown>,
      Record<string, unknown>,
    ]
    expect(carrier[NUC_STYLE_CLASS_PROP]).toBe('gap-3 justify-between')
    expect(carrier[NUC_STYLE_INLINE_KEYS_PROP]).toBe('marginBottom')
    expect(style).toEqual({ marginBottom: 8 })

    ;(globalThis as { __DEV__?: boolean }).__DEV__ = true
    const warnings: string[] = []
    const origWarn = console.warn
    console.warn = (...args: unknown[]) => warnings.push(String(args[0]))
    try {
      const single = transformNucProps({
        numColumns: 1,
        columnWrapperClassName: 'gap-3',
      }) as Record<string, unknown>
      expect('columnWrapperClassName' in single).toBe(false)
      expect(single.columnWrapperStyle).toBeUndefined()
      expect(warnings.length).toBe(1)
      expect(warnings[0]).toContain('numColumns > 1')
    } finally {
      console.warn = origWarn
    }
  })

  test('syncs :disabled, :checked, :invalid, and HasChangeHandler flags from JSX/ARIA/accessibilityState', () => {
    const ariaDisabled = transformNucProps({
      className: 'btn',
      'aria-disabled': 'true',
    }) as Record<string, unknown>
    expect(
      (ariaDisabled[NUC_INLINE_FLAGS_PROP] as number) &
        (NucInlineFlag.HasDisabledProp | NucInlineFlag.Disabled),
    ).toBe(NucInlineFlag.HasDisabledProp | NucInlineFlag.Disabled)
    expect(decodeFlatMap(ariaDisabled[NUC_ATTRS_PROP] as string).disabled).toBe('')

    const accDisabledAndChecked = transformNucProps({
      className: 'item',
      accessibilityState: { disabled: false, checked: true },
    }) as Record<string, unknown>
    const accFlags = accDisabledAndChecked[NUC_INLINE_FLAGS_PROP] as number
    expect(accFlags & NucInlineFlag.HasDisabledProp).not.toBe(0)
    expect(accFlags & NucInlineFlag.Disabled).toBe(0)
    expect(accFlags & NucInlineFlag.Checked).not.toBe(0)

    const sw = transformNucProps({
      className: 'sw',
      value: true,
      onValueChange: () => {},
    }) as Record<string, unknown>
    const swFlags = sw[NUC_INLINE_FLAGS_PROP] as number
    expect(swFlags & NucInlineFlag.Checked).not.toBe(0)
    expect(swFlags & NucInlineFlag.HasChangeHandler).not.toBe(0)

    // String `value` on TextInput must NOT trigger Checked or break fast path.
    const textInputPlain = { value: 'hello', editable: true }
    expect(transformNucProps(textInputPlain)).toBe(textInputPlain)

    // `aria-invalid`: true / 'true' / 'grammar' / 'spelling' set Invalid; 'false' clears it.
    for (const val of [true, 'true', 'grammar', 'spelling']) {
      const inv = transformNucProps({ 'aria-invalid': val }) as Record<string, unknown>
      expect((inv[NUC_INLINE_FLAGS_PROP] as number) & NucInlineFlag.Invalid).not.toBe(0)
    }
    const valid = transformNucProps({ 'aria-invalid': 'false' }) as Record<string, unknown>
    expect(((valid[NUC_INLINE_FLAGS_PROP] as number) ?? 0) & NucInlineFlag.Invalid).toBe(0)
  })

  test('M1 regression: RN 0.88.2 Switch.js inner Android/iOS host props preserve Checked and do not falsely set HasChangeHandler', () => {
    const returnsFalse = () => false
    const returnsTrue = () => true
    const handleChange = () => {}

    // 1. Android read-only <Switch value={true} /> -> inner AndroidSwitchNativeComponent
    // receives accessibilityState={undefined}, on={true}, and RN's internal onChange={handleChange}.
    const outerChecked = transformNucProps({
      className: 'sw',
      value: true,
    }) as Record<string, unknown>
    const { value: _v1, ...androidPropsChecked } = outerChecked
    const innerAndroidChecked = transformNucProps({
      ...androidPropsChecked,
      accessibilityState: undefined,
      enabled: true,
      on: true,
      thumbTintColor: undefined,
      trackColorForFalse: undefined,
      trackColorForTrue: undefined,
      trackTintColor: undefined,
      accessibilityRole: 'switch',
      onChange: handleChange,
      onResponderTerminationRequest: returnsFalse,
      onStartShouldSetResponder: returnsTrue,
    }) as Record<string, unknown>
    const innerAndroidCheckedFlags = (innerAndroidChecked[NUC_INLINE_FLAGS_PROP] as number) ?? 0
    expect(innerAndroidCheckedFlags & NucInlineFlag.Checked).not.toBe(0)
    expect(innerAndroidCheckedFlags & NucInlineFlag.HasChangeHandler).toBe(0)

    // 2. Android disabled + checked <Switch value={true} disabled={true} /> -> inner
    // accessibilityState={ { disabled: true } } lacks 'checked' and must keep Checked.
    const outerDisabledChecked = transformNucProps({
      className: 'sw',
      value: true,
      disabled: true,
    }) as Record<string, unknown>
    const { value: _v2, disabled: _d2, ...androidPropsDisabledChecked } = outerDisabledChecked
    const innerAndroidDisabledChecked = transformNucProps({
      ...androidPropsDisabledChecked,
      accessibilityState: { disabled: true },
      enabled: false,
      on: true,
      trackColorForTrue: undefined,
      onChange: handleChange,
      onResponderTerminationRequest: returnsFalse,
      onStartShouldSetResponder: returnsTrue,
    }) as Record<string, unknown>
    const disabledCheckedFlags =
      (innerAndroidDisabledChecked[NUC_INLINE_FLAGS_PROP] as number) ?? 0
    expect(disabledCheckedFlags & NucInlineFlag.Checked).not.toBe(0)
    expect(disabledCheckedFlags & NucInlineFlag.Disabled).not.toBe(0)
    expect(disabledCheckedFlags & NucInlineFlag.HasChangeHandler).toBe(0)

    // 3. Read-only <Switch value={false} /> -> inner host (both Android and iOS) must NOT
    // set HasChangeHandler from RN Switch.js's internal onChange={handleChange}.
    const outerReadOnlyOff = transformNucProps({
      className: 'sw',
      value: false,
    }) as Record<string, unknown>
    const { value: _v3, ...androidPropsOff } = outerReadOnlyOff
    const innerAndroidOff = transformNucProps({
      ...androidPropsOff,
      accessibilityState: undefined,
      enabled: true,
      on: false,
      trackColorForTrue: undefined,
      onChange: handleChange,
      onResponderTerminationRequest: returnsFalse,
      onStartShouldSetResponder: returnsTrue,
    }) as Record<string, unknown>
    expect(((innerAndroidOff[NUC_INLINE_FLAGS_PROP] as number) ?? 0) & NucInlineFlag.HasChangeHandler).toBe(0)
    expect(((innerAndroidOff[NUC_INLINE_FLAGS_PROP] as number) ?? 0) & NucInlineFlag.Checked).toBe(0)

    const innerIosOff = transformNucProps({
      ...androidPropsOff,
      disabled: undefined,
      onTintColor: undefined,
      thumbTintColor: undefined,
      tintColor: undefined,
      value: false,
      accessibilityRole: 'switch',
      onChange: handleChange,
      onResponderTerminationRequest: returnsFalse,
      onStartShouldSetResponder: returnsTrue,
    }) as Record<string, unknown>
    expect(((innerIosOff[NUC_INLINE_FLAGS_PROP] as number) ?? 0) & NucInlineFlag.HasChangeHandler).toBe(0)
    expect(((innerIosOff[NUC_INLINE_FLAGS_PROP] as number) ?? 0) & NucInlineFlag.Checked).toBe(0)

    // 4. Interactive <Switch value={false} onValueChange={fn} /> -> inner host preserves HasChangeHandler.
    const outerInteractive = transformNucProps({
      className: 'sw',
      value: false,
      onValueChange: () => {},
    }) as Record<string, unknown>
    const { value: _v4, onValueChange: _ov4, ...androidPropsInteractive } = outerInteractive
    const innerAndroidInteractive = transformNucProps({
      ...androidPropsInteractive,
      accessibilityState: undefined,
      enabled: true,
      on: false,
      trackColorForTrue: undefined,
      onChange: handleChange,
      onResponderTerminationRequest: returnsFalse,
      onStartShouldSetResponder: returnsTrue,
    }) as Record<string, unknown>
    expect(
      ((innerAndroidInteractive[NUC_INLINE_FLAGS_PROP] as number) ?? 0) &
        NucInlineFlag.HasChangeHandler,
    ).not.toBe(0)
  })

  test('tracks built-in and custom direct JSX inline props in __nucInlineKeys', () => {
    registerCssTarget('CustomMeter', {
      props: { tintColor: 'barColor' },
    })

    const img = transformNucProps({
      className: 'object-cover',
      resizeMode: 'contain',
      tintColor: '#ff0000',
    }) as Record<string, unknown>
    expect(img[NUC_INLINE_KEYS_PROP]).toBe('resizeMode,tintColor')

    const input = transformNucProps({
      className: 'inp',
      placeholderTextColor: '#888',
      style: { fontSize: 16 },
    }) as Record<string, unknown>
    expect(input[NUC_INLINE_KEYS_PROP]).toBe('fontSize,placeholderTextColor')

    const sw = transformNucProps({
      className: 'accent-pink-500',
      trackColor: { true: '#10b981', false: '#ccc' },
    }) as Record<string, unknown>
    expect(sw[NUC_INLINE_KEYS_PROP]).toBe('onTintColor,trackColorForTrue')

    const meter = transformNucProps({
      className: 'accent-blue-500',
      barColor: '#22c55e',
    }) as Record<string, unknown>
    expect(meter[NUC_INLINE_KEYS_PROP]).toBe('barColor')

    // RN iOS ActivityIndicator.js injects default color='#999999' on ActivityIndicatorView;
    // do not mark ExplicitColor unless the outer <ActivityIndicator color="..." /> set it.
    const aiDefault = transformNucProps({
      animating: true,
      color: '#999999',
      hidesWhenStopped: true,
      size: 'small',
    }) as Record<string, unknown>
    expect(((aiDefault[NUC_INLINE_FLAGS_PROP] as number) ?? 0) & NucInlineFlag.ExplicitColor).toBe(0)

    const aiExplicitOuter = transformNucProps({ color: '#999999' }) as Record<string, unknown>
    const aiExplicitInner = transformNucProps({
      ...aiExplicitOuter,
      animating: true,
      hidesWhenStopped: true,
      size: 'small',
    }) as Record<string, unknown>
    expect(
      (aiExplicitInner[NUC_INLINE_FLAGS_PROP] as number) & NucInlineFlag.ExplicitColor,
    ).not.toBe(0)
  })

  test('imageClassName, ListHeaderComponentClassName, and ListFooterComponentClassName inject carriers and preserve fast path', () => {
    // 1. imageClassName -> imageStyle
    const imgOut = transformNucProps({
      imageClassName: 'rounded-xl opacity-80',
      imageStyle: { tintColor: '#ff0000', '--img-tint': '#00ff00' },
    }) as Record<string, unknown>
    expect('imageClassName' in imgOut).toBe(false)
    expect(Array.isArray(imgOut.imageStyle)).toBe(true)
    const [imgCarrier, imgCleaned] = imgOut.imageStyle as [
      Record<string, unknown>,
      Record<string, unknown>,
    ]
    expect(Object.isFrozen(imgCarrier)).toBe(true)
    expect(imgCarrier[NUC_STYLE_CLASS_PROP]).toBe('rounded-xl opacity-80')
    expect(decodeFlatMap(imgCarrier[NUC_STYLE_VARS_PROP] as string)).toEqual({
      '--img-tint': '#00ff00',
    })
    expect(imgCarrier[NUC_STYLE_INLINE_KEYS_PROP]).toBe('tintColor')
    expect((imgCarrier[NUC_STYLE_INLINE_FLAGS_PROP] as number) & NucInlineFlag.HasInlineStyle).not.toBe(0)
    expect(imgCleaned).toEqual({ tintColor: '#ff0000' })

    const imgClassOnly = transformNucProps({ imageClassName: 'rounded-lg' }) as Record<string, unknown>
    expect('imageClassName' in imgClassOnly).toBe(false)
    expect(imgClassOnly.imageStyle).toEqual({ [NUC_STYLE_CLASS_PROP]: 'rounded-lg' })

    const plainImageStyle = { tintColor: '#111' }
    const imgCleared = transformNucProps({
      imageClassName: undefined,
      imageStyle: plainImageStyle,
    }) as Record<string, unknown>
    expect('imageClassName' in imgCleared).toBe(false)
    expect(imgCleared.imageStyle).toBe(plainImageStyle)

    const imgPlainOnly = { imageStyle: plainImageStyle }
    expect(transformNucProps(imgPlainOnly)).toBe(imgPlainOnly)

    // 2. ListHeaderComponentClassName -> ListHeaderComponentStyle
    const headerOut = transformNucProps({
      ListHeaderComponentClassName: 'px-4 py-2',
      ListHeaderComponentStyle: { marginBottom: 12, '--hdr': '8px' },
    }) as Record<string, unknown>
    expect('ListHeaderComponentClassName' in headerOut).toBe(false)
    const [hdrCarrier, hdrCleaned] = headerOut.ListHeaderComponentStyle as [
      Record<string, unknown>,
      Record<string, unknown>,
    ]
    expect(hdrCarrier[NUC_STYLE_CLASS_PROP]).toBe('px-4 py-2')
    expect(decodeFlatMap(hdrCarrier[NUC_STYLE_VARS_PROP] as string)).toEqual({ '--hdr': '8px' })
    expect(hdrCarrier[NUC_STYLE_INLINE_KEYS_PROP]).toBe('marginBottom')
    expect(hdrCleaned).toEqual({ marginBottom: 12 })

    const plainHeaderStyle = { marginBottom: 4 }
    const headerPlainOnly = { ListHeaderComponentStyle: plainHeaderStyle }
    expect(transformNucProps(headerPlainOnly)).toBe(headerPlainOnly)

    // 3. ListFooterComponentClassName -> ListFooterComponentStyle
    const footerOut = transformNucProps({
      ListFooterComponentClassName: 'pt-6 pb-8',
      ListFooterComponentStyle: { marginTop: 16 },
    }) as Record<string, unknown>
    expect('ListFooterComponentClassName' in footerOut).toBe(false)
    const [ftrCarrier, ftrCleaned] = footerOut.ListFooterComponentStyle as [
      Record<string, unknown>,
      Record<string, unknown>,
    ]
    expect(ftrCarrier[NUC_STYLE_CLASS_PROP]).toBe('pt-6 pb-8')
    expect(ftrCarrier[NUC_STYLE_INLINE_KEYS_PROP]).toBe('marginTop')
    expect(ftrCleaned).toEqual({ marginTop: 16 })

    const plainFooterStyle = { marginTop: 4 }
    const footerPlainOnly = { ListFooterComponentStyle: plainFooterStyle }
    expect(transformNucProps(footerPlainOnly)).toBe(footerPlainOnly)

    // 4. KeyboardAvoidingView contentContainerClassName regression
    const kavOut = transformNucProps({
      behavior: 'position',
      className: 'flex-1',
      contentContainerClassName: 'p-4 gap-2',
      contentContainerStyle: { paddingBottom: 10 },
    }) as Record<string, unknown>
    expect(kavOut.className).toBe('flex-1')
    expect('contentContainerClassName' in kavOut).toBe(false)
    const [kavCarrier, kavCleaned] = kavOut.contentContainerStyle as [
      Record<string, unknown>,
      Record<string, unknown>,
    ]
    expect(kavCarrier[NUC_STYLE_CLASS_PROP]).toBe('p-4 gap-2')
    expect(kavCarrier[NUC_STYLE_INLINE_KEYS_PROP]).toBe('paddingBottom')
    expect(kavCleaned).toEqual({ paddingBottom: 10 })
  })

  test('TypeScript type augmentations accept RN component props and composite *ClassName props', () => {
    const scrollProps: ScrollViewProps = {
      className: 'flex-1',
      contentContainerClassName: 'p-4',
      contentContainerStyle: { '--gap': '12px' },
    }
    const flatProps: FlatListProps<string> = {
      data: ['a', 'b'],
      className: 'flex-1',
      contentContainerClassName: 'p-4',
      columnWrapperClassName: 'gap-2',
      ListHeaderComponentClassName: 'mb-2',
      ListFooterComponentClassName: 'mt-2',
      numColumns: 2,
    }
    const sectionProps: SectionListProps<string, { title: string }> = {
      sections: [],
      contentContainerClassName: 'p-2',
      ListHeaderComponentClassName: 'mb-3',
      ListFooterComponentClassName: 'mt-3',
    }
    const virtualizedProps: VirtualizedListProps<string> = {
      className: 'flex-1',
      contentContainerClassName: 'p-2',
      ListHeaderComponentClassName: 'mb-1',
      ListFooterComponentClassName: 'mt-1',
    }
    const imageBgProps: ImageBackgroundProps = {
      className: 'w-full h-40',
      imageClassName: 'rounded-xl',
    }
    const safeAreaProps: SafeAreaViewProps = {
      className: 'flex-1 bg-background',
    }
    const kavProps: KeyboardAvoidingViewProps = {
      className: 'flex-1',
      contentContainerClassName: 'p-4',
      behavior: 'position',
    }
    const thProps: TouchableHighlightProps = { className: 'rounded-md' }
    const twfProps: TouchableWithoutFeedbackProps = { className: 'p-2' }
    const tnfProps: TouchableNativeFeedbackProps = { className: 'p-2' }
    const refreshProps: RefreshControlProps = { refreshing: false, className: 'text-accent' }
    const switchProps: SwitchProps = {
      className: 'accent-pink-500',
      value: true,
    }
    const aiProps: ActivityIndicatorProps = {
      className: 'text-blue-500',
    }
    expect(scrollProps.contentContainerClassName).toBe('p-4')
    expect(flatProps.columnWrapperClassName).toBe('gap-2')
    expect(flatProps.ListHeaderComponentClassName).toBe('mb-2')
    expect(flatProps.ListFooterComponentClassName).toBe('mt-2')
    expect(sectionProps.contentContainerClassName).toBe('p-2')
    expect(sectionProps.ListHeaderComponentClassName).toBe('mb-3')
    expect(virtualizedProps.ListFooterComponentClassName).toBe('mt-1')
    expect(imageBgProps.imageClassName).toBe('rounded-xl')
    expect(safeAreaProps.className).toBe('flex-1 bg-background')
    expect(kavProps.contentContainerClassName).toBe('p-4')
    expect(thProps.className).toBe('rounded-md')
    expect(twfProps.className).toBe('p-2')
    expect(tnfProps.className).toBe('p-2')
    expect(refreshProps.className).toBe('text-accent')
    expect(switchProps.className).toBe('accent-pink-500')
    expect(aiProps.className).toBe('text-blue-500')
  })
})

describe("react-native-svg's root view", () => {
  // What `<Svg width={100} height={100} opacity={0.5} style={author}>` hands its native view: the library's own style
  // array (a default, the author's style, the attributes) and the attribute sizes as `bbWidth` / `bbHeight`.
  const svgRootProps = (author: Record<string, unknown> | undefined, forwarded: Record<string, unknown> = {}) => ({
    ...forwarded,
    bbWidth: 100,
    bbHeight: 100,
    className: 'h-6 w-6',
    style: [{ backgroundColor: 'transparent', borderWidth: 0 }, ...(author ? [author] : []), { opacity: 0.5, width: 100, height: 100, flex: 0 }],
  })

  test('its width, height and opacity attributes are not inline style: CSS overrides them', () => {
    const out = transformNucProps(svgRootProps(undefined)) as Record<string, unknown>
    expect(out[NUC_INLINE_KEYS_PROP]).toBeUndefined()
    expect(((out[NUC_INLINE_FLAGS_PROP] as number | undefined) ?? 0) & NucInlineFlag.HasInlineStyle).toBe(0)
  })

  test("the author's style on <Svg> stays inline", () => {
    const element = transformNucProps({ width: 100, height: 100, className: 'h-6 w-6', style: { marginTop: 4 } }) as Record<string, unknown>
    expect(element[NUC_INLINE_KEYS_PROP]).toBe('marginTop')
    const { style: authorStyle, width: _w, height: _h, ...forwarded } = element
    const out = transformNucProps(svgRootProps(authorStyle as Record<string, unknown>, forwarded)) as Record<string, unknown>
    expect(out[NUC_INLINE_KEYS_PROP]).toBe('marginTop')
    expect((out[NUC_INLINE_FLAGS_PROP] as number) & NucInlineFlag.HasInlineStyle).toBe(NucInlineFlag.HasInlineStyle)
  })

  test('a view without the attribute sizes keeps its whole style inline', () => {
    // a view without the attribute sizes keeps its whole style inline
    const { bbWidth: _w, bbHeight: _h, ...plain } = svgRootProps(undefined)
    const out = transformNucProps(plain) as Record<string, unknown>
    expect(out[NUC_INLINE_KEYS_PROP]).toBe('backgroundColor,borderWidth,flex,height,opacity,width')
  })
})

describe('transformNucProps fast path and HasChangeHandler edge cases', () => {
  test('returns exact props reference in a single key pass for className-only elements without touching composite keys', () => {
    let ownKeysCalls = 0
    let hasCalls = 0
    let getCalls = 0
    const target = { className: 'flex bg-primary', children: 'hello', testID: 'card-1' }
    const proxy = new Proxy(target, {
      ownKeys(t) {
        ownKeysCalls += 1
        return Reflect.ownKeys(t)
      },
      has(t, prop) {
        hasCalls += 1
        return Reflect.has(t, prop)
      },
      get(t, prop, receiver) {
        getCalls += 1
        return Reflect.get(t, prop, receiver)
      },
    })

    const out = transformNucProps(proxy)
    expect(out).toBe(proxy)
    expect(ownKeysCalls).toBe(1)
    expect(hasCalls).toBe(0)
    expect(getCalls).toBe(0)
  })

  test('sets and clears HasChangeHandler for onValueChange/onChange even without className or boolean value', () => {
    const onValueChangeOnly = transformNucProps({
      onValueChange: () => {},
    }) as Record<string, unknown>
    expect(
      (onValueChangeOnly[NUC_INLINE_FLAGS_PROP] as number) & NucInlineFlag.HasChangeHandler,
    ).toBe(NucInlineFlag.HasChangeHandler)

    const onChangeOnly = transformNucProps({
      onChange: () => {},
    }) as Record<string, unknown>
    expect(
      (onChangeOnly[NUC_INLINE_FLAGS_PROP] as number) & NucInlineFlag.HasChangeHandler,
    ).toBe(NucInlineFlag.HasChangeHandler)

    // Clearing a forwarded HasChangeHandler with `onChange: undefined` removes the flag cleanly.
    const cleared = transformNucProps({
      ...onChangeOnly,
      onChange: undefined,
    }) as Record<string, unknown>
    expect(cleared[NUC_INLINE_FLAGS_PROP]).toBeUndefined()
    expect(NUC_INLINE_FLAGS_PROP in cleared).toBe(false)

    // Non-function onChange on an unflagged element stays allocation-free.
    const nonFn = { onChange: undefined }
    expect(transformNucProps(nonFn)).toBe(nonFn)
  })

  test('preserves charCode-gated data-*, aria-*, dir, role, disabled, inert, and custom registered targets', () => {
    registerCssTarget('CustomGauge', { props: { tintColor: 'gaugeColor' } })

    const out = transformNucProps({
      className: 'box',
      'data-mode': 'compact',
      'aria-expanded': true,
      dir: 'rtl',
      role: 'region',
      disabled: true,
      inert: true,
      gaugeColor: '#00ff00',
    }) as Record<string, unknown>

    expect(decodeFlatMap(out[NUC_ATTRS_PROP] as string)).toEqual({
      'data-mode': 'compact',
      'aria-expanded': 'true',
      dir: 'rtl',
      role: 'region',
      disabled: '',
      inert: '',
    })
    expect(out[NUC_INLINE_KEYS_PROP]).toBe('gaugeColor')
    const flags = out[NUC_INLINE_FLAGS_PROP] as number
    expect(flags & NucInlineFlag.Disabled).not.toBe(0)
    expect(flags & NucInlineFlag.HasDisabledProp).not.toBe(0)
    expect(flags & NucInlineFlag.Inert).not.toBe(0)
  })
})
