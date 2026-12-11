// Shared prop normalization for `jsx-runtime`, `jsx-dev-runtime`, and `withCss()`.
//
// Extracts `className`, `data-*`, `aria-*`, `dir`, `role`, `disabled`, `inert`, inline `--*`
// custom properties from `style` (flat or nested arrays), and inline style override signals
// (`NucInlineFlag` + `inlineStyleKeys`) with a zero-allocation fast path for plain components.
import type { NucMotionEventProps } from './motionEvents.ts'
import {
  decodeFlatMap,
  encodeFlatMap,
  getNucssPackageName,
  NucInlineFlag,
  type NucInlineFlagBits,
} from './nativeRuntime.ts'
import { hasRegisteredTargetInlineProps, isRegisteredTargetInlineProp } from './targets.ts'

/** Value accepted for an inline CSS custom property in `style={{ '--p': ... }}`. */
export type CSSVarValue = string | number | null | undefined

/** Inline CSS custom properties accepted alongside a component's `style` prop. */
export type CSSVars = {
  [name: `--${string}`]: CSSVarValue
}

/** `data-*` attributes accepted on styled components. */
export type NucDataAttributes = {
  [name: `data-${string}`]: string | number | boolean | null | undefined
}

/** Additional CSS props accepted on components through `jsxImportSource` or `withCss()`. */
export interface NucExtraProps extends NucDataAttributes, NucMotionEventProps {
  className?: string
  dir?: 'ltr' | 'rtl' | 'auto'
  inert?: boolean
}

export const NUC_ATTRS_PROP = '__nucAttrs'
export const NUC_VARS_PROP = '__nucVars'
export const NUC_INLINE_FLAGS_PROP = '__nucInlineFlags'
export const NUC_INLINE_KEYS_PROP = '__nucInlineKeys'

export const NUC_STYLE_CLASS_PROP = '__nucStyleClassName'
export const NUC_STYLE_VARS_PROP = '__nucStyleVars'
export const NUC_STYLE_INLINE_FLAGS_PROP = '__nucStyleInlineFlags'
export const NUC_STYLE_INLINE_KEYS_PROP = '__nucStyleInlineKeys'

const CARRIER_CACHE_LIMIT = 512
const styleCarrierCache = new Map<string, Readonly<Record<string, unknown>>>()

function getMemoizedStyleCarrier(
  className: string | undefined,
  varsEncoded: string | undefined,
  inlineFlags: number,
  inlineKeys: string | undefined,
): Readonly<Record<string, unknown>> {
  const cacheKey = `${className ?? ''}\0${varsEncoded ?? ''}\0${inlineFlags}\0${inlineKeys ?? ''}`
  const cached = styleCarrierCache.get(cacheKey)
  if (cached !== undefined) return cached

  const carrier: Record<string, unknown> = {}
  if (className !== undefined && className.length > 0) {
    carrier[NUC_STYLE_CLASS_PROP] = className
  }
  if (varsEncoded !== undefined && varsEncoded.length > 0) {
    carrier[NUC_STYLE_VARS_PROP] = varsEncoded
  }
  if (inlineFlags !== 0) {
    carrier[NUC_STYLE_INLINE_FLAGS_PROP] = inlineFlags
  }
  if (inlineKeys !== undefined && inlineKeys.length > 0) {
    carrier[NUC_STYLE_INLINE_KEYS_PROP] = inlineKeys
  }
  const frozen = Object.freeze(carrier)
  if (styleCarrierCache.size >= CARRIER_CACHE_LIMIT) {
    styleCarrierCache.clear()
  }
  styleCarrierCache.set(cacheKey, frozen)
  return frozen
}

