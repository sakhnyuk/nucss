import { describe, expect, test } from 'bun:test'
import { createRequire } from 'node:module'
import { resolve } from 'node:path'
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

  test('documentElement keeps classes and notifies subscribers', () => {
    const documentElement = mock.documentElement as {
      classList: { add(n: string): void; remove(n: string): void; contains(n: string): boolean }
    }
    const subscribe = mock.subscribeCSSValues as (listener: () => void) => () => void
    let calls = 0
    const unsubscribe = subscribe(() => calls++)
    documentElement.classList.add('dark')
    expect(documentElement.classList.contains('dark')).toBe(true)
    documentElement.classList.remove('dark')
    expect(documentElement.classList.contains('dark')).toBe(false)
    unsubscribe()
    documentElement.classList.add('dark')
    expect(calls).toBe(2)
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
})
