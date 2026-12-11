// Shared Web pass-through for `@nucss/rn-lite` and `@nucss/rn` (`react-native-web` / Expo Web / SSR).
// Pure ESM JavaScript so stock Node.js >=22.18 can load it directly from `node_modules/`.
//
// Zero native / Fabric / WASM imports: the browser runs the CSS cascade, inheritance, `var()`,
// `:has()`, interactive pseudo-classes, `@media`, and CSS animations directly.
import {
  createContext,
  createElement,
  forwardRef,
  useCallback,
  useContext,
  useEffect,
  useLayoutEffect,
  useReducer,
  useRef,
  useSyncExternalStore,
} from 'react'

import { adaptWebTargetProps, registerWebCssTarget } from './targets.js'

export { bootstrapRn, bootstrapRnLite } from './bootstrap.js'
export { decodeBase64, registerEncodedStyles, registerStyles } from './sheet.js'

// ---------------------------------------------------------------------------
// DOM accessors (SSR-safe).
// ---------------------------------------------------------------------------

function getDomDocument() {
  return globalThis.document
}

function getDomDocumentElement() {
  return getDomDocument()?.documentElement ?? undefined
}

function getDomWindow() {
  return globalThis.window
}

function getMutationObserverCtor() {
  const ctor = globalThis.MutationObserver
  return typeof ctor === 'function' ? ctor : undefined
}

// ---------------------------------------------------------------------------
// Constants & pure-JS utilities matching `src/index.ts`.
// ---------------------------------------------------------------------------

export const NUC_RN_JSI_ABI_VERSION = 1
export const NUC_RECORD_SEP = '\x1e'
export const NUC_ENTRY_SEP = '\x1f'

export const NucInlineFlag = {
  None: 0,
  ExplicitColor: 1 << 0,
  HasInlineStyle: 1 << 1,
  HasDisabledProp: 1 << 2,
  Disabled: 1 << 3,
  Inert: 1 << 4,
  Checked: 1 << 5,
  Invalid: 1 << 6,
  HasChangeHandler: 1 << 7,
}

export const NUC_ATTRS_PROP = '__nucAttrs'
export const NUC_VARS_PROP = '__nucVars'
export const NUC_INLINE_FLAGS_PROP = '__nucInlineFlags'
export const NUC_INLINE_KEYS_PROP = '__nucInlineKeys'

export const B1_INSTALLED_SYMBOL = Symbol.for('nucss.rnLite.b1Installed')

export const TARGET_FLAG_SKIP_BACKGROUND_COLOR = 1 << 0
export const TARGET_FLAG_SKIP_OPACITY = 1 << 1
export const TARGET_FLAG_SKIP_STANDARD_VISUALS = 1 << 2
export const TARGET_FLAG_SKIP_LAYOUT = 1 << 3
export const TARGET_FLAG_INVALIDATE_SVG_ON_COLOR = 1 << 4

export const RN_PRIVATE_INTERFACE_PATHS = [
  'react-native/react-private-interface',
  'react-native/Libraries/ReactPrivate/ReactNativePrivateInterface',
]

const SANITIZE_SEPS = /[\x1e\x1f]/g

function sanitizeSegment(text) {
  return text.indexOf(NUC_RECORD_SEP) === -1 && text.indexOf(NUC_ENTRY_SEP) === -1
    ? text
    : text.replace(SANITIZE_SEPS, '')
}

export function encodeFlatMap(entries) {
  let out = ''
  for (const key in entries) {
    const value = entries[key]
    if (value === undefined) continue
    const cleanKey = sanitizeSegment(key)
    if (cleanKey.length === 0) continue
    if (out.length > 0) out += NUC_ENTRY_SEP
    out += `${cleanKey}${NUC_RECORD_SEP}${sanitizeSegment(value)}`
  }
  return out
}

export function decodeFlatMap(encoded) {
  const out = {}
  if (!encoded) return out
  let start = 0
  while (start <= encoded.length) {
    const nextEntry = encoded.indexOf(NUC_ENTRY_SEP, start)
    const end = nextEntry === -1 ? encoded.length : nextEntry
    if (end > start) {
      const sep = encoded.indexOf(NUC_RECORD_SEP, start)
      if (sep !== -1 && sep < end) {
        const key = encoded.slice(start, sep)
        const value = encoded.slice(sep + 1, end)
        if (key.length > 0) out[key] = value
      }
    }
    if (nextEntry === -1) break
    start = nextEntry + 1
  }
  return out
}

const WEB_NOOP_RUNTIME = {
  abiVersion: NUC_RN_JSI_ABI_VERSION,
  registerStyles: () => false,
  setNodeMeta: () => {},
  setRootAttr: () => {},
  setEnvironment: () => {},
  setSafeAreaInsets: () => {},
  getMetrics: () => ({
    abiVersion: NUC_RN_JSI_ABI_VERSION,
    ruleCount: 0,
    surfaceCount: 0,
    nodeCount: 0,
    metaCount: 0,
    lastCommits: [],
  }),
  setRootClasses: () => {},
  setRootVar: () => false,
  getVar: () => undefined,
  setColorRoles: () => false,
  setAccessibility: () => {},
  isDark: () => false,
  setValuesListenerActive: () => {},
  getValuesVersion: () => ({ root: 0, tree: 0 }),
}

export function tryGetNativeRuntime() {
  return undefined
}

export function getNativeRuntime() {
  return WEB_NOOP_RUNTIME
}

export function resolveRnPrivateInterface(_loader) {
  throw new Error(
    "[@nucss/rn-lite/web] React Native's private interface is unavailable on Web.",
  )
}

export function isCustomProp(name) {
  return name.length >= 2 && name.charCodeAt(0) === 45 && name.charCodeAt(1) === 45
}

/** Identity pass-through on Web: zero internal `__nuc*` props are injected. */
export function transformNucProps(props) {
  return props
}

export function installRnRuntime(_options) {
  return false
}

export const installRnLiteRuntime = installRnRuntime

export function patchViewConfig(viewConfig) {
  return viewConfig
}

export function registerCssTarget(componentOrNames, _config) {
  registerWebCssTarget(componentOrNames)
}

export function flushPendingCssTargets(_runtimeOverride) {
  return 0
}

export function connectEnvironment(_host) {
  return false
}

export function disconnectEnvironment() {}

export function setSafeAreaInsets(_insets) {}

/**
 * ForwardRef wrapper on Web: adapts `className` / `data-*` into `$$css` / `dataSet` for
 * `react-native-web` host components and explicitly registered Web CSS targets, while passing
 * DOM and custom React components through untouched.
 */
export function withCss(Component) {
  const Wrapped = forwardRef((props, ref) => {
    const resolved = adaptWebTargetProps(Component, props)
    if (ref != null) {
      return createElement(Component, { ...resolved, ref })
    }
    return createElement(Component, resolved)
  })
  const innerName =
    Component.displayName ||
    Component.name ||
    Component.render?.displayName ||
    Component.render?.name ||
    'Component'
  Wrapped.displayName = `withCss(${innerName})`
  return Wrapped
}

// ---------------------------------------------------------------------------
// Reactive root value subscription (MutationObserver + matchMedia + resize).
// ---------------------------------------------------------------------------

const rootListeners = new Set()
let microtaskQueued = false
let rootObserver
let detachRootEnv