function buildCompositeStyle(
  classNameVal: unknown,
  styleVal: unknown,
): { style: unknown; changed: boolean } {
  const trimmedClass = typeof classNameVal === 'string' ? classNameVal.trim() : ''
  const styleResult = styleVal !== undefined ? scanStyle(styleVal) : undefined
  const varsEncoded =
    styleResult?.vars !== undefined ? encodeFlatMap(styleResult.vars) : undefined
  const hasVars = varsEncoded !== undefined && varsEncoded.length > 0

  if (trimmedClass.length === 0 && !hasVars) {
    if (styleResult?.styleChanged === true) {
      return { style: styleResult.style, changed: true }
    }
    return { style: styleVal, changed: false }
  }

  const inlineKeys =
    styleResult?.inlineKeys !== undefined && styleResult.inlineKeys.size > 0
      ? [...styleResult.inlineKeys].sort().join(',')
      : undefined
  let inlineFlags = 0
  if (inlineKeys !== undefined) inlineFlags |= NucInlineFlag.HasInlineStyle
  if (styleResult?.hasExplicitColor === true) inlineFlags |= NucInlineFlag.ExplicitColor

  const carrier = getMemoizedStyleCarrier(
    trimmedClass.length > 0 ? trimmedClass : undefined,
    hasVars ? varsEncoded : undefined,
    inlineFlags,
    inlineKeys,
  )
  const cleanedStyle = styleResult !== undefined ? styleResult.style : styleVal
  const nextStyle = cleanedStyle !== undefined ? [carrier, cleanedStyle] : carrier
  return { style: nextStyle, changed: true }
}

/**
 * WeakMap associating a cleaned style object/array with extracted `--*` vars so that composite
 * components forwarding only `style` (dropping `...rest`) still pass inline vars down to the
 * inner host element. Entries are reclaimed automatically by GC.
 */
const forwardedStyleVars = new WeakMap<object, Record<string, string>>()

const warnedOnce = new Set<string>()

function warnOnce(message: string): void {
  if ((globalThis as { __DEV__?: boolean }).__DEV__ !== true) return
  if (warnedOnce.has(message)) return
  warnedOnce.add(message)
  console.warn(message)
}

/** Whether a property name is a CSS custom property (`--*`). */
export function isCustomProp(name: string): boolean {
  return name.length >= 2 && name.charCodeAt(0) === 45 && name.charCodeAt(1) === 45
}

function serializeVar(name: string, value: unknown): string | undefined {
  if (value === undefined || value === null || value === '') return undefined
  if (typeof value === 'number') {
    if (!Number.isFinite(value)) {
      warnOnce(`[${getNucssPackageName()}] ignoring non-finite value (${String(value)}) for custom property "${name}".`)
      return undefined
    }
    return String(value)
  }
  if (typeof value === 'string') return value
  warnOnce(`[${getNucssPackageName()}] ignoring unsupported value for custom property "${name}" (expected string or number).`)
  return undefined
}

interface StyleScanResult {
  /** Cleaned style (identical reference to input when no `--*` keys were present). */
  style: unknown
  /** Whether the style reference changed (due to stripping `--*` keys). */
  styleChanged: boolean
  /** Extracted and forwarded `--*` custom properties, or `undefined` if none. */
  vars: Record<string, string> | undefined
  /** `--*` custom properties explicitly cleared (`null` / `""` / `undefined`) in `style`. */
  clearedVars: Set<string> | undefined
  /** Explicit non-`--*` RN style keys with defined values. */
  inlineKeys: Set<string> | undefined
  /** Whether an explicit non-`currentColor` `color` key was present in `style`. */
  hasExplicitColor: boolean
}

function isStyleCarrierProp(key: string): boolean {
  return (
    key === NUC_STYLE_CLASS_PROP ||
    key === NUC_STYLE_VARS_PROP ||
    key === NUC_STYLE_INLINE_FLAGS_PROP ||
    key === NUC_STYLE_INLINE_KEYS_PROP
  )
}

