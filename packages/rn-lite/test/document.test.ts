import { afterEach, describe, expect, test } from 'bun:test'
import {
  applyDefaultEnvironmentDir,
  documentElement,
  flushDocumentElementToNative,
  hasExplicitDocumentDir,
  resetDocumentElementForTests,
} from '@nucss/rn-shared/native/document'
import {
  NUC_RN_JSI_ABI_VERSION,
  setJsRootValuesNotifier,
  type NucRnRuntime,
} from '@nucss/rn-shared/native/nativeRuntime'

interface RecordedCalls {
  classes: string[]
  attrs: Array<[string, string | null]>
  vars: Array<[string, string | null]>
}

function installMockRuntime(opts?: { rejectVar?: (name: string, value: string) => boolean }): {
  runtime: NucRnRuntime
  calls: RecordedCalls
} {
  const calls: RecordedCalls = { classes: [], attrs: [], vars: [] }
  const runtime: NucRnRuntime = {
    abiVersion: NUC_RN_JSI_ABI_VERSION,
    registerStyles: () => true,
    setNodeMeta: () => {},
    setRootClasses: (c) => {
      calls.classes.push(c)
    },
    setRootAttr: (k, v) => {
      calls.attrs.push([k, v])
    },
    setRootVar: (name, value) => {
      calls.vars.push([name, value])
      if (value !== null && opts?.rejectVar?.(name, value)) {
        return false
      }
      return true
    },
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
  globalThis.__nucRn = runtime
  return { runtime, calls }
}

const originalDev = (globalThis as { __DEV__?: boolean }).__DEV__

afterEach(() => {
  delete globalThis.__nucRn
  setJsRootValuesNotifier(undefined)
  resetDocumentElementForTests()
  ;(globalThis as { __DEV__?: boolean }).__DEV__ = originalDev
})

describe('documentElement', () => {
  test('classList supports add, remove, toggle, contains, replace, length, item, toString and validates tokens', () => {
    const { calls } = installMockRuntime()
    let notified = 0
    setJsRootValuesNotifier(() => notified++)

    documentElement.classList.add('dark', 'theme-blue', 'dark')
    expect(documentElement.classList.length).toBe(2)
    expect(documentElement.classList.item(0)).toBe('dark')
    expect(documentElement.classList.item(1)).toBe('theme-blue')
    expect(documentElement.classList.item(2)).toBeNull()
    expect(documentElement.classList.contains('dark')).toBe(true)
    expect(documentElement.classList.toString()).toBe('dark theme-blue')
    expect(documentElement.className).toBe('dark theme-blue')
    expect(calls.classes).toEqual(['dark theme-blue'])
    expect(notified).toBe(1)

    // No-op when unchanged.
    documentElement.classList.add('dark')
    expect(calls.classes.length).toBe(1)
    expect(notified).toBe(1)

    // Replace preserves position.
    expect(documentElement.classList.replace('theme-blue', 'theme-green')).toBe(true)
    expect(documentElement.classList.replace('missing', 'other')).toBe(false)
    expect(documentElement.className).toBe('dark theme-green')
    expect(calls.classes).toEqual(['dark theme-blue', 'dark theme-green'])

    // Toggle without force and with force.
    expect(documentElement.classList.toggle('dark')).toBe(false)
    expect(documentElement.classList.contains('dark')).toBe(false)
    expect(documentElement.classList.toggle('dark', false)).toBe(false)
    expect(documentElement.classList.toggle('dark', true)).toBe(true)
    expect(documentElement.classList.contains('dark')).toBe(true)

    // Remove and className setter.
    documentElement.classList.remove('theme-green')
    expect(documentElement.className).toBe('dark')
    documentElement.className = '  alpha   beta  alpha '
    expect(documentElement.className).toBe('alpha beta')

    // Invalid class tokens throw.
    expect(() => documentElement.classList.add('')).toThrow(/not a class name/)
    expect(() => documentElement.classList.add('a b')).toThrow(/not a class name/)
    expect(() => documentElement.classList.toggle('bad\tname')).toThrow(/not a class name/)
    expect(() => documentElement.classList.replace('alpha', '')).toThrow(/not a class name/)
  })

  test('attributes support case-insensitive data-*, aria-*, role, dir and ignore other names', () => {
    const { calls } = installMockRuntime()

    documentElement.setAttribute('Data-Theme', 'ocean')
    documentElement.setAttribute('ARIA-LABEL', 'root')
    documentElement.setAttribute('ROLE', 'application')
    documentElement.setAttribute('id', 'ignored')
    documentElement.setAttribute('title', 'ignored')

    expect(documentElement.getAttribute('data-theme')).toBe('ocean')
    expect(documentElement.getAttribute('DATA-THEME')).toBe('ocean')
    expect(documentElement.hasAttribute('aria-label')).toBe(true)
    expect(documentElement.getAttribute('role')).toBe('application')
    expect(documentElement.getAttribute('id')).toBeNull()
    expect(documentElement.hasAttribute('title')).toBe(false)

    // Deduplicates identical values.
    documentElement.setAttribute('data-theme', 'ocean')
    expect(calls.attrs).toEqual([
      ['data-theme', 'ocean'],
      ['aria-label', 'root'],
      ['role', 'application'],
    ])

    // toggleAttribute.
    expect(documentElement.toggleAttribute('data-compact')).toBe(true)
    expect(documentElement.getAttribute('data-compact')).toBe('')
    expect(documentElement.toggleAttribute('data-compact')).toBe(false)
    expect(documentElement.hasAttribute('data-compact')).toBe(false)
    expect(documentElement.toggleAttribute('data-compact', true)).toBe(true)
    expect(documentElement.toggleAttribute('id', true)).toBe(false)

    // removeAttribute.
    documentElement.removeAttribute('DATA-THEME')
    expect(documentElement.getAttribute('data-theme')).toBeNull()
    expect(calls.attrs[calls.attrs.length - 1]).toEqual(['data-theme', null])
  })

  test('dir reflects HTML DOM semantics and explicit dir takes precedence over default RTL', () => {
    installMockRuntime()

    expect(documentElement.dir).toBe('')
    expect(hasExplicitDocumentDir()).toBe(false)

    // Default environment RTL applies when dir has not been set explicitly.
    applyDefaultEnvironmentDir(true)
    expect(documentElement.dir).toBe('rtl')
    expect(hasExplicitDocumentDir()).toBe(false)

    // Setting explicit dir locks out default environment overrides.
    documentElement.dir = 'LTR'
    expect(documentElement.dir).toBe('ltr')
    expect(documentElement.getAttribute('dir')).toBe('LTR')
    expect(hasExplicitDocumentDir()).toBe(true)

    applyDefaultEnvironmentDir(true)
    expect(documentElement.dir).toBe('ltr')

    // Invalid dir value reflects as empty string on getter, preserves raw attribute.
    documentElement.dir = 'sideways'
    expect(documentElement.dir).toBe('')
    expect(documentElement.getAttribute('dir')).toBe('sideways')

    documentElement.dir = 'AUTO'
    expect(documentElement.dir).toBe('auto')
  })

  test('style handles --* custom properties, finite numbers, removal, and native rejection', () => {
    ;(globalThis as { __DEV__?: boolean }).__DEV__ = true
    const warnings: string[] = []
    const origWarn = console.warn
    console.warn = (...args: unknown[]) => {
      warnings.push(args.map(String).join(' '))
    }
    try {
      const { calls } = installMockRuntime({
        rejectVar: (_name, val) => val === 'invalid(((',
      })

      // Non-custom properties are ignored.
      documentElement.style.setProperty('color', 'red')
      expect(documentElement.style.getPropertyValue('color')).toBe('')
      expect(documentElement.style.removeProperty('color')).toBe('')
      expect(calls.vars).toEqual([])

      // Valid string and finite number.
      documentElement.style.setProperty('--brand', '#00aaff')
      documentElement.style.setProperty('--scale', 1.5)
      expect(documentElement.style.getPropertyValue('--brand')).toBe('#00aaff')
      expect(documentElement.style.getPropertyValue('--scale')).toBe('1.5')

      // Deduplication.
      documentElement.style.setProperty('--brand', '#00aaff')
      expect(calls.vars).toEqual([
        ['--brand', '#00aaff'],
        ['--scale', '1.5'],
      ])

      // Non-finite numbers are ignored without changing previous value, with one-time warning.
      documentElement.style.setProperty('--scale', Number.NaN)
      documentElement.style.setProperty('--scale', Number.POSITIVE_INFINITY)
      expect(documentElement.style.getPropertyValue('--scale')).toBe('1.5')
      expect(warnings.filter((w) => w.includes('non-finite')).length).toBe(1)

      // Native syntax rejection keeps previous value and warns once per (name, value).
      documentElement.style.setProperty('--brand', 'invalid(((')
      documentElement.style.setProperty('--brand', 'invalid(((')
      expect(documentElement.style.getPropertyValue('--brand')).toBe('#00aaff')
      expect(warnings.filter((w) => w.includes('Invalid CSS value')).length).toBe(1)

      // Space toggle (' ') is preserved as a valid non-empty value.
      documentElement.style.setProperty('--toggle', ' ')
      expect(documentElement.style.getPropertyValue('--toggle')).toBe(' ')

      // Empty string and null remove the property.
      documentElement.style.setProperty('--scale', '')
      expect(documentElement.style.getPropertyValue('--scale')).toBe('')
      documentElement.style.setProperty('--toggle', null)
      expect(documentElement.style.getPropertyValue('--toggle')).toBe('')
      documentElement.style.setProperty('--temp', '#111')
      documentElement.style.setProperty('--temp', undefined as unknown as null)
      expect(documentElement.style.getPropertyValue('--temp')).toBe('')

      // removeProperty returns previous inline value.
      expect(documentElement.style.removeProperty('--brand')).toBe('#00aaff')
      expect(documentElement.style.removeProperty('--brand')).toBe('')
    } finally {
      console.warn = origWarn
    }
  })

  test('queues mutations before native bootstrap and replays them on flushDocumentElementToNative', () => {
    // No global.__nucRn installed yet.
    documentElement.classList.add('dark', 'compact')
    documentElement.setAttribute('data-theme', 'sunset')
    documentElement.dir = 'rtl'
    documentElement.style.setProperty('--brand', '#ff5500')
    documentElement.style.setProperty('--bad', 'not-valid(((')

    const { calls } = installMockRuntime({
      rejectVar: (_name, value) => value === 'not-valid(((',
    })

    flushDocumentElementToNative()

    expect(calls.classes).toEqual(['dark compact'])
    expect(calls.attrs).toEqual([
      ['data-theme', 'sunset'],
      ['dir', 'rtl'],
    ])
    expect(calls.vars).toEqual([
      ['--brand', '#ff5500'],
      ['--bad', 'not-valid((('],
    ])
    // Rejected var was removed from local inlineVars map during flush.
    expect(documentElement.style.getPropertyValue('--brand')).toBe('#ff5500')
    expect(documentElement.style.getPropertyValue('--bad')).toBe('')
  })
})
