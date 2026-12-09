// Automatic reactive environment bindings for `@nucss/rn-lite`:
// Appearance (colorScheme), Dimensions (window width/height/scale/fontScale),
// I18nManager.isRTL (default :root dir), AccessibilityInfo (prefers-reduced-motion),
// and JS-synced Safe Area insets.
//
// Preserves the B2 Node.js import invariant: zero static value imports of `'react-native'`.
import { applyDefaultEnvironmentDir } from './document.ts'
import {
  notifyJsRootValuesChanged,
  tryGetNativeRuntime,
  type NucRnEnvironment,
  type NucRnRuntime,
} from './nativeRuntime.ts'

declare const require: ((id: string) => unknown) | undefined

export type ColorSchemeName = 'light' | 'dark'

export interface SafeAreaInsets {
  top: number
  right: number
  bottom: number
  left: number
}

export interface EventSubscriptionLike {
  remove(): void
}

export interface WindowMetricsLike {
  width: number
  height: number
  scale: number
  fontScale: number
}

export interface EnvironmentHost {
  Appearance?: {
    getColorScheme?: () => string | null | undefined
    addChangeListener?: (
      listener: (preferences: { colorScheme?: string | null }) => void,
    ) => EventSubscriptionLike | undefined
  }
  Dimensions?: {
    get?: (dim: 'window' | 'screen') => WindowMetricsLike | undefined
    addEventListener?: (
      type: 'change',
      handler: (dims: { window: WindowMetricsLike; screen?: WindowMetricsLike }) => void,
    ) => EventSubscriptionLike | undefined
  }
  I18nManager?: {
    isRTL?: boolean
  }
  AccessibilityInfo?: {
    isReduceMotionEnabled?: () => Promise<boolean>
    addEventListener?: (
      eventName: 'reduceMotionChanged',
      handler: (enabled: boolean) => void,
    ) => EventSubscriptionLike | undefined
  }
}

export interface RnModuleLike extends EnvironmentHost {
  View?: unknown
  findNodeHandle?: (componentOrHandle: unknown) => number | null
}

const ENV_STATE_SYMBOL = Symbol.for('nucss.rnLite.environment')

interface EnvironmentState {
  connected: boolean
  connectGeneration: number
  subscriptions: EventSubscriptionLike[]
  env: NucRnEnvironment
  envPushed: boolean
  reducedMotion: boolean
  reducedMotionPushed: boolean
  safeArea: SafeAreaInsets
  safeAreaSet: boolean
  customHost: EnvironmentHost | undefined
}

function createInitialState(): EnvironmentState {
  return {
    connected: false,
    connectGeneration: 0,
    subscriptions: [],
    env: {
      width: 390,
      height: 844,
      scale: 1,
      fontScale: 1,
      colorScheme: 'light',
    },
    envPushed: false,
    reducedMotion: false,
    reducedMotionPushed: false,
    safeArea: { top: 0, right: 0, bottom: 0, left: 0 },
    safeAreaSet: false,
    customHost: undefined,
  }
}

function getState(): EnvironmentState {
  const g = globalThis as Record<symbol, EnvironmentState | undefined>
  let state = g[ENV_STATE_SYMBOL]
  if (state === undefined) {
    state = createInitialState()
    g[ENV_STATE_SYMBOL] = state
  }
  return state
}

/**
 * Lazily loads `'react-native'` only in CommonJS/Metro runtimes (`typeof require === 'function'`).
 * Returns `undefined` in pure Node.js ESM so `import('@nucss/rn-lite')` never fails without RN.
 */
export function loadReactNative(): RnModuleLike | undefined {
  if (typeof require !== 'function') return undefined
  try {
    return require('react-native') as RnModuleLike
  } catch {
    return undefined
  }
}

function normalizeColorScheme(raw: string | null | undefined): ColorSchemeName {
  return raw === 'dark' ? 'dark' : 'light'
}

function finiteOr(value: unknown, fallback: number): number {
  return typeof value === 'number' && Number.isFinite(value) ? value : fallback
}

function sanitizeInset(value: unknown): number {
  return typeof value === 'number' && Number.isFinite(value) && value >= 0 ? value : 0
}

