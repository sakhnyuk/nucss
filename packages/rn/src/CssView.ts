// `<CssView>` component for `@nucss/rn`: wraps the `NucCssView` Fabric host component
// (`specs/CssViewNativeComponent.ts`) with lazy loading (preserving the B2 Node.js import invariant
// and preventing premature `ReactNativeViewConfigRegistry` / `ReactFabric` access before bootstrap),
// stock React Native `View.js` ARIA / `id` / `tabIndex` prop mapping, and `TextAncestorContext` reset.
import {
  createContext,
  useContext,
  type ComponentType,
  type Context,
  type FunctionComponent,
  type ReactNode,
  type Ref,
} from 'react'
import * as ReactJSXRuntime from 'react/jsx-runtime'
import type { ViewProps } from 'react-native'
import { loadReactNative } from '@nucss/rn-shared/native/environment'
import { transformNucProps, type CSSVars, type NucExtraProps } from '@nucss/rn-shared/native/props'

declare const require: ((id: string) => unknown) | undefined

type ViewStyleWithVars = ViewProps['style'] | (NonNullable<ViewProps['style']> & CSSVars) | CSSVars

export type CssViewProps = Omit<ViewProps, 'style' | 'children'> &
  NucExtraProps & {
    style?: ViewStyleWithVars
    children?: ReactNode
    ref?: Ref<unknown>
  }

type NativeHostComponent = ComponentType<Record<string, unknown>> | string
type NativeCssViewLoader = () => unknown

let cachedNativeCssView: NativeHostComponent | undefined
let testNativeCssViewOverride: NativeHostComponent | undefined
let testNativeCssViewLoader: NativeCssViewLoader | undefined
let activeNativeCssView: NativeHostComponent | undefined

const FALLBACK_TEXT_ANCESTOR_CONTEXT: Context<boolean> = createContext(false)
let cachedTextAncestorContext: Context<boolean> | undefined
let testTextAncestorContextOverride: Context<boolean> | undefined
let activeTextAncestorContext: Context<boolean> | undefined

function unwrapNativeComponentModule(mod: unknown): NativeHostComponent {
  const resolved =
    mod != null && typeof mod === 'object' && 'default' in mod
      ? (mod as { default?: NativeHostComponent }).default
      : (mod as NativeHostComponent | undefined)
  if (resolved == null) {
    throw new Error('[@nucss/rn] CssViewNativeComponent did not export a native component.')
  }
  return resolved
}

/**
 * Lazily loads `../specs/CssViewNativeComponent.ts` on first render (strictly after `bootstrapRn()`).
 * Metro statically analyzes the `require(...)` call so codegen transforms the spec at bundle time,
 * while pure Node.js ESM (without `require`) falls back to `'NucCssView'`. Real `require` failures
 * propagate rather than being silently hidden.
 */
export function getNativeCssView(): NativeHostComponent {
  if (activeNativeCssView !== undefined) {
    return activeNativeCssView
  }
  if (testNativeCssViewLoader !== undefined) {
    const resolved = unwrapNativeComponentModule(testNativeCssViewLoader())
    cachedNativeCssView = resolved
    activeNativeCssView = resolved
    return resolved
  }
  if (typeof require !== 'function') {
    return 'NucCssView'
  }
  const resolved = unwrapNativeComponentModule(require('../specs/CssViewNativeComponent.ts'))
  cachedNativeCssView = resolved
  activeNativeCssView = resolved
  return resolved
}

function getTextAncestorContext(): Context<boolean> {
  if (activeTextAncestorContext !== undefined) {
    return activeTextAncestorContext
  }
  const ctx = loadReactNative()?.unstable_TextAncestorContext
  if (ctx != null && typeof ctx === 'object' && 'Provider' in ctx) {
    cachedTextAncestorContext = ctx as Context<boolean>
    activeTextAncestorContext = cachedTextAncestorContext
    return cachedTextAncestorContext
  }
  cachedTextAncestorContext = FALLBACK_TEXT_ANCESTOR_CONTEXT
  activeTextAncestorContext = cachedTextAncestorContext
  return cachedTextAncestorContext
}

/** Overrides the underlying native `NucCssView` component rendered by `<CssView>` (for tests). */
export function setCssViewNativeComponentForTests(component: NativeHostComponent | undefined): void {
  testNativeCssViewOverride = component
  activeNativeCssView = component ?? cachedNativeCssView
}

/** Overrides the native component loader used by `getNativeCssView()` (for error-propagation tests). */
export function setCssViewLoaderForTests(loader: NativeCssViewLoader | undefined): void {
  testNativeCssViewLoader = loader
  cachedNativeCssView = undefined
  activeNativeCssView = testNativeCssViewOverride
}

/** Overrides `unstable_TextAncestorContext` read by `<CssView>` (for tests). */
export function setTextAncestorContextForTests(ctx: Context<boolean> | undefined): void {
  testTextAncestorContextOverride = ctx
  activeTextAncestorContext = ctx ?? cachedTextAncestorContext
}

/** Clears cached `CssViewNativeComponent` and `TextAncestorContext` resolution (for tests). */
export function resetCssViewForTests(): void {
  cachedNativeCssView = undefined
  testNativeCssViewOverride = undefined
  testNativeCssViewLoader = undefined
  activeNativeCssView = undefined
  cachedTextAncestorContext = undefined
  testTextAncestorContextOverride = undefined
  activeTextAncestorContext = undefined
}

