// Automatic JSX dev runtime (`jsxImportSource: '@nucss/rn-lite'`) for development builds.
// Statically imports `./src/bootstrap.ts` so the B1 initializer is always present in Metro's
// module graph (bare React Native and Expo Router).
import './src/bootstrap.ts'
import type {} from './src/types.d.ts'
import * as ReactJSXDevRuntime from 'react/jsx-dev-runtime'
import { transformNucElementProps } from '@nucss/rn-shared/native/props'

export { Fragment } from 'react/jsx-dev-runtime'
export type { JSX } from 'react/jsx-dev-runtime'

export function jsxDEV(
  type: unknown,
  props: Record<string, unknown>,
  key?: string,
  isStaticChildren?: boolean,
  source?: unknown,
  self?: unknown,
): unknown {
  if (type === ReactJSXDevRuntime.Fragment || typeof type === 'symbol') {
    return ReactJSXDevRuntime.jsxDEV(
      type as never,
      props,
      key,
      isStaticChildren as never,
      source as never,
      self as never,
    )
  }
  return ReactJSXDevRuntime.jsxDEV(
    type as never,
    transformNucElementProps(type, props),
    key,
    isStaticChildren as never,
    source as never,
    self as never,
  )
}
