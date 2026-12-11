import { describe, expect, test } from 'bun:test'
import { createRequire } from 'node:module'
import { resolve } from 'node:path'
import { createRef } from 'react'
import * as nativeExports from '../src/index.ts'

const require = createRequire(import.meta.url)
const packageRoot = resolve(import.meta.dir, '..')
const mock = require('../jest/mock.cjs') as Record<string, unknown>
const { nucssJest } = require('../jest/index.cjs') as {
  nucssJest: { moduleNameMapper: Record<string, string>; emptyModule: string; mockModule: string }
}

describe('@nucss/rn/jest', () => {
  test('mock has every export of @nucss/rn and nothing else', () => {
    expect(Object.keys(mock).sort()).toEqual(Object.keys(nativeExports).sort())
  })

  test('mock CssView renders with ref and props', () => {
    const CssView = mock.CssView as {
      displayName?: string
      render: (p: Record<string, unknown>, r: unknown) => { props: Record<string, unknown> }
    }
    expect(CssView.displayName).toBe('CssView')
    const ref = createRef<unknown>()
    const el = CssView.render({ className: 'grid p-4', testID: 'v' }, ref)
    expect(el.props.ref).toBe(ref)
    expect(el.props.className).toBe('grid p-4')
    expect(el.props.testID).toBe('v')
  })

  test('moduleNameMapper maps @nucss/rn entries to React JSX runtimes and the mock', () => {
    const map = nucssJest.moduleNameMapper
    const target = (name: string) =>
      Object.entries(map).find(([pattern]) => new RegExp(pattern).test(name))?.[1]
    expect(target('@nucss/rn/jsx-runtime')).toBe(require.resolve('react/jsx-runtime'))
    expect(target('@nucss/rn/jsx-dev-runtime')).toBe(require.resolve('react/jsx-dev-runtime'))
    expect(target('@nucss/rn')).toBe(resolve(packageRoot, 'jest/mock.cjs'))
    expect(target('@nucss/rn/bootstrap')).toBe(resolve(packageRoot, 'jest/mock.cjs'))
    expect(target('@nucss/rn/sheet')).toBe(resolve(packageRoot, 'jest/mock.cjs'))
    expect(target('@nucss/rn/metro')).toBeUndefined()
    expect(require(nucssJest.emptyModule)).toEqual({})
  })
})