function inspectStyle(
  input: unknown,
  varsOut: Record<string, string> | undefined,
  keysOut: Set<string> | undefined,
  state: {
    hasVars: boolean
    hasExplicitColor: boolean
    vars: Record<string, string> | undefined
    clearedVars: Set<string> | undefined
    keys: Set<string> | undefined
  },
): { cleaned: unknown; changed: boolean } {
  if (input == null || typeof input !== 'object') {
    return { cleaned: input, changed: false }
  }

  // Recover vars attached by a parent composite component to this style object/array.
  const inherited = forwardedStyleVars.get(input)
  if (inherited !== undefined) {
    state.hasVars = true
    const target = (state.vars ??= varsOut ?? {})
    for (const k in inherited) {
      target[k] = inherited[k]!
      state.clearedVars?.delete(k)
    }
  }

  if (Array.isArray(input)) {
    let anyChanged = false
    let cleanedArr: unknown[] | undefined
    for (let i = 0; i < input.length; i++) {
      const item = input[i]
      const res = inspectStyle(item, state.vars, state.keys, state)
      if (res.changed) {
        if (!anyChanged) {
          anyChanged = true
          cleanedArr = input.slice(0, i)
        }
        if (res.cleaned !== undefined) {
          cleanedArr!.push(res.cleaned)
        }
      } else if (anyChanged) {
        cleanedArr!.push(item)
      }
    }
    if (!anyChanged) return { cleaned: input, changed: false }
    if (cleanedArr!.length === 0) return { cleaned: undefined, changed: true }
    return { cleaned: cleanedArr, changed: true }
  }

  const obj = input as Record<string, unknown>
  let objHasVar = false
  let objHasPlain = false
  let objHasCarrier = false

  for (const key in obj) {
    if (isCustomProp(key)) {
      objHasVar = true
      state.hasVars = true
      const raw = obj[key]
      const serialized = serializeVar(key, raw)
      if (serialized !== undefined) {
        const target = (state.vars ??= varsOut ?? {})
        target[key] = serialized
        state.clearedVars?.delete(key)
      } else if (raw === null || raw === '' || raw === undefined) {
        if (state.vars !== undefined) {
          delete state.vars[key]
        }
        ;(state.clearedVars ??= new Set<string>()).add(key)
      }
    } else if (isStyleCarrierProp(key)) {
      // Internal style carrier keys are forwarded to Fabric `validAttributes.style` and consumed
      // by `dispatchNodeMeta`, so they must not pollute `inlineKeys` or `HasInlineStyle`.
      objHasCarrier = true
    } else {
      const val = obj[key]
      if (val !== undefined) {
        objHasPlain = true
        const targetKeys = (state.keys ??= keysOut ?? new Set<string>())
        targetKeys.add(key)
        if (key === 'color') {
          state.hasExplicitColor = isExplicitColorProp(val)
        }
      }
    }
  }

  if (!objHasVar) {
    return { cleaned: input, changed: false }
  }
  if (!objHasPlain && !objHasCarrier) {
    return { cleaned: undefined, changed: true }
  }
  const cleanObj: Record<string, unknown> = {}
  for (const key in obj) {
    if (!isCustomProp(key)) {
      cleanObj[key] = obj[key]
    }
  }
  return { cleaned: cleanObj, changed: true }
}

function scanStyle(style: unknown): StyleScanResult {
  const state = {
    hasVars: false,
    hasExplicitColor: false,
    vars: undefined as Record<string, string> | undefined,
    clearedVars: undefined as Set<string> | undefined,
    keys: undefined as Set<string> | undefined,
  }
  const { cleaned, changed } = inspectStyle(style, undefined, undefined, state)
  if (state.vars !== undefined && cleaned != null && typeof cleaned === 'object') {
    forwardedStyleVars.set(cleaned, state.vars)
  }
  return {
    style: cleaned,
    styleChanged: changed,
    vars: state.vars,
    clearedVars: state.clearedVars,
    inlineKeys: state.keys,
    hasExplicitColor: state.hasExplicitColor,
  }
}

function isExplicitColorProp(value: unknown): boolean {
  if (value === undefined || value === null || value === false) return false
  if (typeof value === 'string') {
    const trimmed = value.trim()
    return trimmed.length > 0 && trimmed.toLowerCase() !== 'currentcolor'
  }
  return true
}

function isBuiltinDirectInlineProp(key: string): boolean {
  return (
    key === 'tintColor' ||
    key === 'placeholderTextColor' ||
    key === 'resizeMode' ||
    key === 'onTintColor' ||
    key === 'trackColorForTrue' ||
    key === 'thumbColor' ||
    key === 'trackColor'
  )
}

