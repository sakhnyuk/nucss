import { afterEach, describe, expect, test } from 'bun:test'
import { documentElement, resetDocumentElementForTests } from '@nucss/rn-shared/native/document'
import {
  connectEnvironment,
  disconnectEnvironment,
  flushEnvironmentToNative,
  getColorSchemePreference,
  getCurrentColorScheme,
  getCurrentEnvironment,
  resetEnvironmentForTests,
  setColorScheme,
  setSafeAreaInsets,
  setSystemReconcileDelayForTests,
  type EnvironmentHost,
  type WindowMetricsLike,
} from '@nucss/rn-shared/native/environment'
import {
  NUC_RN_JSI_ABI_VERSION,
  setJsRootValuesNotifier,
  type NucRnEnvironment,
  type NucRnRuntime,
} from '@nucss/rn-shared/native/nativeRuntime'

interface MockHostControls {
  host: EnvironmentHost
  emitScheme: (scheme: string | null | undefined) => void
  emitWindow: (win: WindowMetricsLike) => void
  emitReduceMotion: (enabled: boolean) => void
  emitAppState: (state: string) => void
  removedCount: () => number
  setColorSchemeCalls: Array<string | null | undefined>
}

function createMockHost(opts?: {
  scheme?: string | null
  window?: WindowMetricsLike
  isRTL?: boolean
  reduceMotion?: boolean
  echoSetColorScheme?: boolean
}): MockHostControls {
  let schemeListeners: Array<(p: { colorScheme?: string | null }) => void> = []
  let dimListeners: Array<(d: { window: WindowMetricsLike }) => void> = []
  let rmListeners: Array<(enabled: boolean) => void> = []
  let appStateListeners: Array<(state: string) => void> = []
  let removed = 0
  const setColorSchemeCalls: Array<string | null | undefined> = []

  const host: EnvironmentHost = {
    Appearance: {
      getColorScheme: () => opts?.scheme ?? 'light',
      setColorScheme: (next) => {
        setColorSchemeCalls.push(next)
        if (opts?.echoSetColorScheme && (next === 'light' || next === 'dark')) {
          for (const fn of [...schemeListeners]) fn({ colorScheme: next })
        }
      },
      addChangeListener: (fn) => {
        schemeListeners.push(fn)
        return {
          remove: () => {
            removed++
            schemeListeners = schemeListeners.filter((x) => x !== fn)
          },
        }
      },
    },
    Dimensions: {
      get: () => opts?.window ?? { width: 412, height: 915, scale: 2.625, fontScale: 1.15 },
      addEventListener: (_type, fn) => {
        dimListeners.push(fn)
        return {
          remove: () => {
            removed++
            dimListeners = dimListeners.filter((x) => x !== fn)
          },
        }
      },
    },
    I18nManager: {
      isRTL: opts?.isRTL ?? false,
    },
    AccessibilityInfo: {
      isReduceMotionEnabled: () => Promise.resolve(opts?.reduceMotion ?? false),
      addEventListener: (_event, fn) => {
        rmListeners.push(fn)
        return {
          remove: () => {
            removed++
            rmListeners = rmListeners.filter((x) => x !== fn)
          },
        }
      },
    },
    AppState: {
      addEventListener: (_type, fn) => {
        appStateListeners.push(fn)
        return {
          remove: () => {
            removed++
            appStateListeners = appStateListeners.filter((x) => x !== fn)
          },
        }
      },
    },
  }

  return {
    host,
    emitScheme: (colorScheme) => {
      for (const fn of [...schemeListeners]) fn({ colorScheme })
    },
    emitWindow: (window) => {
      for (const fn of [...dimListeners]) fn({ window })
    },
    emitReduceMotion: (enabled) => {
      for (const fn of [...rmListeners]) fn(enabled)
    },
    emitAppState: (nextState) => {
      for (const fn of [...appStateListeners]) fn(nextState)
    },
    removedCount: () => removed,
    setColorSchemeCalls,
  }
}

