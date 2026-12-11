// Automatic JSX dev runtime (`jsxImportSource: '@nucss/rn'`) for development builds.
// Statically imports `./src/bootstrap.ts` so the B1 initializer is always present in Metro's
// module graph (bare React Native and Expo Router), and transparently substitutes React Native's
// `<View>` with `<CssView>`.
import './src/bootstrap.ts'
import type {} from './src/types.d.ts'
import * as ReactJSXDevRuntime from 'react/jsx-dev-runtime'
import { transformNucElementProps } from '@nucss/rn-shared/native/props'
import { CssView } from './src/CssView.ts'
import { resolveElementType } from './src/viewSubstitution.ts'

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
  const resolvedType = resolveElementType(type)
  // `CssView` runs `transformNucProps` itself on render; avoid transforming twice on `<View>` / `<CssView>`.
  const nextProps = resolvedType === CssView ? props : transformNucElementProps(resolvedType, props)
  return ReactJSXDevRuntime.jsxDEV(
    resolvedType as never,
    nextProps,
    key,
    isStaticChildren as never,
    source as never,
    self as never,
  )
}