function isRelevantPropKey(key: string, value: unknown): boolean {
  if (
    key === 'className' ||
    key === 'style' ||
    key === 'contentContainerClassName' ||
    key === 'contentContainerStyle' ||
    key === 'columnWrapperClassName' ||
    key === 'columnWrapperStyle' ||
    key === 'imageClassName' ||
    key === 'imageStyle' ||
    key === 'ListHeaderComponentClassName' ||
    key === 'ListHeaderComponentStyle' ||
    key === 'ListFooterComponentClassName' ||
    key === 'ListFooterComponentStyle' ||
    key === 'color' ||
    key === 'dir' ||
    key === 'role' ||
    key === 'disabled' ||
    key === 'inert' ||
    key === 'accessibilityState' ||
    key === NUC_ATTRS_PROP ||
    key === NUC_VARS_PROP ||
    key === NUC_INLINE_FLAGS_PROP ||
    key === NUC_INLINE_KEYS_PROP ||
    isBuiltinDirectInlineProp(key)
  ) {
    return true
  }
  if (key === 'value' && typeof value === 'boolean') {
    return true
  }
  if (key.startsWith('data-') || key.startsWith('aria-')) {
    return true
  }
  return hasRegisteredTargetInlineProps() && isRegisteredTargetInlineProp(key)
}

/**
 * Normalizes React element props for `@nucss/rn-lite`.
 *
 * - Zero-allocation fast path: returns the exact `props` reference when no CSS-relevant props exist.
 * - Strips `--*` keys from `style` (flat or nested arrays) and encodes them into `__nucVars`.
 * - Encodes `data-*`, `aria-*`, `dir`, `role`, `disabled`, `inert` into `__nucAttrs` while keeping
 *   the original props intact for React Native accessibility and interactive components.
 * - Captures `NucInlineFlag` and explicit `inlineStyleKeys` so native Fabric preserves inline style
 *   priority over stylesheet rules.
 */