function enqueueMicrotask(fn) {
  const qm = globalThis.queueMicrotask
  if (typeof qm === 'function') {
    qm(fn)
  } else {
    void Promise.resolve().then(fn)
  }
}

function notifyRootListeners() {
  if (rootListeners.size === 0 || microtaskQueued) return
  microtaskQueued = true
  enqueueMicrotask(() => {
    microtaskQueued = false
    for (const listener of [...rootListeners]) listener()
  })
}

function attachMediaChange(mql, cb) {
  if (typeof mql.addEventListener === 'function') {
    mql.addEventListener('change', cb)
    return () => mql.removeEventListener?.('change', cb)
  }
  if (typeof mql.addListener === 'function') {
    mql.addListener(cb)
    return () => mql.removeListener?.(cb)
  }
  return () => {}
}

function startRootObservers() {
  if (rootObserver !== undefined || detachRootEnv !== undefined) return
  const cleanups = []

  const docEl = getDomDocumentElement()
  const Observer = getMutationObserverCtor()
  if (docEl !== undefined && Observer !== undefined) {
    try {
      const obs = new Observer(() => notifyRootListeners())
      obs.observe(docEl, { attributes: true })
      rootObserver = obs
    } catch {
      // Ignore mock DOM elements that cannot be observed by native MutationObserver.
    }
  }

  const win = getDomWindow()
  if (win !== undefined) {
    const onEnvChange = () => notifyRootListeners()
    const mql = win.matchMedia?.('(prefers-color-scheme: dark)')
    if (mql != null) {
      cleanups.push(attachMediaChange(mql, onEnvChange))
    }
    if (typeof win.addEventListener === 'function') {
      win.addEventListener('resize', onEnvChange)
      cleanups.push(() => win.removeEventListener?.('resize', onEnvChange))
    }
  }

  detachRootEnv = () => {
    for (const fn of cleanups) {
      try {
        fn()
      } catch {
        // Ignore teardown errors.
      }
    }
  }
}

function stopRootObservers() {
  if (rootObserver !== undefined) {
    try {
      rootObserver.disconnect()
    } catch {
      // Ignore disconnect errors.
    }
    rootObserver = undefined
  }
  if (detachRootEnv !== undefined) {
    detachRootEnv()
    detachRootEnv = undefined
  }
}

/**
 * Calls `listener` at most once per microtask when `:root` attributes, color scheme, or viewport
 * size change in the browser. Safe no-op during SSR.
 */
export function subscribeCSSValues(listener) {
  if (getDomDocument() === undefined && getDomWindow() === undefined) {
    return () => {}
  }
  rootListeners.add(listener)
  if (rootListeners.size === 1) {
    startRootObservers()
  }
  return () => {
    rootListeners.delete(listener)
    if (rootListeners.size === 0) {
      stopRootObservers()
    }
  }
}

// ---------------------------------------------------------------------------
// `documentElement`: thin SSR-safe wrapper over `document.documentElement`.
// ---------------------------------------------------------------------------

let warnedNonFinite = false

function isDev() {
  return globalThis.__DEV__ === true
}

function warnNonFiniteOnce(name, value) {
  if (!isDev() || warnedNonFinite) return
  warnedNonFinite = true
  console.warn(
    `[@nucss/rn-lite] Ignoring non-finite value (${String(value)}) for CSS custom property "${name}".`,
  )
}

function validateClassTokens(names) {
  for (const n of names) {
    if (n === '' || /\s/.test(n)) {
      throw new Error(`nucss: "${n}" is not a class name (a token without white space).`)
    }
  }
  return names
}

const isDocumentAttr = (name) => /^(?:(?:data|aria)-|role$|dir$)/i.test(name)

const webClassList = {
  add(...names) {
    validateClassTokens(names)
    const list = getDomDocumentElement()?.classList
    if (list === undefined || names.length === 0) return
    list.add(...names)
    notifyRootListeners()
  },
  remove(...names) {
    validateClassTokens(names)
    const list = getDomDocumentElement()?.classList
    if (list === undefined || names.length === 0) return
    list.remove(...names)
    notifyRootListeners()
  },
  toggle(name, force) {
    validateClassTokens([name])
    const list = getDomDocumentElement()?.classList
    if (list === undefined) return false
    const result = force === undefined ? list.toggle(name) : list.toggle(name, force)
    notifyRootListeners()
    return result
  },
  contains(name) {
    return getDomDocumentElement()?.classList?.contains(name) ?? false
  },
  replace(name, next) {
    validateClassTokens([name, next])
    const list = getDomDocumentElement()?.classList
    if (list === undefined) return false
    let replaced
    if (typeof list.replace === 'function') {
      replaced = list.replace(name, next)
    } else if (list.contains(name)) {
      list.remove(name)
      list.add(next)
      replaced = true
    } else {
      replaced = false
    }
    if (replaced) notifyRootListeners()
    return replaced
  },
  get length() {
    return getDomDocumentElement()?.classList?.length ?? 0
  },
  item(index) {
    return getDomDocumentElement()?.classList?.item(index) ?? null
  },
  toString() {
    return getDomDocumentElement()?.classList?.toString() ?? ''
  },
}

const webStyle = {
  setProperty(name, value) {
    if (!isCustomProp(name)) return
    if (value == null || value === '') {
      webStyle.removeProperty(name)
      return
    }
    let text
    if (typeof value === 'number') {
      if (!Number.isFinite(value)) {
        warnNonFiniteOnce(name, value)
        return
      }
      text = String(value)
    } else {
      text = value
    }
    const style = getDomDocumentElement()?.style
    if (style === undefined) return
    style.setProperty(name, text)
    notifyRootListeners()
  },
  removeProperty(name) {
    if (!isCustomProp(name)) return ''
    const style = getDomDocumentElement()?.style
    if (style === undefined) return ''
    const prev = style.removeProperty(name) ?? ''
    notifyRootListeners()
    return prev
  },
  getPropertyValue(name) {
    if (!isCustomProp(name)) return ''
    return getDomDocumentElement()?.style?.getPropertyValue(name) ?? ''
  },
}

export const documentElement = {
  classList: webClassList,
  style: webStyle,
  get className() {
    return getDomDocumentElement()?.className ?? ''
  },
  set className(value) {
    const el = getDomDocumentElement()
    if (el === undefined) return
    el.className = value
    notifyRootListeners()
  },
  get dir() {
    const el = getDomDocumentElement()
    const raw = (el?.getAttribute?.('dir') ?? el?.dir)?.toLowerCase()
    return raw === 'ltr' || raw === 'rtl' || raw === 'auto' ? raw : ''
  },
  set dir(value) {
    documentElement.setAttribute('dir', value)
  },
  setAttribute(name, value) {
    const key = name.toLowerCase()
    if (!isDocumentAttr(key)) return
    const el = getDomDocumentElement()
    if (el === undefined) return
    if (typeof el.setAttribute === 'function') {
      el.setAttribute(key, value)
    } else if (key === 'dir') {
      el.dir = value
    }
    notifyRootListeners()
  },
  getAttribute(name) {
    const key = name.toLowerCase()
    if (!isDocumentAttr(key)) return null
    const el = getDomDocumentElement()
    if (el === undefined) return null
    if (typeof el.getAttribute === 'function') {
      return el.getAttribute(key)
    }
    return key === 'dir' && el.dir !== undefined ? el.dir : null
  },
  removeAttribute(name) {
    const key = name.toLowerCase()
    if (!isDocumentAttr(key)) return
    const el = getDomDocumentElement()
    if (el === undefined) return
    if (typeof el.removeAttribute === 'function') {
      el.removeAttribute(key)
    } else if (key === 'dir') {
      el.dir = ''
    }
    notifyRootListeners()
  },
  hasAttribute(name) {
    const key = name.toLowerCase()
    if (!isDocumentAttr(key)) return false
    const el = getDomDocumentElement()
    if (el === undefined) return false
    if (typeof el.hasAttribute === 'function') {
      return el.hasAttribute(key)
    }
    return key === 'dir' && Boolean(el.dir)
  },
  toggleAttribute(name, force) {
    const key = name.toLowerCase()
    if (!isDocumentAttr(key)) return false
    const el = getDomDocumentElement()
    if (el === undefined) return false
    let result
    if (typeof el.toggleAttribute === 'function') {
      result = force === undefined ? el.toggleAttribute(key) : el.toggleAttribute(key, force)
    } else {
      const on = force ?? !documentElement.hasAttribute(key)
      if (on && !documentElement.hasAttribute(key)) documentElement.setAttribute(key, '')
      if (!on) documentElement.removeAttribute(key)
      result = on
    }
    notifyRootListeners()
    return result
  },
}

