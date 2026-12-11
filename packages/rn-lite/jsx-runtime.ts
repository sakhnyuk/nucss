// Automatic JSX runtime (`jsxImportSource: '@nucss/rn-lite'`) for production builds.
// Statically imports `./src/bootstrap.ts` so the B1 initializer is always present in Metro's
// module graph (bare React Native and Expo Router).
import './src/bootstrap.ts'
import type {} from './src/types.d.ts'
import * as ReactJSXRuntime from 'react/jsx-runtime'
import { transformNucElementProps } from '@nucss/rn-shared/native/props'

export { Fragment } from 'react/jsx-runtime'
export type { JSX } from 'react/jsx-runtime'

export function jsx(type: unknown, props: Record<string, unknown>, key?: string): unknown {
  if (type === ReactJSXRuntime.Fragment || typeof type === 'symbol') {
    return ReactJSXRuntime.jsx(type as never, props, key)
  }
  return ReactJSXRuntime.jsx(type as never, transformNucElementProps(type, props), key)
}

export function jsxs(type: unknown, props: Record<string, unknown>, key?: string): unknown {
  if (type === ReactJSXRuntime.Fragment || typeof type === 'symbol') {
    return ReactJSXRuntime.jsxs(type as never, props, key)
  }
  return ReactJSXRuntime.jsxs(type as never, transformNucElementProps(type, props), key)
}