export function transformNucProps<P>(props: P): P {
  if (props == null || typeof props !== 'object') {
    return props
  }
  const raw = props as Record<string, unknown>

  let hasRelevant = false
  for (const key in raw) {
    if (isRelevantPropKey(key, raw[key])) {
      hasRelevant = true
      break
    }
  }
  if (!hasRelevant) {
    return props
  }

  let attrs: Record<string, string> | undefined
  const incomingAttrs = raw[NUC_ATTRS_PROP]
  if (typeof incomingAttrs === 'string' && incomingAttrs.length > 0) {
    attrs = decodeFlatMap(incomingAttrs)
  }

  const incomingFlags =
    typeof raw[NUC_INLINE_FLAGS_PROP] === 'number'
      ? (raw[NUC_INLINE_FLAGS_PROP] as number)
      : undefined
  let flags: NucInlineFlagBits = incomingFlags ?? NucInlineFlag.None

  let sawDisabledSource = false
  let isDisabledValue = false
  let sawDisabledKey = false

  let sawCheckedSource = false
  let isCheckedValue = false
  let sawCheckedKey = false

  const checkRegisteredDirect = hasRegisteredTargetInlineProps()
  let directInlineAdded: Set<string> | undefined
  let directInlineRemoved: Set<string> | undefined

  // React Native's `Switch.js` always attaches an internal `onChange={handleChange}` wrapper
  // along with responder callbacks and native platform switch props; avoid mistaking that
  // internal wrapper for a user-provided change handler.
  const isRnInternalSwitchHost =
    'onResponderTerminationRequest' in raw &&
    'onStartShouldSetResponder' in raw &&
    (('on' in raw && 'trackColorForTrue' in raw) ||
      ('onTintColor' in raw && 'thumbTintColor' in raw))

  for (const key in raw) {
    const val = raw[key]
    if (key.startsWith('data-') || key.startsWith('aria-')) {
      if (val !== undefined && val !== null) {
        ;(attrs ??= {})[key] = typeof val === 'string' ? val : String(val)
      } else if (attrs !== undefined && key in attrs) {
        delete attrs[key]
      }
      if (key === 'aria-disabled') {
        sawDisabledKey = true
        if (val !== undefined && val !== null) {
          sawDisabledSource = true
          if (val === true || val === 'true') isDisabledValue = true
        }
      } else if (key === 'aria-checked') {
        sawCheckedKey = true
        if (val !== undefined && val !== null) {
          sawCheckedSource = true
          if (val === true || val === 'true') isCheckedValue = true
        }
      } else if (key === 'aria-invalid') {
        if (val === true || val === 'true' || val === 'grammar' || val === 'spelling') {
          flags |= NucInlineFlag.Invalid
        } else {
          flags &= ~NucInlineFlag.Invalid
        }
      }
    } else if (key === 'dir' || key === 'role') {
      if (typeof val === 'string' && val.length > 0) {
        ;(attrs ??= {})[key] = val
      } else if (attrs !== undefined && key in attrs) {
        delete attrs[key]
      }
    } else if (key === 'disabled') {
      sawDisabledKey = true
      if (val !== undefined && val !== null) {
        sawDisabledSource = true
        if (val === true) isDisabledValue = true
      }
    } else if (key === 'accessibilityState') {
      if (val != null && typeof val === 'object') {
        const acc = val as Record<string, unknown>
        if ('disabled' in acc) {
          sawDisabledKey = true
          if (acc.disabled !== undefined && acc.disabled !== null) {
            sawDisabledSource = true
            if (acc.disabled === true) isDisabledValue = true
          }
        }
        if ('checked' in acc) {
          sawCheckedKey = true
          if (acc.checked !== undefined && acc.checked !== null) {
            sawCheckedSource = true
            if (acc.checked === true) isCheckedValue = true
          }
        }
      }
    } else if (key === 'value') {
      if (typeof val === 'boolean') {
        sawCheckedKey = true
        sawCheckedSource = true
        if (val === true) isCheckedValue = true
      }
    } else if (key === 'on') {
      if (typeof val === 'boolean' && isRnInternalSwitchHost && incomingFlags === undefined) {
        sawCheckedKey = true
        sawCheckedSource = true
        if (val === true) isCheckedValue = true
      }
    } else if (key === 'inert') {
      if (val === true) {
        flags |= NucInlineFlag.Inert
        ;(attrs ??= {}).inert = ''
      } else {
        flags &= ~NucInlineFlag.Inert
        if (attrs !== undefined && 'inert' in attrs) {
          delete attrs.inert
        }
      }
    } else if (key === 'trackColor') {
      if (val != null && typeof val === 'object') {
        const tc = val as Record<string, unknown>
        if (tc.true !== undefined && tc.true !== null) {
          ;(directInlineAdded ??= new Set<string>()).add('onTintColor')
          directInlineAdded.add('trackColorForTrue')
        } else {
          ;(directInlineRemoved ??= new Set<string>()).add('onTintColor')
          directInlineRemoved.add('trackColorForTrue')
        }
      } else {
        ;(directInlineRemoved ??= new Set<string>()).add('onTintColor')
        directInlineRemoved.add('trackColorForTrue')
      }
    } else if (isBuiltinDirectInlineProp(key) || (checkRegisteredDirect && isRegisteredTargetInlineProp(key))) {
      if (val !== undefined && val !== null) {
        ;(directInlineAdded ??= new Set<string>()).add(key)
      } else {
        ;(directInlineRemoved ??= new Set<string>()).add(key)
      }
    }
  }

  if (sawDisabledSource) {
    flags |= NucInlineFlag.HasDisabledProp
    if (isDisabledValue) {
      flags |= NucInlineFlag.Disabled
      ;(attrs ??= {}).disabled = ''
    } else {
      flags &= ~NucInlineFlag.Disabled
      if (attrs !== undefined && 'disabled' in attrs) {
        delete attrs.disabled
      }
    }
  } else if (sawDisabledKey) {
    flags &= ~(NucInlineFlag.HasDisabledProp | NucInlineFlag.Disabled)
    if (attrs !== undefined && 'disabled' in attrs) {
      delete attrs.disabled
    }
  }

  if (sawCheckedSource) {
    if (isCheckedValue) {
      flags |= NucInlineFlag.Checked
    } else {
      flags &= ~NucInlineFlag.Checked
    }
  } else if (sawCheckedKey) {
    flags &= ~NucInlineFlag.Checked
  }

  if (!isRnInternalSwitchHost) {
    if (typeof raw.onValueChange === 'function' || typeof raw.onChange === 'function') {
      flags |= NucInlineFlag.HasChangeHandler
    } else if ('onValueChange' in raw || 'onChange' in raw) {
      flags &= ~NucInlineFlag.HasChangeHandler
    }
  }

  const hasColorProp = 'color' in raw
  const styleResult = raw.style !== undefined ? scanStyle(raw.style) : undefined
  // react-native-svg's root view (`bbWidth` / `bbHeight` are its `width` / `height` attributes): its `style` is the
  // library's own array, the author's `style` plus a default border and background and the `width`, `height` and
  // `opacity` attributes. Those attributes are presentational hints, which CSS overrides as on an `<svg>` in a
  // browser, so only the author's style is inline: the keys the `<Svg>` element forwarded.
  const isSvgRoot = 'bbWidth' in raw || 'bbHeight' in raw
  const hasStyleProp = 'style' in raw && !isSvgRoot

  if (hasColorProp || hasStyleProp) {
    // React Native's iOS ActivityIndicator.js injects a default `color = '#999999'` on
    // `ActivityIndicatorView` even when the user omitted `color`; preserve CSS `color`
    // inheritance unless the outer `<ActivityIndicator color="..." />` already set `ExplicitColor`.
    const isRnDefaultActivityIndicatorGray =
      raw.color === '#999999' &&
      'animating' in raw &&
      'hidesWhenStopped' in raw &&
      ((incomingFlags ?? 0) & NucInlineFlag.ExplicitColor) === 0
    if (
      (!isRnDefaultActivityIndicatorGray && isExplicitColorProp(raw.color)) ||
      styleResult?.hasExplicitColor === true
    ) {
      flags |= NucInlineFlag.ExplicitColor
    } else {
      flags &= ~NucInlineFlag.ExplicitColor
    }
  }
  if (hasStyleProp) {
    if (styleResult?.inlineKeys !== undefined && styleResult.inlineKeys.size > 0) {
      flags |= NucInlineFlag.HasInlineStyle
    } else {
      flags &= ~NucInlineFlag.HasInlineStyle
    }
  }

  // Merge incoming `__nucVars` (if forwarded) with vars extracted from `style`.
  let mergedVars: Record<string, string> | undefined
  const incomingVars = raw[NUC_VARS_PROP]
  if (typeof incomingVars === 'string' && incomingVars.length > 0) {
    mergedVars = decodeFlatMap(incomingVars)
  }
  if (styleResult?.clearedVars !== undefined && mergedVars !== undefined) {
    for (const k of styleResult.clearedVars) {
      delete mergedVars[k]
    }
  }
  if (styleResult?.vars !== undefined) {
    if (mergedVars === undefined) {
      mergedVars = styleResult.vars
    } else {
      for (const k in styleResult.vars) {
        mergedVars[k] = styleResult.vars[k]!
      }
    }
  }

  // Compute `__nucInlineKeys`: an explicit `style` prop replaces any forwarded `style`,
  // while omitting `style` preserves forwarded `__nucInlineKeys`; direct target props are merged.
  let inlineKeysSet: Set<string> | undefined
  const incomingKeys = raw[NUC_INLINE_KEYS_PROP]
  if (hasStyleProp) {
    if (styleResult?.inlineKeys !== undefined && styleResult.inlineKeys.size > 0) {
      inlineKeysSet = new Set(styleResult.inlineKeys)
    }
  } else if (typeof incomingKeys === 'string' && incomingKeys.length > 0) {
    inlineKeysSet = new Set(incomingKeys.split(',').filter(Boolean))
  }
  if (directInlineRemoved !== undefined && inlineKeysSet !== undefined) {
    for (const k of directInlineRemoved) {
      inlineKeysSet.delete(k)
    }
  }
  if (directInlineAdded !== undefined) {
    const target = (inlineKeysSet ??= new Set<string>())
    for (const k of directInlineAdded) {
      target.add(k)
    }
  }
  const inlineKeysStr =
    inlineKeysSet !== undefined && inlineKeysSet.size > 0
      ? [...inlineKeysSet].sort().join(',')
      : undefined

  // Composite style props: `contentContainerClassName`, `columnWrapperClassName`,
  // `imageClassName`, `ListHeaderComponentClassName`, and `ListFooterComponentClassName`.
  const hasContentContainerClass = 'contentContainerClassName' in raw
  const hasContentContainerStyle = 'contentContainerStyle' in raw
  let contentContainerRes: { style: unknown; changed: boolean } | undefined
  if (hasContentContainerClass || hasContentContainerStyle) {
    contentContainerRes = buildCompositeStyle(
      raw.contentContainerClassName,
      raw.contentContainerStyle,
    )
  }

  const hasColumnWrapperClass = 'columnWrapperClassName' in raw
  const hasColumnWrapperStyle = 'columnWrapperStyle' in raw
  let columnWrapperRes: { style: unknown; changed: boolean } | undefined
  if (hasColumnWrapperClass || hasColumnWrapperStyle) {
    const colClass = raw.columnWrapperClassName
    const numCols = raw.numColumns
    if (
      typeof colClass === 'string' &&
      colClass.trim().length > 0 &&
      typeof numCols === 'number' &&
      numCols <= 1
    ) {
      warnOnce(
        `[${getNucssPackageName()}] columnWrapperClassName requires numColumns > 1 on FlatList and was ignored.`,
      )
      if (hasColumnWrapperStyle) {
        columnWrapperRes = buildCompositeStyle(undefined, raw.columnWrapperStyle)
      }
    } else {
      columnWrapperRes = buildCompositeStyle(colClass, raw.columnWrapperStyle)
    }
  }

  const hasImageClass = 'imageClassName' in raw
  const hasImageStyle = 'imageStyle' in raw
  let imageRes: { style: unknown; changed: boolean } | undefined
  if (hasImageClass || hasImageStyle) {
    imageRes = buildCompositeStyle(raw.imageClassName, raw.imageStyle)
  }

  const hasListHeaderClass = 'ListHeaderComponentClassName' in raw
  const hasListHeaderStyle = 'ListHeaderComponentStyle' in raw
  let listHeaderRes: { style: unknown; changed: boolean } | undefined
  if (hasListHeaderClass || hasListHeaderStyle) {
    listHeaderRes = buildCompositeStyle(
      raw.ListHeaderComponentClassName,
      raw.ListHeaderComponentStyle,
    )
  }

  const hasListFooterClass = 'ListFooterComponentClassName' in raw
  const hasListFooterStyle = 'ListFooterComponentStyle' in raw
  let listFooterRes: { style: unknown; changed: boolean } | undefined
  if (hasListFooterClass || hasListFooterStyle) {
    listFooterRes = buildCompositeStyle(
      raw.ListFooterComponentClassName,
      raw.ListFooterComponentStyle,
    )
  }

  const encodedAttrs = attrs !== undefined ? encodeFlatMap(attrs) : undefined
  const encodedVars = mergedVars !== undefined ? encodeFlatMap(mergedVars) : undefined

  const nextAttrs = encodedAttrs !== undefined && encodedAttrs.length > 0 ? encodedAttrs : undefined
  const nextVars = encodedVars !== undefined && encodedVars.length > 0 ? encodedVars : undefined
  const nextFlags = flags !== NucInlineFlag.None ? flags : undefined

  const needsAttrs = nextAttrs !== undefined ? nextAttrs !== incomingAttrs : NUC_ATTRS_PROP in raw
  const needsVars = nextVars !== undefined ? nextVars !== incomingVars : NUC_VARS_PROP in raw
  const needsFlags = nextFlags !== incomingFlags
  const needsInlineKeys =
    inlineKeysStr !== undefined ? inlineKeysStr !== incomingKeys : NUC_INLINE_KEYS_PROP in raw
  const needsStyleChange = styleResult?.styleChanged === true
  const needsContentContainerChange =
    hasContentContainerClass || contentContainerRes?.changed === true
  const needsColumnWrapperChange = hasColumnWrapperClass || columnWrapperRes?.changed === true
  const needsImageChange = hasImageClass || imageRes?.changed === true
  const needsListHeaderChange = hasListHeaderClass || listHeaderRes?.changed === true
  const needsListFooterChange = hasListFooterClass || listFooterRes?.changed === true

  if (
    !needsAttrs &&
    !needsVars &&
    !needsFlags &&
    !needsInlineKeys &&
    !needsStyleChange &&
    !needsContentContainerChange &&
    !needsColumnWrapperChange &&
    !needsImageChange &&
    !needsListHeaderChange &&
    !needsListFooterChange
  ) {
    return props
  }

  const next: Record<string, unknown> = { ...raw }
  if (needsStyleChange) {
    next.style = styleResult!.style
  }
  if (hasContentContainerClass) {
    delete next.contentContainerClassName
  }
  if (contentContainerRes?.changed === true) {
    next.contentContainerStyle = contentContainerRes.style
  }
  if (hasColumnWrapperClass) {
    delete next.columnWrapperClassName
  }
  if (columnWrapperRes?.changed === true) {
    next.columnWrapperStyle = columnWrapperRes.style
  }
  if (hasImageClass) {
    delete next.imageClassName
  }
  if (imageRes?.changed === true) {
    next.imageStyle = imageRes.style
  }
  if (hasListHeaderClass) {
    delete next.ListHeaderComponentClassName
  }
  if (listHeaderRes?.changed === true) {
    next.ListHeaderComponentStyle = listHeaderRes.style
  }
  if (hasListFooterClass) {
    delete next.ListFooterComponentClassName
  }
  if (listFooterRes?.changed === true) {
    next.ListFooterComponentStyle = listFooterRes.style
  }
  if (nextAttrs !== undefined) {
    next[NUC_ATTRS_PROP] = nextAttrs
  } else if (NUC_ATTRS_PROP in next) {
    delete next[NUC_ATTRS_PROP]
  }
  if (nextVars !== undefined) {
    next[NUC_VARS_PROP] = nextVars
  } else if (NUC_VARS_PROP in next) {
    delete next[NUC_VARS_PROP]
  }
  if (nextFlags !== undefined) {
    next[NUC_INLINE_FLAGS_PROP] = nextFlags
  } else if (NUC_INLINE_FLAGS_PROP in next) {
    delete next[NUC_INLINE_FLAGS_PROP]
  }
  if (inlineKeysStr !== undefined && inlineKeysStr.length > 0) {
    next[NUC_INLINE_KEYS_PROP] = inlineKeysStr
  } else if (NUC_INLINE_KEYS_PROP in next) {
    delete next[NUC_INLINE_KEYS_PROP]
  }
  return next as P
}