// ---------------------------------------------------------------------------
// CSS value & color normalization (`getCSSVariable`, `useCSSVariable`, `useColorScheme`).
// ---------------------------------------------------------------------------

const NUMBER_RE = /^[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?$/i
const LENGTH_RE = /^([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)(px|rem|em)$/i
const HEX_COLOR_RE = /^#([0-9a-f]{3}|[0-9a-f]{4}|[0-9a-f]{6}|[0-9a-f]{8})$/i
const NUM_TOK = '[+-]?(?:\\d+\\.?\\d*|\\.\\d+)(?:e[+-]?\\d+)?'
const RGB_COMMA_NUM_RE = new RegExp(
  `^rgba?\\(\\s*(${NUM_TOK})\\s*,\\s*(${NUM_TOK})\\s*,\\s*(${NUM_TOK})(?:\\s*,\\s*(${NUM_TOK}%?))?\\s*\\)$`,
  'i',
)
const RGB_COMMA_PCT_RE = new RegExp(
  `^rgba?\\(\\s*(${NUM_TOK}%)\\s*,\\s*(${NUM_TOK}%)\\s*,\\s*(${NUM_TOK}%)(?:\\s*,\\s*(${NUM_TOK}%?))?\\s*\\)$`,
  'i',
)
const RGB_SPACE_RE = new RegExp(
  `^rgba?\\(\\s*(${NUM_TOK}%?|none)\\s+(${NUM_TOK}%?|none)\\s+(${NUM_TOK}%?|none)(?:\\s*\\/\\s*(${NUM_TOK}%?|none))?\\s*\\)$`,
  'i',
)
const ANGLE_TOK = `${NUM_TOK}(?:deg|rad|grad|turn)?`
const HSL_COMMA_RE = new RegExp(
  `^hsla?\\(\\s*(${ANGLE_TOK})\\s*,\\s*(${NUM_TOK}%)\\s*,\\s*(${NUM_TOK}%)(?:\\s*,\\s*(${NUM_TOK}%?))?\\s*\\)$`,
  'i',
)
const HSL_SPACE_RE = new RegExp(
  `^hsla?\\(\\s*(${ANGLE_TOK}|none)\\s+(${NUM_TOK}%?|none)\\s+(${NUM_TOK}%?|none)(?:\\s*\\/\\s*(${NUM_TOK}%?|none))?\\s*\\)$`,
  'i',
)
const HWB_RE = new RegExp(
  `^hwb\\(\\s*(${ANGLE_TOK}|none)\\s+(${NUM_TOK}%?|none)\\s+(${NUM_TOK}%?|none)(?:\\s*\\/\\s*(${NUM_TOK}%?|none))?\\s*\\)$`,
  'i',
)
const OKLCH_RE = new RegExp(
  `^oklch\\(\\s*(${NUM_TOK}%?|none)\\s+(${NUM_TOK}%?|none)\\s+(${ANGLE_TOK}|none)(?:\\s*\\/\\s*(${NUM_TOK}%?|none))?\\s*\\)$`,
  'i',
)
const OKLAB_RE = new RegExp(
  `^oklab\\(\\s*(${NUM_TOK}%?|none)\\s+(${NUM_TOK}%?|none)\\s+(${NUM_TOK}%?|none)(?:\\s*\\/\\s*(${NUM_TOK}%?|none))?\\s*\\)$`,
  'i',
)

const NON_COLOR_KEYWORDS = new Set([
  'inherit',
  'initial',
  'unset',
  'revert',
  'revert-layer',
  'currentcolor',
])

// Standard CSS Color 4 named colors (used as pure-JS fallback when Canvas 2D is unavailable).
const NAMED_COLORS = Object.assign(Object.create(null), {
  transparent: '#00000000',
  aliceblue: '#f0f8ffff',
  antiquewhite: '#faebd7ff',
  aqua: '#00ffffff',
  aquamarine: '#7fffd4ff',
  azure: '#f0ffffff',
  beige: '#f5f5dcff',
  bisque: '#ffe4c4ff',
  black: '#000000ff',
  blanchedalmond: '#ffebcdff',
  blue: '#0000ffff',
  blueviolet: '#8a2be2ff',
  brown: '#a52a2aff',
  burlywood: '#deb887ff',
  cadetblue: '#5f9ea0ff',
  chartreuse: '#7fff00ff',
  chocolate: '#d2691eff',
  coral: '#ff7f50ff',
  cornflowerblue: '#6495edff',
  cornsilk: '#fff8dcff',
  crimson: '#dc143cff',
  cyan: '#00ffffff',
  darkblue: '#00008bff',
  darkcyan: '#008b8bff',
  darkgoldenrod: '#b8860bff',
  darkgray: '#a9a9a9ff',
  darkgreen: '#006400ff',
  darkgrey: '#a9a9a9ff',
  darkkhaki: '#bdb76bff',
  darkmagenta: '#8b008bff',
  darkolivegreen: '#556b2fff',
  darkorange: '#ff8c00ff',
  darkorchid: '#9932ccff',
  darkred: '#8b0000ff',
  darksalmon: '#e9967aff',
  darkseagreen: '#8fbc8fff',
  darkslateblue: '#483d8bff',
  darkslategray: '#2f4f4fff',
  darkslategrey: '#2f4f4fff',
  darkturquoise: '#00ced1ff',
  darkviolet: '#9400d3ff',
  deeppink: '#ff1493ff',
  deepskyblue: '#00bfffff',
  dimgray: '#696969ff',
  dimgrey: '#696969ff',
  dodgerblue: '#1e90ffff',
  firebrick: '#b22222ff',
  floralwhite: '#fffaf0ff',
  forestgreen: '#228b22ff',
  fuchsia: '#ff00ffff',
  gainsboro: '#dcdcdcff',
  ghostwhite: '#f8f8ffff',
  gold: '#ffd700ff',
  goldenrod: '#daa520ff',
  gray: '#808080ff',
  green: '#008000ff',
  greenyellow: '#adff2fff',
  grey: '#808080ff',
  honeydew: '#f0fff0ff',
  hotpink: '#ff69b4ff',
  indianred: '#cd5c5cff',
  indigo: '#4b0082ff',
  ivory: '#fffff0ff',
  khaki: '#f0e68cff',
  lavender: '#e6e6faff',
  lavenderblush: '#fff0f5ff',
  lawngreen: '#7cfc00ff',
  lemonchiffon: '#fffacdff',
  lightblue: '#add8e6ff',
  lightcoral: '#f08080ff',
  lightcyan: '#e0ffffff',
  lightgoldenrodyellow: '#fafad2ff',
  lightgray: '#d3d3d3ff',
  lightgreen: '#90ee90ff',
  lightgrey: '#d3d3d3ff',
  lightpink: '#ffb6c1ff',
  lightsalmon: '#ffa07aff',
  lightseagreen: '#20b2aaff',
  lightskyblue: '#87cefaff',
  lightslategray: '#778899ff',
  lightslategrey: '#778899ff',
  lightsteelblue: '#b0c4deff',
  lightyellow: '#ffffe0ff',
  lime: '#00ff00ff',
  limegreen: '#32cd32ff',
  linen: '#faf0e6ff',
  magenta: '#ff00ffff',
  maroon: '#800000ff',
  mediumaquamarine: '#66cdaaff',
  mediumblue: '#0000cdff',
  mediumorchid: '#ba55d3ff',
  mediumpurple: '#9370dbff',
  mediumseagreen: '#3cb371ff',
  mediumslateblue: '#7b68eeff',
  mediumspringgreen: '#00fa9aff',
  mediumturquoise: '#48d1ccff',
  mediumvioletred: '#c71585ff',
  midnightblue: '#191970ff',
  mintcream: '#f5fffaff',
  mistyrose: '#ffe4e1ff',
  moccasin: '#ffe4b5ff',
  navajowhite: '#ffdeadff',
  navy: '#000080ff',
  oldlace: '#fdf5e6ff',
  olive: '#808000ff',
  olivedrab: '#6b8e23ff',
  orange: '#ffa500ff',
  orangered: '#ff4500ff',
  orchid: '#da70d6ff',
  palegoldenrod: '#eee8aaff',
  palegreen: '#98fb98ff',
  paleturquoise: '#afeeeeff',
  palevioletred: '#db7093ff',
  papayawhip: '#ffefd5ff',
  peachpuff: '#ffdab9ff',
  peru: '#cd853fff',
  pink: '#ffc0cbff',
  plum: '#dda0ddff',
  powderblue: '#b0e0e6ff',
  purple: '#800080ff',
  rebeccapurple: '#663399ff',
  red: '#ff0000ff',
  rosybrown: '#bc8f8fff',
  royalblue: '#4169e1ff',
  saddlebrown: '#8b4513ff',
  salmon: '#fa8072ff',
  sandybrown: '#f4a460ff',
  seagreen: '#2e8b57ff',
  seashell: '#fff5eeff',
  sienna: '#a0522dff',
  silver: '#c0c0c0ff',
  skyblue: '#87ceebff',
  slateblue: '#6a5acdff',
  slategray: '#708090ff',
  slategrey: '#708090ff',
  snow: '#fffafaff',
  springgreen: '#00ff7fff',
  steelblue: '#4682b4ff',
  tan: '#d2b48cff',
  teal: '#008080ff',
  thistle: '#d8bfd8ff',
  tomato: '#ff6347ff',
  turquoise: '#40e0d0ff',
  violet: '#ee82eeff',
  wheat: '#f5deb3ff',
  white: '#ffffffff',
  whitesmoke: '#f5f5f5ff',
  yellow: '#ffff00ff',
  yellowgreen: '#9acd32ff',
})

function toHexByte(value) {
  const clamped = Math.max(0, Math.min(255, Math.round(value)))
  return clamped.toString(16).padStart(2, '0')
}

function rgbaToHex(r, g, b, a) {
  return `#${toHexByte(r)}${toHexByte(g)}${toHexByte(b)}${toHexByte(a)}`
}

function parseRgbChannel(token) {
  if (token.toLowerCase() === 'none') return 0
  if (token.endsWith('%')) {
    const n = Number(token.slice(0, -1))
    return Number.isFinite(n) ? (n / 100) * 255 : undefined
  }
  const n = Number(token)
  return Number.isFinite(n) ? n : undefined
}

function parseAlphaChannel(token) {
  if (token === undefined) return 255
  if (token.toLowerCase() === 'none') return 0
  if (token.endsWith('%')) {
    const n = Number(token.slice(0, -1))
    return Number.isFinite(n) ? (n / 100) * 255 : undefined
  }
  const n = Number(token)
  return Number.isFinite(n) ? n * 255 : undefined
}

function parseAngleDegrees(token) {
  const lower = token.toLowerCase()
  if (lower === 'none') return 0
  let mult = 1
  let numStr = lower
  if (lower.endsWith('deg')) {
    numStr = lower.slice(0, -3)
  } else if (lower.endsWith('grad')) {
    numStr = lower.slice(0, -4)
    mult = 0.9
  } else if (lower.endsWith('rad')) {
    numStr = lower.slice(0, -3)
    mult = 180 / Math.PI
  } else if (lower.endsWith('turn')) {
    numStr = lower.slice(0, -4)
    mult = 360
  }
  const n = Number(numStr)
  return Number.isFinite(n) ? n * mult : undefined
}

function parsePercentOrUnit(token, pctScale, unitScale) {
  if (token.toLowerCase() === 'none') return 0
  if (token.endsWith('%')) {
    const n = Number(token.slice(0, -1))
    return Number.isFinite(n) ? (n / 100) * pctScale : undefined
  }
  const n = Number(token)
  return Number.isFinite(n) ? n * unitScale : undefined
}

function linearToSrgb(c) {
  const clamped = Math.max(0, Math.min(1, c))
  return clamped <= 0.0031308
    ? 12.92 * clamped
    : 1.055 * Math.pow(clamped, 1 / 2.4) - 0.055
}

function oklabToHex(L, a, b, alpha) {
  const l_ = L + 0.3963377774 * a + 0.2158037573 * b
  const m_ = L - 0.1055613458 * a - 0.0638541728 * b
  const s_ = L - 0.0894841775 * a - 1.2914855480 * b

  const l = l_ * l_ * l_
  const m = m_ * m_ * m_
  const s = s_ * s_ * s_

  const rLin = +4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s
  const gLin = -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s
  const bLin = -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s

  return rgbaToHex(
    linearToSrgb(rLin) * 255,
    linearToSrgb(gLin) * 255,
    linearToSrgb(bLin) * 255,
    alpha,
  )
}

function splitTopLevelArgs(inner) {
  const parts = []
  let depth = 0
  let start = 0
  for (let i = 0; i < inner.length; i++) {
    const ch = inner[i]
    if (ch === '(') depth += 1
    else if (ch === ')') depth = Math.max(0, depth - 1)
    else if (ch === ',' && depth === 0) {
      parts.push(inner.slice(start, i).trim())
      start = i + 1
    }
  }
  parts.push(inner.slice(start).trim())
  return parts
}

function normalizeColorPureJs(raw, isDarkMode) {
  const lower = raw.toLowerCase()
  if (NON_COLOR_KEYWORDS.has(lower)) return undefined

  const named = NAMED_COLORS[lower]
  if (named !== undefined) return named

  const hexMatch = HEX_COLOR_RE.exec(raw)
  if (hexMatch !== null) {
    const hex = hexMatch[1].toLowerCase()
    if (hex.length === 3) {
      return `#${hex[0]}${hex[0]}${hex[1]}${hex[1]}${hex[2]}${hex[2]}ff`
    }
    if (hex.length === 4) {
      return `#${hex[0]}${hex[0]}${hex[1]}${hex[1]}${hex[2]}${hex[2]}${hex[3]}${hex[3]}`
    }
    if (hex.length === 6) {
      return `#${hex}ff`
    }
    return `#${hex}`
  }

  const rgbMatch = RGB_COMMA_NUM_RE.exec(raw) ?? RGB_COMMA_PCT_RE.exec(raw) ?? RGB_SPACE_RE.exec(raw)
  if (rgbMatch !== null) {
    const r = parseRgbChannel(rgbMatch[1])
    const g = parseRgbChannel(rgbMatch[2])
    const b = parseRgbChannel(rgbMatch[3])
    const a = parseAlphaChannel(rgbMatch[4])
    if (r !== undefined && g !== undefined && b !== undefined && a !== undefined) {
      return rgbaToHex(r, g, b, a)
    }
  }

  const hslMatch = HSL_COMMA_RE.exec(raw) ?? HSL_SPACE_RE.exec(raw)
  if (hslMatch !== null) {
    const rawH = parseAngleDegrees(hslMatch[1])
    const rawS = parsePercentOrUnit(hslMatch[2], 1, 0.01)
    const rawL = parsePercentOrUnit(hslMatch[3], 1, 0.01)
    const a = parseAlphaChannel(hslMatch[4])
    if (rawH !== undefined && rawS !== undefined && rawL !== undefined && a !== undefined) {
      const h = ((rawH % 360) + 360) % 360
      const s = Math.max(0, Math.min(1, rawS))
      const l = Math.max(0, Math.min(1, rawL))
      const chroma = s * Math.min(l, 1 - l)
      const f = (n) => {
        const k = (n + h / 30) % 12
        return l - chroma * Math.max(-1, Math.min(k - 3, 9 - k, 1))
      }
      return rgbaToHex(f(0) * 255, f(8) * 255, f(4) * 255, a)
    }
  }

  const hwbMatch = HWB_RE.exec(raw)
  if (hwbMatch !== null) {
    const rawH = parseAngleDegrees(hwbMatch[1])
    const rawW = parsePercentOrUnit(hwbMatch[2], 1, 0.01)
    const rawB = parsePercentOrUnit(hwbMatch[3], 1, 0.01)
    const a = parseAlphaChannel(hwbMatch[4])
    if (rawH !== undefined && rawW !== undefined && rawB !== undefined && a !== undefined) {
      const h = ((rawH % 360) + 360) % 360
      let w = Math.max(0, rawW)
      let bl = Math.max(0, rawB)
      if (w + bl >= 1) {
        const gray = (w / (w + bl)) * 255
        return rgbaToHex(gray, gray, gray, a)
      }
      const f = (n) => {
        const k = (n + h / 30) % 12
        const rgb = 0.5 - 0.5 * Math.max(-1, Math.min(k - 3, 9 - k, 1))
        return (rgb * (1 - w - bl) + w) * 255
      }
      return rgbaToHex(f(0), f(8), f(4), a)
    }
  }

  const oklchMatch = OKLCH_RE.exec(raw)
  if (oklchMatch !== null) {
    const rawL = parsePercentOrUnit(oklchMatch[1], 1, 1)
    const rawC = parsePercentOrUnit(oklchMatch[2], 0.4, 1)
    const rawH = parseAngleDegrees(oklchMatch[3])
    const a = parseAlphaChannel(oklchMatch[4])
    if (rawL !== undefined && rawC !== undefined && rawH !== undefined && a !== undefined) {
      const L = Math.max(0, Math.min(1, rawL))
      const C = Math.max(0, rawC)
      const rad = (rawH * Math.PI) / 180
      return oklabToHex(L, C * Math.cos(rad), C * Math.sin(rad), a)
    }
  }

  const oklabMatch = OKLAB_RE.exec(raw)
  if (oklabMatch !== null) {
    const rawL = parsePercentOrUnit(oklabMatch[1], 1, 1)
    const rawA = parsePercentOrUnit(oklabMatch[2], 0.4, 1)
    const rawB = parsePercentOrUnit(oklabMatch[3], 0.4, 1)
    const alpha = parseAlphaChannel(oklabMatch[4])
    if (rawL !== undefined && rawA !== undefined && rawB !== undefined && alpha !== undefined) {
      return oklabToHex(Math.max(0, Math.min(1, rawL)), rawA, rawB, alpha)
    }
  }

  if (lower.startsWith('light-dark(') && raw.endsWith(')')) {
    const args = splitTopLevelArgs(raw.slice(11, -1))
    if (args.length === 2) {
      const picked = isDarkMode ? args[1] : args[0]
      return normalizeColor(picked, isDarkMode)
    }
  }

  return undefined
}

let cachedCanvasCtx
let cachedCanvasDoc

function getCanvas2dContext() {
  const doc = getDomDocument()
  if (typeof doc?.createElement !== 'function') return undefined
  if (cachedCanvasDoc === doc && cachedCanvasCtx !== undefined) {
    return cachedCanvasCtx
  }
  try {
    const canvas = doc.createElement('canvas')
    canvas.width = 1
    canvas.height = 1
    const ctx = canvas.getContext?.('2d', { willReadFrequently: true }) ?? canvas.getContext?.('2d')
    cachedCanvasDoc = doc
    cachedCanvasCtx = ctx ?? null
    return cachedCanvasCtx
  } catch {
    return undefined
  }
}

function normalizeColorViaCanvas(raw) {
  if (NON_COLOR_KEYWORDS.has(raw.toLowerCase())) return undefined
  const cssObj = globalThis.CSS
  if (typeof cssObj?.supports === 'function') {
    try {
      if (!cssObj.supports('color', raw)) return undefined
    } catch {
      // Ignore CSS.supports errors and rely on sentinel validation below.
    }
  }

  const ctx = getCanvas2dContext()
  if (!ctx) return undefined

  // Dual-sentinel validation: assigning an invalid color leaves `ctx.fillStyle` unchanged.
  ctx.fillStyle = '#010203'
  const s1 = ctx.fillStyle
  ctx.fillStyle = raw
  let accepted = ctx.fillStyle !== s1
  if (!accepted) {
    ctx.fillStyle = '#040506'
    const s2 = ctx.fillStyle
    ctx.fillStyle = raw
    accepted = ctx.fillStyle !== s2
  }
  if (!accepted) return undefined

  // If the browser serialized `fillStyle` directly to `#hex` / `rgb()` / `rgba()`, parse it
  // without lossy premultiplied-alpha quantization from `getImageData`.
  const serialized = typeof ctx.fillStyle === 'string' ? ctx.fillStyle.trim() : ''
  if (serialized.length > 0 && serialized !== raw) {
    const parsed = normalizeColorPureJs(serialized, false)
    if (parsed !== undefined) return parsed
  }

  if (
    typeof ctx.clearRect === 'function' &&
    typeof ctx.fillRect === 'function' &&
    typeof ctx.getImageData === 'function'
  ) {
    ctx.clearRect(0, 0, 1, 1)
    ctx.fillRect(0, 0, 1, 1)
    const data = ctx.getImageData(0, 0, 1, 1)?.data
    if (data && data.length >= 4) {
      return rgbaToHex(data[0], data[1], data[2], data[3])
    }
  }

  return undefined
}

function normalizeColor(raw, isDarkMode = false) {
  const pure = normalizeColorPureJs(raw, isDarkMode)
  if (pure !== undefined) return pure
  return normalizeColorViaCanvas(raw)
}

function parsePositiveFontSize(fontSize) {
  if (!fontSize) return undefined
  const parsed = Number.parseFloat(fontSize)
  return Number.isFinite(parsed) && parsed > 0 ? parsed : undefined
}

function isDarkForElement(computed, win) {
  const scheme = typeof computed?.colorScheme === 'string' ? computed.colorScheme.toLowerCase() : ''
  if (scheme.includes('dark') && !scheme.includes('light')) return true
  if (scheme.includes('light') && !scheme.includes('dark')) return false
  if (colorSchemePreference !== 'system') return colorSchemePreference === 'dark'
  return win.matchMedia?.('(prefers-color-scheme: dark)')?.matches === true
}

function parseComputedCSSVariable(raw, el, win, docEl, computed) {
  const trimmed = raw.trim()
  if (trimmed === '') return undefined

  if (NUMBER_RE.test(trimmed)) {
    const n = Number(trimmed)
    return Number.isFinite(n) ? n : trimmed
  }

  const lenMatch = LENGTH_RE.exec(trimmed)
  if (lenMatch !== null) {
    const n = Number(lenMatch[1])
    if (Number.isFinite(n)) {
      const unit = lenMatch[2].toLowerCase()
      if (unit === 'px') return n
      if (unit === 'rem') {
        const rootFs = parsePositiveFontSize(win.getComputedStyle?.(docEl ?? el)?.fontSize) ?? 16
        return n * rootFs
      }
      if (unit === 'em') {
        const elFs = parsePositiveFontSize(computed?.fontSize ?? win.getComputedStyle?.(el)?.fontSize) ?? 16
        return n * elFs
      }
    }
  }

  const color = normalizeColor(trimmed, isDarkForElement(computed, win))
  if (color !== undefined) return color

  return trimmed
}

function unwrapDomElement(target) {
  if (target == null || typeof target === 'number') return undefined
  if (typeof target === 'object' && 'current' in target) {
    const cur = target.current
    if (cur == null || typeof cur !== 'object') return undefined
    return cur
  }
  return typeof target === 'object' ? target : undefined
}

/**
 * Reads the computed value of CSS custom property `name` (`'--brand'`) from `:root` or a DOM
 * target element/ref. Returns `undefined` during SSR or when unset/unmounted.
 */
export function getCSSVariable(name, target) {
  if (!isCustomProp(name)) return undefined
  const win = getDomWindow()
  if (typeof win?.getComputedStyle !== 'function') return undefined
  const docEl = getDomDocumentElement()

  const el =
    arguments.length >= 2 && target !== undefined ? unwrapDomElement(target) : docEl
  if (el === undefined) return undefined

  const computed = win.getComputedStyle(el)
  if (computed == null) return undefined
  const raw = computed.getPropertyValue(name)
  if (!raw) return undefined
  return parseComputedCSSVariable(raw, el, win, docEl, computed)
}

// ---------------------------------------------------------------------------
// `<CSSScope>` for Web
// ---------------------------------------------------------------------------

const WebScopeContext = createContext(undefined)

function resolveWebScopeTarget(entry) {
  let cur = entry
  while (cur !== undefined) {
    if (cur.target !== undefined) return cur.target
    cur = cur.parent
  }
  return undefined
}

const RN_ONLY_STRIPPED_PROPS = new Set([
  'onLayout',
  'accessibilityHint',
  'accessibilityLiveRegion',
  'accessibilityElementsHidden',
  'accessibilityViewIsModal',
  'accessibilityValue',
  'accessibilityActions',
  'onAccessibilityAction',
  'onAccessibilityTap',
  'onMagicTap',
  'onAccessibilityEscape',
  'accessibilityLanguage',
  'accessibilityIgnoresInvertColors',
  'importantForAccessibility',
  'accessible',
  'focusable',
  'hitSlop',
  'collapsable',
  'needsOffscreenAlphaCompositing',
  'renderToHardwareTextureAndroid',
  'shouldRasterizeIOS',
  'removeClippedSubviews',
  'hrefAttrs',
  'onStartShouldSetResponder',
  'onMoveShouldSetResponder',
  'onResponderGrant',
  'onResponderMove',
  'onResponderRelease',
  'onResponderTerminate',
  'onResponderTerminationRequest',
  'onStartShouldSetResponderCapture',
  'onMoveShouldSetResponderCapture',
  'onResponderStart',
  'onResponderEnd',
  'onResponderReject',
])

const RN_ONLY_STYLE_KEYS = new Set([
  'shadowColor',
  'shadowOffset',
  'shadowOpacity',
  'shadowRadius',
  'elevation',
])

const VALID_CSS_POINTER_EVENTS = new Set(['auto', 'none'])

function hyphenateDataKey(key) {
  return key.replace(/[A-Z]/g, (ch) => `-${ch.toLowerCase()}`)
}

function expandRnStyleProps(source, target) {
  for (const key in source) {
    const val = source[key]
    if (val === undefined) continue
    if (RN_ONLY_STYLE_KEYS.has(key)) continue
    if (key === 'transform' && Array.isArray(val)) continue
    if (key === 'pointerEvents' && (val === 'box-none' || val === 'box-only')) continue
    switch (key) {
      case 'paddingHorizontal':
        target.paddingLeft = val
        target.paddingRight = val
        break
      case 'paddingVertical':
        target.paddingTop = val
        target.paddingBottom = val
        break
      case 'marginHorizontal':
        target.marginLeft = val
        target.marginRight = val
        break
      case 'marginVertical':
        target.marginTop = val
        target.marginBottom = val
        break
      case 'paddingStart':
        target.paddingInlineStart = val
        break
      case 'paddingEnd':
        target.paddingInlineEnd = val
        break
      case 'marginStart':
        target.marginInlineStart = val
        break
      case 'marginEnd':
        target.marginInlineEnd = val
        break
      default:
        target[key] = val
        break
    }
  }
}

function flattenWebScopeStyle(style) {
  const out = { display: 'flex', flexDirection: 'column' }
  const extractedClasses = []

  const visit = (item) => {
    if (item == null || item === false || typeof item !== 'object') return
    if (Array.isArray(item)) {
      for (const child of item) visit(child)
      return
    }
    if (item.$$css === true) {
      for (const key in item) {
        if (key === '$$css') continue
        const cls = item[key]
        if (typeof cls === 'string' && cls.length > 0) {
          extractedClasses.push(cls)
        }
      }
      return
    }
    expandRnStyleProps(item, out)
  }

  visit(style)
  return { style: out, extractedClasses }
}

function useIsomorphicLayoutEffect(effect, deps) {
  if (typeof globalThis.document !== 'undefined') {
    useLayoutEffect(effect, deps)
  } else {
    useEffect(effect, deps)
  }
}

/**
 * Web `<CSSScope>`: exposes a flex-column DOM `<div>` (`display: 'flex', flexDirection: 'column'`
 * unless overridden by `style`) as the scoped DOM element for descendant `useCSSVariable(name)`
 * calls, mapping safe React Native props (`testID`, `nativeID`, `accessibilityLabel`,
 * `accessibilityRole`, `accessibilityState`, `pointerEvents`, `dataSet`, RN spacing shorthands)
 * and stripping React Native-only props that would trigger React DOM warnings.
 */
export const CSSScope = forwardRef(function CSSScope(rawProps, ref) {
  const {
    children,
    style,
    testID,
    nativeID,
    accessibilityLabel,
    accessibilityRole,
    accessibilityState,
    pointerEvents,
    dataSet,
    ...restProps
  } = rawProps

  const parent = useContext(WebScopeContext)
  const entryRef = useRef(null)
  if (entryRef.current === null) {
    entryRef.current = { target: undefined, parent, listeners: new Set() }
  } else {
    entryRef.current.parent = parent
  }
  const entry = entryRef.current

  const userRef = useRef(ref)
  userRef.current = ref
  const elRef = useRef(null)
  const appliedRef = useRef(undefined)
  const userCleanupRef = useRef(undefined)

  const detachUserRef = useCallback(() => {
    const prev = appliedRef.current
    const cleanup = userCleanupRef.current
    appliedRef.current = undefined
    userCleanupRef.current = undefined
    if (cleanup !== undefined) {
      cleanup()
    } else if (typeof prev === 'function') {
      prev(null)
    } else if (prev != null) {
      prev.current = null
    }
  }, [])

  const attachUserRef = useCallback((targetRef, node) => {
    appliedRef.current = targetRef
    if (typeof targetRef === 'function') {
      const ret = targetRef(node)
      userCleanupRef.current = typeof ret === 'function' ? ret : undefined
    } else if (targetRef != null) {
      targetRef.current = node
    }
  }, [])

  useIsomorphicLayoutEffect(() => {
    const node = elRef.current
    if (node !== null && appliedRef.current !== ref) {
      detachUserRef()
      attachUserRef(ref, node)
    }
  }, [ref, detachUserRef, attachUserRef])

  const mergedRef = useCallback(
    (node) => {
      const unmount = () => {
        elRef.current = null
        detachUserRef()
        if (entry.target !== undefined) {
          entry.target = undefined
          for (const listener of [...entry.listeners]) listener()
        }
      }
      if (node === null) {
        unmount()
        return
      }
      elRef.current = node
      const changed = entry.target !== node
      entry.target = node
      attachUserRef(userRef.current, node)
      if (changed) {
        for (const listener of [...entry.listeners]) listener()
      }
      return unmount
    },
    [entry, attachUserRef, detachUserRef],
  )

  const divProps = { ref: mergedRef }
  for (const key in restProps) {
    if (RN_ONLY_STRIPPED_PROPS.has(key)) continue
    divProps[key] = restProps[key]
  }

  if (testID !== undefined && divProps['data-testid'] === undefined) {
    divProps['data-testid'] = testID
  }
  if (nativeID !== undefined && divProps.id === undefined) {
    divProps.id = nativeID
  }
  if (accessibilityLabel !== undefined && divProps['aria-label'] === undefined) {
    divProps['aria-label'] = accessibilityLabel
  }
  if (accessibilityRole !== undefined && divProps.role === undefined) {
    divProps.role = accessibilityRole === 'none' ? 'presentation' : accessibilityRole
  }
  if (accessibilityState && typeof accessibilityState === 'object') {
    if (accessibilityState.disabled !== undefined && divProps['aria-disabled'] === undefined) {
      divProps['aria-disabled'] = accessibilityState.disabled
    }
    if (accessibilityState.selected !== undefined && divProps['aria-selected'] === undefined) {
      divProps['aria-selected'] = accessibilityState.selected
    }
    if (accessibilityState.checked !== undefined && divProps['aria-checked'] === undefined) {
      divProps['aria-checked'] = accessibilityState.checked
    }
    if (accessibilityState.busy !== undefined && divProps['aria-busy'] === undefined) {
      divProps['aria-busy'] = accessibilityState.busy
    }
    if (accessibilityState.expanded !== undefined && divProps['aria-expanded'] === undefined) {
      divProps['aria-expanded'] = accessibilityState.expanded
    }
  }
  if (dataSet && typeof dataSet === 'object') {
    for (const key in dataSet) {
      const value = dataSet[key]
      if (value == null) continue
      const attr = `data-${hyphenateDataKey(key)}`
      if (divProps[attr] === undefined) {
        divProps[attr] = value
      }
    }
  }

  const { style: resolvedStyle, extractedClasses } = flattenWebScopeStyle(style)
  // Only valid CSS values (`'auto' | 'none'`) are forwarded to DOM `style.pointerEvents`;
  // React Native-only values (`'box-none' | 'box-only'`) are omitted rather than emitting invalid CSS.
  if (
    typeof pointerEvents === 'string' &&
    VALID_CSS_POINTER_EVENTS.has(pointerEvents) &&
    resolvedStyle.pointerEvents === undefined
  ) {
    resolvedStyle.pointerEvents = pointerEvents
  }
  divProps.style = resolvedStyle

  if (extractedClasses.length > 0 && (divProps.className === undefined || divProps.className === '')) {
    divProps.className = extractedClasses.join(' ')
  }

  return createElement(
    WebScopeContext.Provider,
    { value: entry },
    createElement('div', divProps, children),
  )
})
CSSScope.displayName = 'CSSScope'

// ---------------------------------------------------------------------------
// `useCSSVariable` & `useColorScheme`
// ---------------------------------------------------------------------------

function observeElementAttributes(el, cb) {
  if (el === undefined) return () => {}
  const Observer = getMutationObserverCtor()
  if (Observer === undefined) return () => {}
  try {
    const obs = new Observer(cb)
    obs.observe(el, { attributes: true })
    return () => obs.disconnect()
  } catch {
    return () => {}
  }
}

const getServerUndefined = () => undefined
const getServerColorScheme = () =>
  colorSchemePreference === 'system' ? 'light' : colorSchemePreference

/**
 * Reactive hook reading a computed CSS custom property via `getComputedStyle` + `MutationObserver`
 * / `matchMedia` / `resize`. Returns `undefined` during SSR.
 */
export function useCSSVariable(name, target) {
  const hasTarget = arguments.length >= 2 && target !== undefined
  const scope = useContext(WebScopeContext)
  const [, forceUpdate] = useReducer((n) => n + 1, 0)
  const bindingRef = useRef({
    el: undefined,
    unsub: undefined,
    onStoreChange: undefined,
  })
  const scopeSubscribedRef = useRef(false)

  const subscribe = useCallback(
    (onStoreChange) => {
      if (hasTarget) {
        const binding = bindingRef.current
        binding.onStoreChange = onStoreChange
        const el = unwrapDomElement(target)
        binding.el = el
        const unsubRoot = subscribeCSSValues(onStoreChange)
        const unsubEl = observeElementAttributes(el, onStoreChange)
        binding.unsub = () => {
          unsubEl()
          unsubRoot()
        }
        return () => {
          binding.unsub?.()
          binding.unsub = undefined
          binding.el = undefined
          binding.onStoreChange = undefined
        }
      }
      if (scope !== undefined) {
        scopeSubscribedRef.current = true
        const unsubRoot = subscribeCSSValues(onStoreChange)
        let boundEl = resolveWebScopeTarget(scope)
        let unsubEl = observeElementAttributes(boundEl, onStoreChange)

        const sync = () => {
          const nextEl = resolveWebScopeTarget(scope)
          if (nextEl === boundEl) return
          unsubEl()
          boundEl = nextEl
          unsubEl = observeElementAttributes(boundEl, onStoreChange)
          onStoreChange()
        }

        const entries = []
        for (let cur = scope; cur !== undefined; cur = cur.parent) {
          cur.listeners.add(sync)
          entries.push(cur)
        }
        return () => {
          scopeSubscribedRef.current = false
          unsubEl()
          unsubRoot()
          for (const entry of entries) entry.listeners.delete(sync)
        }
      }
      return subscribeCSSValues(onStoreChange)
    },
    [hasTarget, target, scope, name],
  )

  const getSnapshot = useCallback(() => {
    if (hasTarget) {
      return getCSSVariable(name, target)
    }
    if (scope !== undefined) {
      const scopeEl = resolveWebScopeTarget(scope)
      return scopeEl === undefined ? getCSSVariable(name) : getCSSVariable(name, scopeEl)
    }
    return getCSSVariable(name)
  }, [hasTarget, target, scope, name])

  const value = useSyncExternalStore(subscribe, getSnapshot, getServerUndefined)
  const committedRef = useRef(value)

  useIsomorphicLayoutEffect(() => {
    committedRef.current = value
    if (hasTarget || scope === undefined) return
    const onScopeLayout = () => {
      if (scopeSubscribedRef.current) return
      if (!Object.is(getSnapshot(), committedRef.current)) {
        forceUpdate()
      }
    }
    const entries = []
    for (let cur = scope; cur !== undefined; cur = cur.parent) {
      cur.listeners.add(onScopeLayout)
      entries.push(cur)
    }
    if (!scopeSubscribedRef.current && !Object.is(getSnapshot(), value)) {
      forceUpdate()
    }
    return () => {
      for (const entry of entries) entry.listeners.delete(onScopeLayout)
    }
  }, [hasTarget, scope, getSnapshot])

  useIsomorphicLayoutEffect(() => {
    committedRef.current = value
    if (!hasTarget) return
    const binding = bindingRef.current
    const nextEl = unwrapDomElement(target)
    if (binding.onStoreChange === undefined) {
      if (nextEl !== undefined && !Object.is(getSnapshot(), value)) {
        forceUpdate()
      }
      return
    }
    if (nextEl === binding.el) return
    binding.unsub?.()
    binding.el = nextEl
    const onStoreChange = binding.onStoreChange
    const unsubRoot = subscribeCSSValues(onStoreChange)
    const unsubEl = observeElementAttributes(nextEl, onStoreChange)
    binding.unsub = () => {
      unsubEl()
      unsubRoot()
    }
    onStoreChange()
  })

  return value
}

let colorSchemePreference = 'system'
let colorSchemePreferenceExplicit = false
let appliedInlineColorScheme = false
const colorSchemeListeners = new Set()

function getEffectiveColorSchemePreference() {
  if (colorSchemePreferenceExplicit) return colorSchemePreference
  const attr = getDomDocumentElement()?.getAttribute?.('data-color-scheme')
  if (attr === 'light' || attr === 'dark') return attr
  return colorSchemePreference
}

/**
 * Overrides the active color scheme (`'light'` or `'dark'`) or returns to following the system
 * preference (`'system'`). Updates `document.documentElement.style.colorScheme`,
 * `data-color-scheme`, `useColorScheme()`, and `subscribeCSSValues()` listeners. Client-side call;
 * SSR-safe as a no-op on DOM writes.
 */
export function setColorScheme(preference) {
  if (preference !== 'light' && preference !== 'dark' && preference !== 'system') {
    throw new TypeError(
      `[@nucss/rn-lite] setColorScheme expects 'light', 'dark', or 'system' (received ${String(preference)}).`,
    )
  }
  const docEl = getDomDocumentElement()
  const hasStaleDomAttr =
    preference === 'system' &&
    docEl !== undefined &&
    (typeof docEl.hasAttribute === 'function'
      ? docEl.hasAttribute('data-color-scheme')
      : docEl.getAttribute?.('data-color-scheme') != null)
  if (colorSchemePreferenceExplicit && preference === colorSchemePreference && !hasStaleDomAttr) {
    return
  }
  const prevEffective = getEffectiveColorSchemePreference()
  if (!colorSchemePreferenceExplicit && preference === 'system' && prevEffective === 'system' && !hasStaleDomAttr) {
    colorSchemePreferenceExplicit = true
    return
  }
  colorSchemePreference = preference
  colorSchemePreferenceExplicit = true
  if (docEl !== undefined) {
    if (preference === 'system') {
      if (appliedInlineColorScheme && docEl.style) {
        if (typeof docEl.style.removeProperty === 'function') {
          docEl.style.removeProperty('color-scheme')
        } else {
          docEl.style.colorScheme = ''
        }
      }
      appliedInlineColorScheme = false
      if (typeof docEl.removeAttribute === 'function') {
        docEl.removeAttribute('data-color-scheme')
      }
    } else {
      if (docEl.style) {
        if (typeof docEl.style.setProperty === 'function') {
          docEl.style.setProperty('color-scheme', preference)
        } else {
          docEl.style.colorScheme = preference
        }
        appliedInlineColorScheme = true
      }
      if (typeof docEl.setAttribute === 'function') {
        docEl.setAttribute('data-color-scheme', preference)
      }
    }
  } else if (preference === 'system') {
    appliedInlineColorScheme = false
  }
  for (const listener of [...colorSchemeListeners]) listener()
  notifyRootListeners()
}

/** Returns the active color scheme preference (`'light' | 'dark' | 'system'`). */
export function getColorSchemePreference() {
  return getEffectiveColorSchemePreference()
}

function getColorSchemeSnapshot() {
  const effective = getEffectiveColorSchemePreference()
  if (effective !== 'system') return effective
  return getDomWindow()?.matchMedia?.('(prefers-color-scheme: dark)')?.matches ? 'dark' : 'light'
}

function subscribeColorScheme(onStoreChange) {
  colorSchemeListeners.add(onStoreChange)
  const mql = getDomWindow()?.matchMedia?.('(prefers-color-scheme: dark)')
  const detachMedia = mql != null ? attachMediaChange(mql, onStoreChange) : undefined
  return () => {
    colorSchemeListeners.delete(onStoreChange)
    detachMedia?.()
  }
}

/**
 * Returns `'light'` or `'dark'` (reflecting any active `setColorScheme()` override, else
 * `window.matchMedia('(prefers-color-scheme: dark)')`). During SSR returns the active override
 * or `'light'`.
 */
export function useColorScheme() {
  return useSyncExternalStore(subscribeColorScheme, getColorSchemeSnapshot, getServerColorScheme)
}

export const MOTION_EVENT_PROP_KEYS = Object.freeze([
  'onTransitionRun',
  'onTransitionStart',
  'onTransitionEnd',
  'onTransitionCancel',
  'onAnimationStart',
  'onAnimationIteration',
  'onAnimationEnd',
  'onAnimationCancel',
])

export const NucMotionEventKind = Object.freeze({
  None: 0,
  TransitionRun: 1 << 0,
  TransitionStart: 1 << 1,
  TransitionEnd: 1 << 2,
  TransitionCancel: 1 << 3,
  AnimationStart: 1 << 4,
  AnimationIteration: 1 << 5,
  AnimationEnd: 1 << 6,
  AnimationCancel: 1 << 7,
})

/** No-op on Web (browsers run native CSS transitions and `@keyframes` directly). */
export function resetMotion() {
  return false
}
