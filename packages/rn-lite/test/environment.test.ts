import { afterEach, describe, expect, test } from 'bun:test'
import { documentElement, resetDocumentElementForTests } from '../src/document.ts'
import {
  connectEnvironment,
  disconnectEnvironment,
  getCurrentColorScheme,
  getCurrentEnvironment,
  resetEnvironmentForTests,
  setSafeAreaInsets,
  type EnvironmentHost,
  type WindowMetricsLike,
} from '../src/environment.ts'
import {
  NUC_RN_JSI_ABI_VERSION,
  setJsRootValuesNotifier,
  type NucRnEnvironment,
  type NucRnRuntime,
} from '../src/nativeRuntime.ts'

interface MockHostControls {
  host: EnvironmentHost
  emitScheme: (scheme: string | null | undefined) => void
  emitWindow: (win: WindowMetricsLike) => void
  emitReduceMotion: (enabled: boolean) => void
  removedCount: () => number
}

function createMockHost(opts?: {
  scheme?: string | null
  window?: WindowMetricsLike
  isRTL?: boolean
  reduceMotion?: boolean
}): MockHostControls {
  let schemeListeners: Array<(p: { colorScheme?: string | null }) => void> = []
  let dimListeners: Array<(d: { window: WindowMetricsLike }) => void> = []
  let rmListeners: Array<(enabled: boolean) => void> = []
  let removed = 0

  const host: EnvironmentHost = {
    Appearance: {
      getColorScheme: () => opts?.scheme ?? 'light',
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
    removedCount: () => removed,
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
    expect(mock.removedCount()).toBe(3)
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
})