declare const require: ((id: string) => unknown) | undefined

let styleWrapperComposites: ReadonlySet<unknown> | undefined

/**
 * React Native composites that give `style` to an outer `View` and spread their other props onto
 * an inner host: `ActivityIndicator` (the native indicator) and `ImageBackground` (the inner
 * `Image`). Loaded lazily, and only in CommonJS/Metro runtimes, so the JSX runtime adds no eager
 * `react-native` import.
 */
function getStyleWrapperComposites(): ReadonlySet<unknown> {
  if (styleWrapperComposites !== undefined) return styleWrapperComposites
  let rn: { ActivityIndicator?: unknown; ImageBackground?: unknown } | undefined
  if (typeof require === 'function') {
    try {
      rn = require('react-native') as typeof rn
    } catch {
      rn = undefined
    }
  }
  const found = new Set<unknown>()
  if (rn?.ActivityIndicator != null) found.add(rn.ActivityIndicator)
  if (rn?.ImageBackground != null) found.add(rn.ImageBackground)
  // Not cached while React Native is unavailable (Node, tests that load it later).
  if (found.size > 0) styleWrapperComposites = found
  return found
}

/**
 * Normalizes the props of a React element of `type` (the JSX runtime entry point).
 *
 * `className` is applied where React Native applies `style`, as `react-native-web` does. For a
 * composite that gives `style` to a different host than its other props (`ActivityIndicator`,
 * `ImageBackground`), `className` travels inside `style` to that host instead of reaching the
 * inner one through `...rest`.
 */
export function transformNucElementProps<P>(type: unknown, props: P): P {
  if (
    props != null &&
    typeof props === 'object' &&
    (typeof (props as Record<string, unknown>).className === 'string' ||
      'imageClassName' in (props as Record<string, unknown>)) &&
    (typeof type === 'function' || (typeof type === 'object' && type !== null)) &&
    getStyleWrapperComposites().has(type)
  ) {
    const raw = props as Record<string, unknown>
    const hasStyle = 'style' in raw
    const { className, style, ...rest } = raw
    // `style` (with `className` and its inline keys/vars inside the carrier) goes to the outer
    // `View`; transform only `rest` so outer `style` keys do not leak via `...rest` onto the
    // inner `ActivityIndicatorView` or `Image`.
    const composite = buildCompositeStyle(className, style)
    const normalizedRest = transformNucProps(rest as P) as Record<string, unknown>
    if (composite.changed) {
      return { ...normalizedRest, style: composite.style } as P
    }
    if (hasStyle) {
      return { ...normalizedRest, style } as P
    }
    return normalizedRest as P
  }
  return transformNucProps(props)
}

/** Resets one-time dev warnings (for tests). */
export function resetPropsWarnings(): void {
  warnedOnce.clear()
}