const VIEW_ARIA_KEY_SET: ReadonlySet<string> = new Set([
  'aria-busy',
  'aria-checked',
  'aria-disabled',
  'aria-expanded',
  'aria-hidden',
  'aria-label',
  'aria-labelledby',
  'aria-live',
  'aria-selected',
  'aria-valuemax',
  'aria-valuemin',
  'aria-valuenow',
  'aria-valuetext',
])

function hasViewAriaMappingProp(props: Record<string, unknown>): boolean {
  // Fast-path scan over own props (typically 2-3 keys on hot cards) while preserving stock RN
  // `View.js` semantics even for nullish `aria-*` overrides (e.g. `aria-label={null}`).
  for (const k in props) {
    if (
      k === 'id' ||
      k === 'tabIndex' ||
      (k.charCodeAt(0) === 97 /* 'a' */ && VIEW_ARIA_KEY_SET.has(k))
    ) {
      return true
    }
  }
  return false
}

/**
 * Mirrors React Native `View.js`'s `aria-*`, `id`, and `tabIndex` mapping onto native `ViewProps`
 * with a zero-allocation fast path when none of those props are present.
 */
function resolveViewAccessibilityProps(props: Record<string, unknown>): Record<string, unknown> {
  if (!hasViewAriaMappingProp(props)) {
    return props
  }
  const {
    accessibilityState,
    accessibilityValue,
    'aria-busy': ariaBusy,
    'aria-checked': ariaChecked,
    'aria-disabled': ariaDisabled,
    'aria-expanded': ariaExpanded,
    'aria-hidden': ariaHidden,
    'aria-label': ariaLabel,
    'aria-labelledby': ariaLabelledBy,
    'aria-live': ariaLive,
    'aria-selected': ariaSelected,
    'aria-valuemax': ariaValueMax,
    'aria-valuemin': ariaValueMin,
    'aria-valuenow': ariaValueNow,
    'aria-valuetext': ariaValueText,
    id,
    tabIndex,
    ...otherProps
  } = props

  const resolved: Record<string, unknown> = otherProps

  if (typeof ariaLabelledBy === 'string') {
    resolved.accessibilityLabelledBy = ariaLabelledBy.split(/\s*,\s*/g)
  }
  if (ariaLabel !== undefined) {
    resolved.accessibilityLabel = ariaLabel
  }
  if (ariaLive !== undefined) {
    resolved.accessibilityLiveRegion = ariaLive === 'off' ? 'none' : ariaLive
  }
  if (ariaHidden !== undefined) {
    resolved.accessibilityElementsHidden = ariaHidden
    if (ariaHidden === true) {
      resolved.importantForAccessibility = 'no-hide-descendants'
    }
  }
  if (id !== undefined) {
    resolved.nativeID = id
  }
  if (tabIndex !== undefined) {
    resolved.focusable = !tabIndex
  }

  const accState =
    accessibilityState != null && typeof accessibilityState === 'object'
      ? (accessibilityState as Record<string, unknown>)
      : undefined
  if (
    accState !== undefined ||
    ariaBusy != null ||
    ariaChecked != null ||
    ariaDisabled != null ||
    ariaExpanded != null ||
    ariaSelected != null
  ) {
    resolved.accessibilityState = {
      busy: ariaBusy ?? accState?.busy,
      checked: ariaChecked ?? accState?.checked,
      disabled: ariaDisabled ?? accState?.disabled,
      expanded: ariaExpanded ?? accState?.expanded,
      selected: ariaSelected ?? accState?.selected,
    }
  }

  const accValue =
    accessibilityValue != null && typeof accessibilityValue === 'object'
      ? (accessibilityValue as Record<string, unknown>)
      : undefined
  if (
    accValue !== undefined ||
    ariaValueMax != null ||
    ariaValueMin != null ||
    ariaValueNow != null ||
    ariaValueText != null
  ) {
    resolved.accessibilityValue = {
      max: ariaValueMax ?? accValue?.max,
      min: ariaValueMin ?? accValue?.min,
      now: ariaValueNow ?? accValue?.now,
      text: ariaValueText ?? accValue?.text,
    }
  }

  return resolved
}

/**
 * Full-engine CSS view backed by the `NucCssView` Fabric component (Taffy layout + native CssPaint).
 * Accepts all standard React Native `ViewProps` plus `className`, `data-*`, `dir`, `inert`,
 * inline `--*` custom properties, and CSS motion event handlers.
 */
export const CssView: FunctionComponent<CssViewProps> = function CssView(props: CssViewProps) {
  const textAncestorCtx = activeTextAncestorContext ?? getTextAncestorContext()
  const hasTextAncestor = useContext(textAncestorCtx)
  const normalized = transformNucProps(props as Record<string, unknown>)
  let resolved = resolveViewAccessibilityProps(normalized)
  // React 19 dev props can have a non-enumerable key warning getter. Keep the key on
  // the wrapper and never read that getter or mutate React's frozen props.
  if ('key' in resolved) {
    resolved = { ...resolved }
    delete resolved.key
  }
  const Host = activeNativeCssView ?? getNativeCssView()
  const actualView = ReactJSXRuntime.jsx(Host as never, resolved)
  if (hasTextAncestor) {
    return ReactJSXRuntime.jsx(textAncestorCtx.Provider as never, {
      value: false,
      children: actualView,
    })
  }
  return actualView
}
CssView.displayName = 'CssView'
