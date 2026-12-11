// Automatic reactive environment bindings for `@nucss/rn-lite`:
// Appearance (colorScheme), Dimensions (window width/height/scale/fontScale),
// I18nManager.isRTL (default :root dir), AccessibilityInfo (prefers-reduced-motion),
// and JS-synced Safe Area insets.
//
// Preserves the B2 Node.js import invariant: zero static value imports of `'react-native'`.
import { applyDefaultEnvironmentDir, documentElement } from './document.ts'
import {
  getNucssPackageName,
  notifyJsRootValuesChanged,
  tryGetNativeRuntime,
  type NucRnEnvironment,
  type NucRnRuntime,
} from './nativeRuntime.ts'

declare const require: ((id: string) => unknown) | undefined

export type ColorSchemeName = 'light' | 'dark'
export type ColorSchemePreference = 'light' | 'dark' | 'system'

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
    setColorScheme?: (
      colorScheme: 'light' | 'dark' | 'unspecified' | 'auto' | null | undefined,
    ) => void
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
  AppState?: {
    addEventListener?: (
      type: 'change',
      handler: (state: string) => void,
    ) => EventSubscriptionLike | undefined
  }
}

export interface RnModuleLike extends EnvironmentHost {
  View?: unknown
  unstable_TextAncestorContext?: unknown
  findNodeHandle?: (componentOrHandle: unknown) => number | null
}

const ENV_STATE_SYMBOL = Symbol.for('nucss.rnLite.environment')
const DEFAULT_SYSTEM_RECONCILE_MS = 250

