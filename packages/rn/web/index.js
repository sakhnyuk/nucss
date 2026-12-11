// Thin Web pass-through for `@nucss/rn` (`react-native-web` / Expo Web / SSR).
// Pure ESM JavaScript so stock Node.js >=22.18 can load it directly from `node_modules/`.
import { createElement, forwardRef } from 'react'
import { adaptWebTargetProps, isWebCssTarget, prependCssStyle } from '@nucss/rn-shared/web/targets'

let webViewResolved = false
let cachedWebView

function getWebViewComponent() {
  if (webViewResolved) return cachedWebView
  webViewResolved = true
  if (typeof require === 'function') {
    try {
      // Literal `'react-native'` specifier so Metro statically resolves and aliases it to
      // `react-native-web` on Web, while pure Node.js ESM skips it cleanly.
      const mod = require('react-native')
      if (mod?.View != null) {
        cachedWebView = mod.View
        return cachedWebView
      }
    } catch {
      // `react-native` is unavailable (SSR / pure DOM without RNW); cache the miss and fall back to `'div'`.
    }
  }
  return undefined
}

function adaptForRnwView(View, props) {
  if (isWebCssTarget(View)) {
    return adaptWebTargetProps(View, props)
  }
  // Fallback for a custom or mocked View that does not match RNW heuristics: prepend `$$css` style
  // entries for non-empty `className` while preserving the original `className` prop.
  if (props != null && typeof props === 'object' && typeof props.className === 'string' && props.className.trim().length > 0) {
    return { ...props, style: prependCssStyle(props.className, props.style) }
  }
  return props
}

/**
 * Web implementation of `<CssView>`: renders `react-native` / `react-native-web`'s `View`
 * (adapting `className` / `data-*` into `$$css` / `dataSet`) when available, or falls back to
 * a plain DOM `'div'` with `className` pass-through in SSR / pure DOM environments.
 */
export const CssView = forwardRef(function CssView(props, ref) {
  const RnView = getWebViewComponent()
  if (RnView !== undefined) {
    const adapted = adaptForRnwView(RnView, props)
    return createElement(RnView, ref != null ? { ...adapted, ref } : adapted)
  }
  return createElement('div', ref != null ? { ...props, ref } : props)
})
CssView.displayName = 'CssView'

export {
  B1_INSTALLED_SYMBOL,
  bootstrapRn,
  connectEnvironment,
  CSSScope,
  decodeBase64,
  decodeFlatMap,
  disconnectEnvironment,
  documentElement,
  encodeFlatMap,
  flushPendingCssTargets,
  getColorSchemePreference,
  getCSSVariable,
  getNativeRuntime,
  installRnRuntime,
  isCustomProp,
  MOTION_EVENT_PROP_KEYS,
  NUC_ATTRS_PROP,
  NUC_ENTRY_SEP,
  NUC_INLINE_FLAGS_PROP,
  NUC_INLINE_KEYS_PROP,
  NUC_RECORD_SEP,
  NUC_RN_JSI_ABI_VERSION,
  NUC_VARS_PROP,
  NucInlineFlag,
  NucMotionEventKind,
  patchViewConfig,
  registerCssTarget,
  registerEncodedStyles,
  registerStyles,
  resetMotion,
  resolveRnPrivateInterface,
  RN_PRIVATE_INTERFACE_PATHS,
  setColorScheme,
  setSafeAreaInsets,
  subscribeCSSValues,
  TARGET_FLAG_INVALIDATE_SVG_ON_COLOR,
  TARGET_FLAG_SKIP_BACKGROUND_COLOR,
  TARGET_FLAG_SKIP_LAYOUT,
  TARGET_FLAG_SKIP_OPACITY,
  TARGET_FLAG_SKIP_STANDARD_VISUALS,
  transformNucProps,
  tryGetNativeRuntime,
  useColorScheme,
  useCSSVariable,
  withCss,
} from '@nucss/rn-shared/web'
