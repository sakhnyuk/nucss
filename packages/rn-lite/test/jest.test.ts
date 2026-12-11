import { describe, expect, test } from 'bun:test'
import { createRequire } from 'node:module'
import { resolve } from 'node:path'
import React from 'react'
import * as nativeExports from '../src/index.ts'

const require = createRequire(import.meta.url)
const packageRoot = resolve(import.meta.dir, '..')
const mock = require('../jest/mock.cjs') as Record<string, unknown>
const { nucssJest } = require('../jest/index.cjs') as {
  nucssJest: { moduleNameMapper: Record<string, string>; emptyModule: string; mockModule: string }
}

describe('@nucss/rn-lite/jest', () => {
  test('the mock has every export of @nucss/rn-lite, and nothing else', () => {
    expect(Object.keys(mock).sort()).toEqual(Object.keys(nativeExports).sort())
  })

  test('the mock keeps the values an app reads back', () => {
    for (const key of Object.keys(nativeExports)) {
      const real = (nativeExports as Record<string, unknown>)[key]
      if (typeof real !== 'function' && typeof real !== 'object') {
        expect([key, mock[key]]).toEqual([key, real])
      }
    }
    expect(mock.NucInlineFlag).toEqual(nativeExports.NucInlineFlag)
    expect(mock.NucMotionEventKind).toEqual(nativeExports.NucMotionEventKind)
    expect(mock.MOTION_EVENT_PROP_KEYS).toEqual([...nativeExports.MOTION_EVENT_PROP_KEYS])
    expect(mock.RN_PRIVATE_INTERFACE_PATHS).toEqual([...nativeExports.RN_PRIVATE_INTERFACE_PATHS])
    expect(mock.B1_INSTALLED_SYMBOL).toBe(nativeExports.B1_INSTALLED_SYMBOL)
  })

  test('documentElement keeps classes, attributes, dir, and notifies subscribers', () => {
    const documentElement = mock.documentElement as {
      className: string
      dir: string
      classList: {
        add(...n: string[]): void
        remove(...n: string[]): void
        contains(n: string): boolean
        replace(a: string, b: string): boolean
        item(i: number): string | null
        readonly length: number
        toString(): string
      }
      setAttribute(name: string, value: string): void
      getAttribute(name: string): string | null
      removeAttribute(name: string): void
      hasAttribute(name: string): boolean
      toggleAttribute(name: string, force?: boolean): boolean
    }
    const subscribe = mock.subscribeCSSValues as (listener: () => void) => () => void
    let calls = 0
    const unsubscribe = subscribe(() => calls++)
    documentElement.classList.add('dark')
    expect(documentElement.classList.contains('dark')).toBe(true)
    expect(documentElement.classList.length).toBe(1)
    expect(documentElement.classList.item(0)).toBe('dark')
    expect(documentElement.classList.replace('dark', 'light')).toBe(true)
    expect(documentElement.className).toBe('light')
    documentElement.classList.remove('light')
    expect(documentElement.classList.contains('light')).toBe(false)
    documentElement.setAttribute('data-theme', 'blue')
    expect(documentElement.hasAttribute('data-theme')).toBe(true)
    expect(documentElement.getAttribute('data-theme')).toBe('blue')
    expect(documentElement.toggleAttribute('data-theme')).toBe(false)
    expect(documentElement.getAttribute('data-theme')).toBeNull()
    documentElement.dir = 'RTL'
    expect(documentElement.dir).toBe('rtl')
    documentElement.removeAttribute('dir')
    expect(documentElement.dir).toBe('')
    unsubscribe()
    const before = calls
    documentElement.classList.add('dark')
    expect(calls).toBe(before)
    documentElement.classList.remove('dark')
  })

  test('the mapper sends the JSX runtimes to React and the package to the mock', () => {
    const map = nucssJest.moduleNameMapper
    const target = (name: string) =>
      Object.entries(map).find(([pattern]) => new RegExp(pattern).test(name))?.[1]
    expect(target('@nucss/rn-lite/jsx-runtime')).toBe(require.resolve('react/jsx-runtime'))
    expect(target('@nucss/rn-lite/jsx-dev-runtime')).toBe(require.resolve('react/jsx-dev-runtime'))
    expect(target('@nucss/rn-lite')).toBe(resolve(packageRoot, 'jest/mock.cjs'))
    expect(target('@nucss/rn-lite/bootstrap')).toBe(resolve(packageRoot, 'jest/mock.cjs'))
    expect(target('@nucss/rn-lite/metro')).toBeUndefined()
    expect(require(nucssJest.emptyModule)).toEqual({})
  })

  test('setColorScheme and getColorSchemePreference update memory state, data-color-scheme, listeners, and useColorScheme', () => {
    const setScheme = mock.setColorScheme as (pref: 'light' | 'dark' | 'system') => void
    const getPref = mock.getColorSchemePreference as () => 'light' | 'dark' | 'system'
    const useScheme = mock.useColorScheme as () => 'light' | 'dark'
    const documentElement = mock.documentElement as {
      getAttribute(name: string): string | null
    }
    const subscribe = mock.subscribeCSSValues as (listener: () => void) => () => void

    const internals = (
      React as unknown as {
        __CLIENT_INTERNALS_DO_NOT_USE_OR_WARN_USERS_THEY_CANNOT_UPGRADE: { H: unknown }
      }
    ).__CLIENT_INTERNALS_DO_NOT_USE_OR_WARN_USERS_THEY_CANNOT_UPGRADE
    const readHook = (): 'light' | 'dark' => {
      const prevH = internals.H
      internals.H = {
        useSyncExternalStore: (_sub: unknown, getSnapshot: () => unknown) => getSnapshot(),
      }
      try {
        return useScheme()
      } finally {
        internals.H = prevH
      }
    }

    let calls = 0
    const unsub = subscribe(() => calls++)
    try {
      expect(getPref()).toBe('system')
      expect(readHook()).toBe('light')
      setScheme('dark')
      expect(getPref()).toBe('dark')
      expect(readHook()).toBe('dark')
      expect(documentElement.getAttribute('data-color-scheme')).toBe('dark')
      expect(calls).toBeGreaterThan(0)

      const beforeLight = calls
      setScheme('light')
      expect(getPref()).toBe('light')
      expect(readHook()).toBe('light')
      expect(documentElement.getAttribute('data-color-scheme')).toBe('light')
      expect(calls).toBeGreaterThan(beforeLight)

      const beforeSystem = calls
      setScheme('system')
      expect(getPref()).toBe('system')
      expect(readHook()).toBe('light')
      expect(documentElement.getAttribute('data-color-scheme')).toBeNull()
      expect(calls).toBeGreaterThan(beforeSystem)

      expect(() => setScheme('auto' as never)).toThrow(TypeError)
    } finally {
      setScheme('system')
      unsub()
    }
  })
})
