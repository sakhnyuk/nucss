// `@nucss/rn-lite` under Jest (`@nucss/rn-lite/jest`): the public API with nothing drawn. State that an app reads
// back is kept in memory: `documentElement.classList`, `documentElement.style` custom properties (read by
// `getCSSVariable` and `useCSSVariable` without a target), and the color scheme from React Native's `Appearance`.
const React = require('react')

const listeners = new Set()
const notify = () => {
  for (const listener of [...listeners]) listener()
}

const classes = new Set()
const rootVars = new Map()

const documentElement = {
  classList: {
    add: (...names) => {
      for (const n of names) classes.add(n)
      notify()
    },
    remove: (...names) => {
      for (const n of names) classes.delete(n)
      notify()
    },
    toggle: (name, force) => {
      const on = force === undefined ? !classes.has(name) : Boolean(force)
      if (on) classes.add(name)
      else classes.delete(name)
      notify()
      return on
    },
    contains: (name) => classes.has(name),
    get value() {
      return [...classes].join(' ')
    },
  },
  style: {
    setProperty: (name, value) => {
      if (value === null || value === undefined || value === '') rootVars.delete(name)
      else rootVars.set(name, String(value))
      notify()
    },
    removeProperty: (name) => {
      const prev = rootVars.get(name) ?? ''
      rootVars.delete(name)
      notify()
      return prev
    },
    getPropertyValue: (name) => rootVars.get(name) ?? '',
  },
  setAttribute: () => {},
  removeAttribute: () => {},
  getAttribute: () => null,
}

function subscribeCSSValues(listener) {
  listeners.add(listener)
  return () => listeners.delete(listener)
}

function getCSSVariable(name) {
  return rootVars.get(name)
}

function useCSSVariable(name) {
  return React.useSyncExternalStore(subscribeCSSValues, () => getCSSVariable(name), () => getCSSVariable(name))
}

function useColorScheme() {
  const scheme = require('react-native').useColorScheme?.()
  return scheme === 'dark' ? 'dark' : 'light'
}

const CSSScope = React.forwardRef(function CSSScope({ children, ...props }, ref) {
  const { View } = require('react-native')
  return React.createElement(View, { ...props, ref }, children)
})

function withCss(Component) {
  const Wrapped = React.forwardRef((props, ref) => React.createElement(Component, { ...props, ref }))
  Wrapped.displayName = `withCss(${Component.displayName || Component.name || 'Component'})`
  return Wrapped
}

const NUC_RECORD_SEP = '\x1e'
const NUC_ENTRY_SEP = '\x1f'

function encodeFlatMap(entries) {
  return Object.entries(entries)
    .filter(([, v]) => v !== undefined)
    .map(([k, v]) => `${k}${NUC_RECORD_SEP}${v}`)
    .join(NUC_ENTRY_SEP)
}

function decodeFlatMap(encoded) {
  const out = {}
  if (!encoded) return out
  for (const entry of encoded.split(NUC_ENTRY_SEP)) {
    const sep = entry.indexOf(NUC_RECORD_SEP)
    if (sep > 0) out[entry.slice(0, sep)] = entry.slice(sep + 1)
  }
  return out
}

const noop = () => {}
const no = () => false

module.exports = {
  documentElement,
  subscribeCSSValues,
  getCSSVariable,
  useCSSVariable,
  useColorScheme,
  CSSScope,
  withCss,
  setSafeAreaInsets: noop,
  connectEnvironment: no,
  disconnectEnvironment: noop,
  registerCssTarget: noop,
  flushPendingCssTargets: () => 0,
  registerStyles: no,
  registerEncodedStyles: no,
  decodeBase64: (input) => Uint8Array.from(Buffer.from(input, 'base64')),
  resetMotion: no,
  bootstrapRnLite: no,
  installRnLiteRuntime: no,
  patchViewConfig: (viewConfig) => viewConfig,
  tryGetNativeRuntime: () => undefined,
  getNativeRuntime: () => undefined,
  transformNucProps: (props) => props,
  isCustomProp: (name) => typeof name === 'string' && name.startsWith('--'),
  encodeFlatMap,
  decodeFlatMap,
  NUC_RECORD_SEP,
  NUC_ENTRY_SEP,
  NUC_RN_JSI_ABI_VERSION: 1,
  NUC_ATTRS_PROP: '__nucAttrs',
  NUC_VARS_PROP: '__nucVars',
  NUC_INLINE_FLAGS_PROP: '__nucInlineFlags',
  NUC_INLINE_KEYS_PROP: '__nucInlineKeys',
  TARGET_FLAG_SKIP_BACKGROUND_COLOR: 1 << 0,
  TARGET_FLAG_SKIP_OPACITY: 1 << 1,
  TARGET_FLAG_SKIP_STANDARD_VISUALS: 1 << 2,
  TARGET_FLAG_SKIP_LAYOUT: 1 << 3,
  TARGET_FLAG_INVALIDATE_SVG_ON_COLOR: 1 << 4,
  B1_INSTALLED_SYMBOL: Symbol.for('nucss.rnLite.b1Installed'),
  NucInlineFlag: {
    None: 0,
    ExplicitColor: 1 << 0,
    HasInlineStyle: 1 << 1,
    HasDisabledProp: 1 << 2,
    Disabled: 1 << 3,
    Inert: 1 << 4,
    Checked: 1 << 5,
    Invalid: 1 << 6,
    HasChangeHandler: 1 << 7,
    PristinePureHostProps: 1 << 8,
    PristineDefaultTextProps: 1 << 9,
    PristineTextSigShift: 10,
    DerivedInlineKeys: 1 << 16,
  },
  NucMotionEventKind: {
    None: 0,
    TransitionRun: 1 << 0,
    TransitionStart: 1 << 1,
    TransitionEnd: 1 << 2,
    TransitionCancel: 1 << 3,
    AnimationStart: 1 << 4,
    AnimationIteration: 1 << 5,
    AnimationEnd: 1 << 6,
    AnimationCancel: 1 << 7,
  },
  MOTION_EVENT_PROP_KEYS: [
    'onTransitionRun',
    'onTransitionStart',
    'onTransitionEnd',
    'onTransitionCancel',
    'onAnimationStart',
    'onAnimationIteration',
    'onAnimationEnd',
    'onAnimationCancel',
  ],
  RN_PRIVATE_INTERFACE_PATHS: [
    'react-native/react-private-interface',
    'react-native/Libraries/ReactPrivate/ReactNativePrivateInterface',
  ],
  resolveRnPrivateInterface: () => undefined,
}
