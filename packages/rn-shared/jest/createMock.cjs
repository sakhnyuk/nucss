// Shared in-memory Jest mock factory for `@nucss/rn-lite` and `@nucss/rn` (CommonJS).
const React = require('react')

function createNucssJestMock({ packageName = '@nucss/rn-lite', extraExports = {}, omitExports = [] } = {}) {
  const listeners = new Set()
  const notify = () => {
    for (const listener of [...listeners]) listener()
  }

  const classes = new Set()
  const attributes = new Map()
  const rootVars = new Map()
  let colorSchemePreference = 'system'

  const documentElement = {
    classList: {
      add: (...names) => {
        for (const n of names) {
          if (n) classes.add(n)
        }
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
      replace: (name, next) => {
        if (!classes.has(name)) return false
        classes.delete(name)
        if (next) classes.add(next)
        notify()
        return true
      },
      contains: (name) => classes.has(name),
      item: (index) => [...classes][index] ?? null,
      get length() {
        return classes.size
      },
      get value() {
        return [...classes].join(' ')
      },
      toString() {
        return [...classes].join(' ')
      },
    },
    get className() {
      return [...classes].join(' ')
    },
    set className(value) {
      classes.clear()
      for (const token of String(value ?? '').split(/\s+/)) {
        if (token) classes.add(token)
      }
      notify()
    },
    get dir() {
      const raw = attributes.get('dir')
      if (raw === undefined) return ''
      const lower = raw.toLowerCase()
      return lower === 'ltr' || lower === 'rtl' || lower === 'auto' ? lower : ''
    },
    set dir(value) {
      attributes.set('dir', String(value ?? ''))
      notify()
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
    setAttribute: (name, value) => {
      attributes.set(String(name), String(value))
      notify()
    },
    removeAttribute: (name) => {
      if (attributes.delete(String(name))) notify()
    },
    getAttribute: (name) => attributes.get(String(name)) ?? null,
    hasAttribute: (name) => attributes.has(String(name)),
    toggleAttribute: (name, force) => {
      const key = String(name)
      const on = force === undefined ? !attributes.has(key) : Boolean(force)
      if (on) attributes.set(key, '')
      else attributes.delete(key)
      notify()
      return on
    },
  }

  function subscribeCSSValues(listener) {
    listeners.add(listener)
    return () => listeners.delete(listener)
  }

  function getCSSVariable(name) {
    return rootVars.get(name)
  }

  function useCSSVariable(name) {
    return React.useSyncExternalStore(
      subscribeCSSValues,
      () => getCSSVariable(name),
      () => getCSSVariable(name),
    )
  }

  function setColorScheme(preference) {
    if (preference !== 'light' && preference !== 'dark' && preference !== 'system') {
      throw new TypeError(
        `[${packageName}] setColorScheme expects 'light', 'dark', or 'system' (received ${String(preference)}).`,
      )
    }
    const prev = colorSchemePreference
    colorSchemePreference = preference
    if (preference === 'system') {
      documentElement.removeAttribute('data-color-scheme')
    } else {
      documentElement.setAttribute('data-color-scheme', preference)
    }
    if (prev !== preference) {
      notify()
    }
  }

  function getColorSchemePreference() {
    return colorSchemePreference
  }

  let cachedRnModule
  let rnModuleLoaded = false

  function getReactNative() {
    if (!rnModuleLoaded) {
      rnModuleLoaded = true
      try {
        cachedRnModule = require('react-native')
      } catch {
        cachedRnModule = undefined
      }
    }
    return cachedRnModule
  }

  function useColorScheme() {
    const rn = getReactNative()
    const rnScheme =
      typeof rn?.useColorScheme === 'function'
        ? rn.useColorScheme()
        : rn?.Appearance?.getColorScheme?.()
    const pref = React.useSyncExternalStore(
      subscribeCSSValues,
      getColorSchemePreference,
      getColorSchemePreference,
    )
    if (pref !== 'system') return pref
    return rnScheme === 'dark' ? 'dark' : 'light'
  }

  const CSSScope = React.forwardRef(function CSSScope({ children, ...props }, ref) {
    const rn = getReactNative()
    const Host = rn?.View ?? 'View'
    return React.createElement(Host, { ...props, ref }, children)
  })
  CSSScope.displayName = 'CSSScope'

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

  const base = {
    documentElement,
    subscribeCSSValues,
    getCSSVariable,
    useCSSVariable,
    useColorScheme,
    setColorScheme,
    getColorSchemePreference,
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
    ...extraExports,
  }

  for (const key of omitExports) {
    delete base[key]
  }
  return base
}

module.exports = { createNucssJestMock }