function installMockRuntime() {
  const envs: NucRnEnvironment[] = []
  const insets: Array<[number, number, number, number]> = []
  const accessibility: Array<[boolean | null, boolean | null]> = []
  const attrs: Array<[string, string | null]> = []

  const runtime: NucRnRuntime = {
    abiVersion: NUC_RN_JSI_ABI_VERSION,
    registerStyles: () => true,
    setNodeMeta: () => {},
    setRootAttr: (k, v) => attrs.push([k, v]),
    setEnvironment: (e) => envs.push({ ...e }),
    setSafeAreaInsets: (t, r, b, l) => insets.push([t, r, b, l]),
    setAccessibility: (rm, hc) => accessibility.push([rm, hc]),
    getMetrics: () => ({
      abiVersion: NUC_RN_JSI_ABI_VERSION,
      ruleCount: 0,
      surfaceCount: 0,
      nodeCount: 0,
      metaCount: 0,
      lastCommits: [],
    }),
  }
  globalThis.__nucRn = runtime
  return { envs, insets, accessibility, attrs }
}

afterEach(() => {
  delete globalThis.__nucRn
  setJsRootValuesNotifier(undefined)
  resetEnvironmentForTests()
  resetDocumentElementForTests()
})

describe('environment reactive bindings', () => {
  test('pushes initial Appearance, Dimensions, I18nManager.isRTL, and AccessibilityInfo snapshot', async () => {
    const recorded = installMockRuntime()
    const mock = createMockHost({
      scheme: 'dark',
      window: { width: 430, height: 932, scale: 3, fontScale: 1.25 },
      isRTL: true,
      reduceMotion: true,
    })

    expect(connectEnvironment(mock.host)).toBe(true)
    await Promise.resolve()

    expect(recorded.envs).toEqual([
      { width: 430, height: 932, scale: 3, fontScale: 1.25, colorScheme: 'dark' },
    ])
    expect(getCurrentColorScheme()).toBe('dark')
    expect(getCurrentEnvironment()).toEqual({
      width: 430,
      height: 932,
      scale: 3,
      fontScale: 1.25,
      colorScheme: 'dark',
    })
    expect(documentElement.dir).toBe('rtl')
    expect(recorded.attrs).toEqual([['dir', 'rtl']])
    expect(recorded.accessibility).toEqual([[true, null]])
  })

  test('reacts to Appearance, Dimensions, and reduceMotionChanged events and deduplicates unchanged values', () => {
    const recorded = installMockRuntime()
    let notifications = 0
    setJsRootValuesNotifier(() => notifications++)

    const mock = createMockHost({
      scheme: 'light',
      window: { width: 390, height: 844, scale: 3, fontScale: 1 },
    })

    connectEnvironment(mock.host)
    notifications = 0

    // Same scheme -> deduplicated.
    mock.emitScheme('light')
    expect(recorded.envs.length).toBe(1)
    expect(notifications).toBe(0)

    // Switch to dark.
    mock.emitScheme('dark')
    expect(recorded.envs.length).toBe(2)
    expect(recorded.envs[1]?.colorScheme).toBe('dark')
    expect(getCurrentColorScheme()).toBe('dark')
    expect(notifications).toBe(1)

    // Unchanged window dimensions -> deduplicated.
    mock.emitWindow({ width: 390, height: 844, scale: 3, fontScale: 1 })
    expect(recorded.envs.length).toBe(2)
    expect(notifications).toBe(1)

    // Orientation / fontScale change.
    mock.emitWindow({ width: 844, height: 390, scale: 3, fontScale: 1.3 })
    expect(recorded.envs.length).toBe(3)
    expect(recorded.envs[2]).toEqual({
      width: 844,
      height: 390,
      scale: 3,
      fontScale: 1.3,
      colorScheme: 'dark',
    })
    expect(notifications).toBe(2)

    // Reduce motion event preserves highContrast as null.
    mock.emitReduceMotion(true)
    mock.emitReduceMotion(true)
    expect(recorded.accessibility).toEqual([[true, null]])
    expect(notifications).toBe(3)
  })

  test('I18nManager.isRTL does not override explicitly configured documentElement.dir', () => {
    installMockRuntime()
    documentElement.dir = 'ltr'

    const mock = createMockHost({ isRTL: true })
    connectEnvironment(mock.host)

    expect(documentElement.dir).toBe('ltr')
  })

  test('setSafeAreaInsets validates, deduplicates, and notifies subscribers', () => {
    const recorded = installMockRuntime()
    let notifications = 0
    setJsRootValuesNotifier(() => notifications++)

    setSafeAreaInsets({ top: 59, right: 0, bottom: 34, left: 0 })
    setSafeAreaInsets({ top: 59, right: 0, bottom: 34, left: 0 })
    expect(recorded.insets).toEqual([[59, 0, 34, 0]])
    expect(notifications).toBe(1)

    // Negative / NaN values clamp to 0.
    setSafeAreaInsets({ top: -10, right: Number.NaN, bottom: 20, left: Number.POSITIVE_INFINITY })
    expect(recorded.insets).toEqual([
      [59, 0, 34, 0],
      [0, 0, 20, 0],
    ])
    expect(notifications).toBe(2)
  })

  test('connectEnvironment is idempotent across Fast Refresh and disconnectEnvironment cleans up subscriptions', () => {
    installMockRuntime()
    const mock = createMockHost({ scheme: 'light' })

    expect(connectEnvironment(mock.host)).toBe(true)
    expect(connectEnvironment(mock.host)).toBe(true)

    disconnectEnvironment()
    expect(mock.removedCount()).toBe(4)
  })

  test('ignores stale isReduceMotionEnabled promise after disconnect/reconnect (m3)', async () => {
    const recorded = installMockRuntime()
    let resolveFirst!: (val: boolean) => void
    const firstHost: EnvironmentHost = {
      Appearance: { getColorScheme: () => 'light' },
      Dimensions: { get: () => ({ width: 390, height: 844, scale: 2, fontScale: 1 }) },
      AccessibilityInfo: {
        isReduceMotionEnabled: () =>
          new Promise<boolean>((resolve) => {
            resolveFirst = resolve
          }),
      },
    }
    const secondHost: EnvironmentHost = {
      Appearance: { getColorScheme: () => 'light' },
      Dimensions: { get: () => ({ width: 390, height: 844, scale: 2, fontScale: 1 }) },
      AccessibilityInfo: {
        isReduceMotionEnabled: () => Promise.resolve(false),
      },
    }

    connectEnvironment(firstHost)
    disconnectEnvironment()
    connectEnvironment(secondHost)
    await Promise.resolve()

    const beforeCount = recorded.accessibility.length
    resolveFirst(true)
    await Promise.resolve()
    await Promise.resolve()
    expect(recorded.accessibility.length).toBe(beforeCount)
  })

  test('setColorScheme / getColorSchemePreference syncs native env, Appearance, and data-color-scheme without clobbering system scheme', () => {
    const recorded = installMockRuntime()
    const mock = createMockHost({ scheme: 'light', echoSetColorScheme: false })
    connectEnvironment(mock.host)

    expect(getColorSchemePreference()).toBe('system')
    expect(getCurrentColorScheme()).toBe('light')
    expect(documentElement.getAttribute('data-color-scheme')).toBeNull()

    // Override to dark: immediate env update, data-color-scheme set, Appearance.setColorScheme('dark').
    setColorScheme('dark')
    expect(getColorSchemePreference()).toBe('dark')
    expect(getCurrentColorScheme()).toBe('dark')
    expect(recorded.envs[recorded.envs.length - 1]?.colorScheme).toBe('dark')
    expect(documentElement.getAttribute('data-color-scheme')).toBe('dark')
    expect(mock.setColorSchemeCalls).toEqual(['dark'])

    // Simulated async self-echo from Appearance.setColorScheme('dark') MUST NOT clobber systemColorScheme.
    mock.emitScheme('dark')

    // Rapid double override dark -> light before echoes arrive: queued echoes are both ignored.
    setColorScheme('light')
    setColorScheme('dark')
    mock.emitScheme('light')
    mock.emitScheme('dark')
    expect(getCurrentColorScheme()).toBe('dark')

    // Reset to system: calls Appearance.setColorScheme('unspecified'), removes data-color-scheme,
    // and immediately restores the original system scheme ('light').
    setColorScheme('system')
    expect(getColorSchemePreference()).toBe('system')
    expect(getCurrentColorScheme()).toBe('light')
    expect(documentElement.getAttribute('data-color-scheme')).toBeNull()
    expect(recorded.envs[recorded.envs.length - 1]?.colorScheme).toBe('light')
    expect(mock.setColorSchemeCalls).toEqual(['dark', 'light', 'dark', 'unspecified'])
  })

  test('tracks real system Appearance changes while override is active and applies them on return to system', () => {
    const recorded = installMockRuntime()
    const mock = createMockHost({ scheme: 'light', echoSetColorScheme: true })
    connectEnvironment(mock.host)

    // Override to light (synchronous self-echo consumed immediately).
    setColorScheme('light')
    expect(getCurrentColorScheme()).toBe('light')

    // Real system switch to dark while override is active: active scheme stays 'light',
    // but systemColorScheme remembers 'dark'.
    mock.emitScheme('dark')
    expect(getCurrentColorScheme()).toBe('light')

    // Returning to 'system' switches immediately to the updated system scheme ('dark').
    setColorScheme('system')
    expect(getCurrentColorScheme()).toBe('dark')
    expect(recorded.envs[recorded.envs.length - 1]?.colorScheme).toBe('dark')
  })

  test('pre-bootstrap setColorScheme survives connectEnvironment and flushEnvironmentToNative', () => {
    // Called before global.__nucRn and before connectEnvironment.
    setColorScheme('dark')
    expect(getColorSchemePreference()).toBe('dark')
    expect(getCurrentColorScheme()).toBe('dark')
    expect(documentElement.getAttribute('data-color-scheme')).toBe('dark')

    // 1. Flushing to native without connectEnvironment still pushes the override.
    const recorded = installMockRuntime()
    flushEnvironmentToNative()
    expect(recorded.envs).toEqual([
      { width: 390, height: 844, scale: 1, fontScale: 1, colorScheme: 'dark' },
    ])

    // 2. Connecting to an OS host in 'light' mode preserves the override, applies Appearance override,
    // and captures 'light' as the true systemColorScheme for later return to 'system'.
    const mock = createMockHost({ scheme: 'light', echoSetColorScheme: true })
    connectEnvironment(mock.host)
    expect(getCurrentColorScheme()).toBe('dark')
    expect(mock.setColorSchemeCalls).toEqual(['dark'])
    expect(recorded.envs[recorded.envs.length - 1]?.colorScheme).toBe('dark')

    setColorScheme('system')
    expect(getCurrentColorScheme()).toBe('light')
    expect(mock.setColorSchemeCalls).toEqual(['dark', 'unspecified'])
  })

  test('setColorScheme validates its argument and throws TypeError on invalid values', () => {
    expect(() => setColorScheme('auto' as never)).toThrow(TypeError)
    expect(() => setColorScheme(null as never)).toThrow(TypeError)
    expect(() => setColorScheme('' as never)).toThrow(TypeError)
    expect(getColorSchemePreference()).toBe('system')
  })

  test('reconciles OS scheme on return to system without flashing stale RN 0.88 cache (B1 / B1-R)', async () => {
    const recorded = installMockRuntime()
    setSystemReconcileDelayForTests(60)

    // Async iOS/Android-faithful Appearance host (RN 0.88 semantics):
    // - while override is active, OS changes emit NO appearanceChanged event;
    // - setColorScheme('unspecified') clears the native override asynchronously (~15 ms later on
    //   main/UI thread), so getColorScheme() still returns the stale override until that tick runs,
    //   and appearanceChanged only fires if effectiveScheme actually changes.
    let osScheme: 'light' | 'dark' = 'light'
    let nativeOverride = null as 'light' | 'dark' | null
    let effectiveScheme: 'light' | 'dark' = 'light'
    let getColorSchemeCalls = 0
    let schemeListeners: Array<(p: { colorScheme?: string | null }) => void> = []
    let appStateListeners: Array<(state: string) => void> = []
    const pendingNativeTimers: Array<ReturnType<typeof setTimeout>> = []

    const iosHost: EnvironmentHost = {
      Appearance: {
        getColorScheme: () => {
          getColorSchemeCalls += 1
          return effectiveScheme
        },
        setColorScheme: (next) => {
          if (next === 'light' || next === 'dark') {
            // Mirror native FIFO main-queue order: any earlier queued 'unspecified' reset is superseded.
            for (const t of pendingNativeTimers.splice(0)) clearTimeout(t)
            const prevEffective = effectiveScheme
            nativeOverride = next
            effectiveScheme = next
            if (effectiveScheme !== prevEffective) {
              for (const fn of [...schemeListeners]) fn({ colorScheme: effectiveScheme })
            }
          } else {
            // Asynchronous main-queue / UI-thread clear (~15 ms): getColorScheme() stays stale until then.
            const t = setTimeout(() => {
              if (nativeOverride === null) return
              const prevEffective = effectiveScheme
              nativeOverride = null
              effectiveScheme = osScheme
              if (effectiveScheme !== prevEffective) {
                for (const fn of [...schemeListeners]) fn({ colorScheme: effectiveScheme })
              }
            }, 15)
            pendingNativeTimers.push(t)
          }
        },
        addChangeListener: (fn) => {
          schemeListeners.push(fn)
          return { remove: () => { schemeListeners = schemeListeners.filter((x) => x !== fn) } }
        },
      },
      Dimensions: {
        get: () => ({ width: 390, height: 844, scale: 3, fontScale: 1 }),
      },
      AppState: {
        addEventListener: (_type, fn) => {
          appStateListeners.push(fn)
          return { remove: () => { appStateListeners = appStateListeners.filter((x) => x !== fn) } }
        },
      },
    }

    try {
      connectEnvironment(iosHost)
      expect(getCurrentColorScheme()).toBe('light')

      // (a) Normal reset (OS stays light): light -> override dark -> setColorScheme('system').
      // Async appearanceChanged('light') arrives at ~15 ms, cancels the 60 ms reconcile timer,
      // and env.colorScheme transitions cleanly dark -> light with ZERO bounce back to dark.
      setColorScheme('dark')
      expect(getCurrentColorScheme()).toBe('dark')
      const envLenBeforeReset = recorded.envs.length
      const readsBeforeReset = getColorSchemeCalls

      setColorScheme('system')
      expect(getCurrentColorScheme()).toBe('light')
      await new Promise((resolve) => setTimeout(resolve, 90))
      expect(recorded.envs.slice(envLenBeforeReset).map((e) => e.colorScheme)).toEqual(['light'])
      expect(getColorSchemeCalls).toBe(readsBeforeReset)

      // (b) Sunset scenario: OS turns dark while override 'dark' is active (native suppresses OS event).
      // Resetting to 'system' clears override at ~15 ms with NO appearanceChanged event (effective stays 'dark').
      // The 60 ms reconcile timer reads Appearance.getColorScheme() ('dark') and corrects the stale cache.
      setColorScheme('dark')
      osScheme = 'dark'
      setColorScheme('system')
      await new Promise((resolve) => setTimeout(resolve, 90))
      expect(getCurrentColorScheme()).toBe('dark')
      expect(recorded.envs[recorded.envs.length - 1]?.colorScheme).toBe('dark')

      // AppState 'active' also reconciles if OS changed while backgrounded without delivering an event.
      osScheme = 'light'
      effectiveScheme = 'light'
      for (const fn of [...appStateListeners]) fn('background')
      expect(getCurrentColorScheme()).toBe('dark')
      for (const fn of [...appStateListeners]) fn('active')
      expect(getCurrentColorScheme()).toBe('light')

      // While an explicit override is active, AppState 'active' does NOT overwrite the override.
      setColorScheme('dark')
      osScheme = 'light'
      for (const fn of [...appStateListeners]) fn('active')
      expect(getCurrentColorScheme()).toBe('dark')

      // (c) Re-override during the pending reconcile window cancels the timer (0 extra getColorScheme reads).
      osScheme = 'dark'
      setColorScheme('system')
      const readsBeforeReoverride = getColorSchemeCalls
      setColorScheme('light')
      await new Promise((resolve) => setTimeout(resolve, 90))
      expect(getCurrentColorScheme()).toBe('light')
      expect(getColorSchemeCalls).toBe(readsBeforeReoverride)
      expect(nativeOverride).toBe('light')

      // (d) Simulated JS reload while a native override ('dark') persisted on the host (OS is 'light'):
      // JS restarts with preference 'system', and calling setColorScheme('system') at startup MUST
      // still call Appearance.setColorScheme('unspecified') and return to OS 'light' (m1).
      osScheme = 'light'
      nativeOverride = 'dark'
      effectiveScheme = 'dark'
      resetEnvironmentForTests()
      setSystemReconcileDelayForTests(60)
      connectEnvironment(iosHost)
      expect(getColorSchemePreference()).toBe('system')
      expect(getCurrentColorScheme()).toBe('dark')

      setColorScheme('system')
      await new Promise((resolve) => setTimeout(resolve, 90))
      expect(nativeOverride).toBeNull()
      expect(getCurrentColorScheme()).toBe('light')
    } finally {
      for (const t of pendingNativeTimers) clearTimeout(t)
    }
  })
})