function envEquals(a: NucRnEnvironment, b: NucRnEnvironment): boolean {
  return (
    a.width === b.width &&
    a.height === b.height &&
    a.scale === b.scale &&
    a.fontScale === b.fontScale &&
    a.colorScheme === b.colorScheme
  )
}

function pushEnvironment(state: EnvironmentState, next: NucRnEnvironment, force = false): void {
  const changed = !envEquals(state.env, next)
  if (!changed && state.envPushed && !force) return
  state.env = next
  const runtime = tryGetNativeRuntime()
  if (runtime !== undefined) {
    runtime.setEnvironment(next)
    state.envPushed = true
  }
  if (changed) {
    notifyJsRootValuesChanged()
  }
}

function pushReducedMotion(state: EnvironmentState, enabled: boolean, force = false): void {
  const changed = state.reducedMotion !== enabled
  if (!changed && state.reducedMotionPushed && !force) return
  state.reducedMotion = enabled
  const runtime = tryGetNativeRuntime()
  if (runtime?.setAccessibility !== undefined) {
    // Pass `null` for highContrast so native iOS Increase Contrast is never clobbered.
    runtime.setAccessibility(enabled, null)
    state.reducedMotionPushed = true
  }
  if (changed) {
    notifyJsRootValuesChanged()
  }
}

function readInitialEnvironment(host: EnvironmentHost, prev: NucRnEnvironment): NucRnEnvironment {
  const win = host.Dimensions?.get?.('window')
  const scheme = host.Appearance?.getColorScheme?.()
  return {
    width: finiteOr(win?.width, prev.width),
    height: finiteOr(win?.height, prev.height),
    scale: finiteOr(win?.scale, prev.scale),
    fontScale: finiteOr(win?.fontScale, prev.fontScale),
    colorScheme: scheme !== undefined ? normalizeColorScheme(scheme) : prev.colorScheme,
  }
}

/**
 * Connects reactive listeners to React Native's `Appearance`, `Dimensions`, `I18nManager`, and
 * `AccessibilityInfo`, pushing initial and subsequent updates to `global.__nucRn`.
 *
 * Idempotent across Fast Refresh reloads; pass a custom `host` in tests to avoid global mocks.
 */
export function connectEnvironment(host?: EnvironmentHost): boolean {
  const state = getState()
  if (host !== undefined && state.connected && state.customHost !== host) {
    disconnectEnvironment()
  }
  if (state.connected) {
    // Re-push cached environment if native runtime appeared after initial connection.
    const runtime = tryGetNativeRuntime()
    if (runtime !== undefined) {
      if (!state.envPushed) {
        runtime.setEnvironment(state.env)
        state.envPushed = true
      }
      if (!state.reducedMotionPushed && runtime.setAccessibility !== undefined) {
        runtime.setAccessibility(state.reducedMotion, null)
        state.reducedMotionPushed = true
      }
      if (state.safeAreaSet) {
        const { top, right, bottom, left } = state.safeArea
        runtime.setSafeAreaInsets(top, right, bottom, left)
      }
    }
    return true
  }

  const resolvedHost = host ?? loadReactNative()
  if (resolvedHost === undefined) {
    return false
  }

  state.connected = true
  state.customHost = host

  const initialEnv = readInitialEnvironment(resolvedHost, state.env)
  pushEnvironment(state, initialEnv, true)

  if (resolvedHost.I18nManager?.isRTL === true) {
    applyDefaultEnvironmentDir(true)
  }

  const appearanceSub = resolvedHost.Appearance?.addChangeListener?.(({ colorScheme }) => {
    const nextScheme = normalizeColorScheme(colorScheme)
    if (nextScheme === state.env.colorScheme) return
    pushEnvironment(state, { ...state.env, colorScheme: nextScheme })
  })
  if (appearanceSub !== undefined) {
    state.subscriptions.push(appearanceSub)
  }

  const dimensionsSub = resolvedHost.Dimensions?.addEventListener?.('change', ({ window }) => {
    if (!window) return
    const next: NucRnEnvironment = {
      width: finiteOr(window.width, state.env.width),
      height: finiteOr(window.height, state.env.height),
      scale: finiteOr(window.scale, state.env.scale),
      fontScale: finiteOr(window.fontScale, state.env.fontScale),
      colorScheme: state.env.colorScheme,
    }
    pushEnvironment(state, next)
  })
  if (dimensionsSub !== undefined) {
    state.subscriptions.push(dimensionsSub)
  }

  const reduceMotionSub = resolvedHost.AccessibilityInfo?.addEventListener?.(
    'reduceMotionChanged',
    (enabled: boolean) => {
      pushReducedMotion(state, enabled === true)
    },
  )
  if (reduceMotionSub !== undefined) {
    state.subscriptions.push(reduceMotionSub)
  }

  const connectGen = ++state.connectGeneration
  const reduceMotionPromise = resolvedHost.AccessibilityInfo?.isReduceMotionEnabled?.()
  if (reduceMotionPromise && typeof reduceMotionPromise.then === 'function') {
    reduceMotionPromise
      .then((enabled) => {
        if (!state.connected || state.connectGeneration !== connectGen) return
        pushReducedMotion(state, enabled === true, true)
      })
      .catch(() => {
        // Ignore platform errors querying reduce-motion state.
      })
  }

  if (state.safeAreaSet) {
    const { top, right, bottom, left } = state.safeArea
    tryGetNativeRuntime()?.setSafeAreaInsets(top, right, bottom, left)
  }

  return true
}

