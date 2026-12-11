import { afterEach, describe, expect, test } from 'bun:test'
import {
  getNativeRuntime,
  NUC_RN_JSI_ABI_VERSION,
  resetMissingRuntimeWarning,
  type NucRnRuntime,
} from '@nucss/rn-shared/native/nativeRuntime'
import {
  decodeBase64,
  getLastRegisteredBase64,
  registerEncodedStyles,
  resetRegisteredStyles,
} from '../src/sheet.ts'

afterEach(() => {
  delete globalThis.__nucRn
  delete (globalThis as { __DEV__?: boolean }).__DEV__
  resetRegisteredStyles()
  resetMissingRuntimeWarning()
})

describe('sheet.ts & Hermes-safe base64', () => {
  test('decodeBase64 handles all byte lengths and rejects malformed base64', () => {
    for (const sample of [
      new Uint8Array([]),
      new Uint8Array([0]),
      new Uint8Array([1, 2]),
      new Uint8Array([1, 2, 3]),
      new Uint8Array([0, 127, 128, 255, 42, 99, 17]),
    ]) {
      const b64 = Buffer.from(sample).toString('base64')
      expect(decodeBase64(b64)).toEqual(sample)
    }

    expect(() => decodeBase64('abc')).toThrow(/Invalid base64/)
    expect(() => decodeBase64('ab$d')).toThrow(/Invalid base64/)
  })

  test('deduplicates identical payloads and hot-reloads changed stylesheets', () => {
    const received: Uint8Array[] = []
    const mockRuntime: NucRnRuntime = {
      abiVersion: NUC_RN_JSI_ABI_VERSION,
      registerStyles: (bytes) => {
        received.push(bytes as Uint8Array)
        return true
      },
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
    }
    globalThis.__nucRn = mockRuntime

    const v1 = Buffer.from([10, 20, 30]).toString('base64')
    const v2 = Buffer.from([10, 20, 99, 44]).toString('base64')

    expect(registerEncodedStyles(v1)).toBe(true)
    expect(received.length).toBe(1)
    expect(received[0]).toEqual(new Uint8Array([10, 20, 30]))
    expect(getLastRegisteredBase64()).toBe(v1)

    // Identical payload is deduplicated.
    expect(registerEncodedStyles(v1)).toBe(false)
    expect(received.length).toBe(1)

    // Updated payload triggers Hot CSS reload.
    expect(registerEncodedStyles(v2)).toBe(true)
    expect(received.length).toBe(2)
    expect(received[1]).toEqual(new Uint8Array([10, 20, 99, 44]))
    expect(getLastRegisteredBase64()).toBe(v2)
  })

  test('falls back safely to no-op runtime when global.__nucRn is absent', () => {
    ;(globalThis as { __DEV__?: boolean }).__DEV__ = true
    const warnings: string[] = []
    const origWarn = console.warn
    console.warn = (...args: unknown[]) => warnings.push(String(args[0]))
    try {
      const rt = getNativeRuntime()
      expect(rt.registerStyles(new Uint8Array([1, 2]))).toBe(false)
      const payload = Buffer.from([1, 2, 3]).toString('base64')
      expect(registerEncodedStyles(payload)).toBe(false)
      expect(getLastRegisteredBase64()).toBeUndefined()
      expect(warnings.length).toBe(1)
      expect(warnings[0]).toContain('global.__nucRn')

      // Once global.__nucRn becomes available, retrying the same payload must succeed.
      const received: Uint8Array[] = []
      globalThis.__nucRn = {
        abiVersion: NUC_RN_JSI_ABI_VERSION,
        registerStyles: (bytes) => {
          received.push(bytes as Uint8Array)
          return true
        },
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
      }
      expect(registerEncodedStyles(payload)).toBe(true)
      expect(received).toEqual([new Uint8Array([1, 2, 3])])
      expect(getLastRegisteredBase64()).toBe(payload)
    } finally {
      console.warn = origWarn
    }
  })
})