interface EnvironmentState {
  connected: boolean
  connectGeneration: number
  subscriptions: EventSubscriptionLike[]
  env: NucRnEnvironment
  envPushed: boolean
  colorSchemePreference: ColorSchemePreference
  systemColorScheme: ColorSchemeName
  systemColorSchemeKnown: boolean
  pendingOverrideEchoes: ColorSchemeName[]
  systemReconcileTimer: ReturnType<typeof setTimeout> | undefined
  systemReconcileDelayMs: number
  reducedMotion: boolean
  reducedMotionPushed: boolean
  safeArea: SafeAreaInsets
  safeAreaSet: boolean
  customHost: EnvironmentHost | undefined
  activeHost: EnvironmentHost | undefined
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
    colorSchemePreference: 'system',
    systemColorScheme: 'light',
    systemColorSchemeKnown: false,
    pendingOverrideEchoes: [],
    systemReconcileTimer: undefined,
    systemReconcileDelayMs: DEFAULT_SYSTEM_RECONCILE_MS,
    reducedMotion: false,
    reducedMotionPushed: false,
    safeArea: { top: 0, right: 0, bottom: 0, left: 0 },
    safeAreaSet: false,
    customHost: undefined,
    activeHost: undefined,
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

function readInitialEnvironment(
  host: EnvironmentHost,
  prev: NucRnEnvironment,
  state: EnvironmentState,
): NucRnEnvironment {
  const win = host.Dimensions?.get?.('window')
  const rawScheme = host.Appearance?.getColorScheme?.()
  if (rawScheme !== undefined) {
    state.systemColorScheme = normalizeColorScheme(rawScheme)
    state.systemColorSchemeKnown = true
  }
  const effectiveScheme =
    state.colorSchemePreference !== 'system'
      ? state.colorSchemePreference
      : rawScheme !== undefined
        ? normalizeColorScheme(rawScheme)
        : prev.colorScheme
  return {
    width: finiteOr(win?.width, prev.width),
    height: finiteOr(win?.height, prev.height),
    scale: finiteOr(win?.scale, prev.scale),
    fontScale: finiteOr(win?.fontScale, prev.fontScale),
    colorScheme: effectiveScheme,
  }
}

const MAX_PENDING_OVERRIDE_ECHOES = 16

function clearSystemReconcileTimer(state: EnvironmentState): void {
  if (state.systemReconcileTimer !== undefined) {
    clearTimeout(state.systemReconcileTimer)
    state.systemReconcileTimer = undefined
  }
}

function reconcileSystemColorScheme(state: EnvironmentState): void {
  if (state.colorSchemePreference !== 'system') return
  const raw = state.activeHost?.Appearance?.getColorScheme?.()
  if (raw === undefined) return
  const actual = normalizeColorScheme(raw)
  state.systemColorScheme = actual
  state.systemColorSchemeKnown = true
  if (actual !== state.env.colorScheme) {
    pushEnvironment(state, { ...state.env, colorScheme: actual })
  }
}

function applyNativeAppearanceOverride(
  state: EnvironmentState,
  host: EnvironmentHost | undefined,
  scheme: ColorSchemeName,
): void {
  const setNative = host?.Appearance?.setColorScheme
  if (typeof setNative !== 'function') return
  if (state.pendingOverrideEchoes.length >= MAX_PENDING_OVERRIDE_ECHOES) {
    state.pendingOverrideEchoes.shift()
  }
  state.pendingOverrideEchoes.push(scheme)
  setNative(scheme)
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
  state.activeHost = resolvedHost

  const initialEnv = readInitialEnvironment(resolvedHost, state.env, state)
  pushEnvironment(state, initialEnv, true)

  if (resolvedHost.I18nManager?.isRTL === true) {
    applyDefaultEnvironmentDir(true)
  }

  const appearanceSub = resolvedHost.Appearance?.addChangeListener?.(({ colorScheme }) => {
    const nextScheme = normalizeColorScheme(colorScheme)
    // Ignore echoes triggered by our own `Appearance.setColorScheme(...)` calls so they never
    // overwrite the true underlying `systemColorScheme`.
    const echoIdx = state.pendingOverrideEchoes.indexOf(nextScheme)
    if (echoIdx !== -1) {
      state.pendingOverrideEchoes.splice(0, echoIdx + 1)
      return
    }
    // A genuine native appearance event supersedes any pending post-reset reconcile timer.
    clearSystemReconcileTimer(state)
    state.systemColorScheme = nextScheme
    state.systemColorSchemeKnown = true
    if (state.colorSchemePreference !== 'system') return
    if (nextScheme === state.env.colorScheme) return
    pushEnvironment(state, { ...state.env, colorScheme: nextScheme })
  })
  if (appearanceSub !== undefined) {
    state.subscriptions.push(appearanceSub)
  }

  // If `setColorScheme('light' | 'dark')` was called before `connectEnvironment()`, propagate the
  // override to React Native's `Appearance` now that we have read the true initial OS scheme and
  // attached the echo-aware change listener.
  if (state.colorSchemePreference !== 'system') {
    applyNativeAppearanceOverride(state, resolvedHost, state.colorSchemePreference)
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

  const appStateSub = resolvedHost.AppState?.addEventListener?.('change', (nextState: string) => {
    if (nextState === 'active') {
      reconcileSystemColorScheme(state)
    }
  })
  if (appStateSub !== undefined) {
    state.subscriptions.push(appStateSub)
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
  state.activeHost = undefined
  state.pendingOverrideEchoes = []
  clearSystemReconcileTimer(state)
}

/**
 * Overrides the active color scheme (`'light'` or `'dark'`) or returns to following the system
 * preference (`'system'`).
 *
 * Updates CSS `prefers-color-scheme`, `dark:`, `light-dark()`, `useColorScheme()`, native
 * `Appearance` chrome, and `documentElement`'s `data-color-scheme` attribute synchronously.
 */
export function setColorScheme(preference: ColorSchemePreference): void {
  if (preference !== 'light' && preference !== 'dark' && preference !== 'system') {
    throw new TypeError(
      `[${getNucssPackageName()}] setColorScheme expects 'light', 'dark', or 'system' (received ${String(preference)}).`,
    )
  }

  const state = getState()
  const prevPreference = state.colorSchemePreference
  state.colorSchemePreference = preference
  clearSystemReconcileTimer(state)

  if (preference === 'system') {
    state.pendingOverrideEchoes.length = 0
    documentElement.removeAttribute('data-color-scheme')
    const host = state.activeHost
    // Call `Appearance.setColorScheme('unspecified')` unconditionally when a host is connected so
    // calling `setColorScheme('system')` after a JS reload clears any persisted native override.
    // RN 0.88+ `NativeAppearance.setColorScheme` accepts `'unspecified'` (non-null String) on
    // iOS and Android; RN 0.82–0.87 also passes `'unspecified'` directly to native.
    host?.Appearance?.setColorScheme?.('unspecified')
    let nextScheme: ColorSchemeName
    if (state.systemColorSchemeKnown) {
      nextScheme = state.systemColorScheme
    } else {
      const raw = host?.Appearance?.getColorScheme?.()
      nextScheme = raw !== undefined ? normalizeColorScheme(raw) : state.systemColorScheme
    }
    pushEnvironment(state, { ...state.env, colorScheme: nextScheme })

    // Native `Appearance.setColorScheme('unspecified')` runs asynchronously on the UI/main thread
    // and emits no change event when the OS switched to the same scheme as the previous override
    // while overridden (or when clearing a persisted native override after JS reload). Wait past
    // the normal native event window (250 ms) before re-reading `Appearance.getColorScheme()`;
    // any non-echo `appearanceChanged` cancels this timer so normal resets never flash back.
    if (
      host?.Appearance?.getColorScheme !== undefined &&
      typeof setTimeout === 'function'
    ) {
      const gen = state.connectGeneration
      state.systemReconcileTimer = setTimeout(() => {
        state.systemReconcileTimer = undefined
        if (!state.connected || state.connectGeneration !== gen) return
        reconcileSystemColorScheme(state)
      }, state.systemReconcileDelayMs)
    }
    return
  }

  documentElement.setAttribute('data-color-scheme', preference)
  if (prevPreference !== preference) {
    applyNativeAppearanceOverride(state, state.activeHost, preference)
  }
  pushEnvironment(state, { ...state.env, colorScheme: preference })
}

/** Returns the active color scheme preference (`'light' | 'dark' | 'system'`). */
export function getColorSchemePreference(): ColorSchemePreference {
  return getState().colorSchemePreference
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
  if (state.connected || state.envPushed || state.colorSchemePreference !== 'system') {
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

/** Overrides the post-reset system color scheme reconcile delay (for tests). */
export function setSystemReconcileDelayForTests(delayMs: number): void {
  getState().systemReconcileDelayMs = delayMs
}

/** Disconnects listeners and resets all cached environment state (for tests). */
export function resetEnvironmentForTests(): void {
  disconnectEnvironment()
  const g = globalThis as Record<symbol, EnvironmentState | undefined>
  g[ENV_STATE_SYMBOL] = createInitialState()
}