/** Lazily ensures environment listeners are attached (idempotent, safe in Node/Bun). */
export function ensureEnvironmentConnected(): void {
  const state = getState()
  if (!state.connected) {
    connectEnvironment()
  }
}

/** Disconnects all active React Native environment listeners (for tests / teardown). */
export function disconnectEnvironment(): void {
  const state = getState()
  for (const sub of state.subscriptions) {
    try {
      sub.remove()
    } catch {
      // Ignore cleanup errors during teardown.
    }
  }
  state.subscriptions = []
  state.connected = false
  state.connectGeneration++
  state.customHost = undefined
}

/**
 * Synchronizes Safe Area insets (`env(safe-area-inset-*)`) from JS (e.g. `useSafeAreaInsets()`
 * from `react-native-safe-area-context`). Native iOS and Android observers also populate these
 * insets automatically; calling this deduplicates unchanged values.
 */
export function setSafeAreaInsets(insets: SafeAreaInsets): void {
  const state = getState()
  const top = sanitizeInset(insets.top)
  const right = sanitizeInset(insets.right)
  const bottom = sanitizeInset(insets.bottom)
  const left = sanitizeInset(insets.left)

  const prev = state.safeArea
  if (
    state.safeAreaSet &&
    prev.top === top &&
    prev.right === right &&
    prev.bottom === bottom &&
    prev.left === left
  ) {
    return
  }

  state.safeArea = { top, right, bottom, left }
  state.safeAreaSet = true
  tryGetNativeRuntime()?.setSafeAreaInsets(top, right, bottom, left)
  notifyJsRootValuesChanged()
}

/** Returns the current color scheme known to the JS environment (`'light' | 'dark'`). */
export function getCurrentColorScheme(): ColorSchemeName {
  return getState().env.colorScheme
}

/** Returns a snapshot of the current environment tracked in JS (for diagnostics/tests). */
export function getCurrentEnvironment(): Readonly<NucRnEnvironment> {
  return getState().env
}

/** Flushes cached environment state to a freshly installed native runtime. */
export function flushEnvironmentToNative(runtime: NucRnRuntime | undefined = tryGetNativeRuntime()): void {
  if (runtime === undefined) return
  const state = getState()
  if (state.connected || state.envPushed) {
    runtime.setEnvironment(state.env)
    state.envPushed = true
  }
  if (state.reducedMotionPushed || state.reducedMotion) {
    runtime.setAccessibility?.(state.reducedMotion, null)
    state.reducedMotionPushed = true
  }
  if (state.safeAreaSet) {
    const { top, right, bottom, left } = state.safeArea
    runtime.setSafeAreaInsets(top, right, bottom, left)
  }
}

/** Disconnects listeners and resets all cached environment state (for tests). */
export function resetEnvironmentForTests(): void {
  disconnectEnvironment()
  const g = globalThis as Record<symbol, EnvironmentState | undefined>
  g[ENV_STATE_SYMBOL] = createInitialState()
}
